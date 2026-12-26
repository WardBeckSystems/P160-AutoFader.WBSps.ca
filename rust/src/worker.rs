// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The audio worker of a POD16: reads INPUT 1, INPUT 2 and the DUCKER, mixes them on the fade law, and writes the
//! output flow.
//!
//! Why a separate file: the audio thread is one job, apart from the API (Application Programming Interface) and the
//! saved state. Used by: lib.rs (`start`), api.rs (`post`), store.rs (`restore`).

use crate::law::{advance, gain, FADER_SECONDS, KEY_DECIBELS, KEY_HOLD_SECONDS, SHORTEST_TIME};
use crate::{out_flow_id, shown_name, Shared};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wbs_mxl::{engine, MxlFlow};
use wbs_rackio::lead::Lead;
use wbs_rackio::pace::{loud, loud64, Pace, MIXER_REST};
use wbs_rackio::{lock, peaks_at_rate, Reader, MAX_BLOCK, MAX_CHANNELS, RING_S};

/// Starts the worker of a POD16, and stops its old worker first.
///
/// Why: each POD16 transmits (user, 2026-12-04: "each of these P160 modules shall generate an out"). With no inputs,
/// its flow is two channels of silence at 48 kilohertz, so that the router and the receivers can patch it.
pub(crate) fn run(id: &str, pod: &Shared) {
    let old = {
        let mut guard = lock(pod);
        guard.error.clear();
        guard.stop.take()
    };
    if let Some(stop) = old {
        stop.store(true, Ordering::Release);
    }
    let stop = Arc::new(AtomicBool::new(false));
    lock(pod).stop = Some(stop.clone());
    let (id, pod) = (id.to_string(), pod.clone());
    std::thread::Builder::new().name(format!("pod-{id}")).spawn(move || worker(&id, &pod, &stop)).ok();
}

/// Closes the output flow and clears the meters. Why: `open_output` makes a new flow when the width or the rate
/// changes.
fn close_output(pod: &Shared) {
    let output = {
        let mut guard = lock(pod);
        guard.channels = 0;
        guard.output_peak.clear();
        guard.input_peak = Default::default();
        guard.output.take()
    };
    if let Some(flow) = output {
        wbs_mxl::unregister_flow(&flow.flow_id);
        flow.close();
    }
}

/// One input: its flow id, its reader, and the ring position read to.
struct Input {
    source: String,
    reader: Option<Reader>,
    cursor: usize,
}

impl Input {
    /// Gives the samples ready to read (at most MAX_BLOCK; an input that falls behind skips forward). A lost flow
    /// closes the reader.
    ///
    /// Why: the worker reads only what each input has.
    fn available(&mut self) -> usize {
        let Some(reader) = &self.reader else { return 0 };
        let Some(head) = reader.head() else {
            self.reader = None;
            return 0;
        };
        let length = reader.len().max(1);
        let mut available = (head + length - self.cursor) % length;
        if available > MAX_BLOCK {
            self.cursor = (head + length - MAX_BLOCK) % length;
            available = MAX_BLOCK;
        }
        available
    }
    /// Lets all but the newest `frame_count` frames go. Why: what waited in an input while it was not the clock is old
    /// audio.
    fn keep(&mut self, frame_count: usize) {
        if let Some((head, length)) = self.reader.as_ref().and_then(|reader| reader.head().map(|head| (head, reader.len().max(1)))) {
            self.cursor = (head + length - frame_count.min(length)) % length;
        }
    }
    /// Reads `sample_count` samples of each channel and moves the cursor on. Why: the worker mixes these blocks.
    fn take(&mut self, sample_count: usize) -> Vec<Vec<f32>> {
        let Some(reader) = &self.reader else { return Vec::new() };
        let length = reader.len().max(1);
        let channels = reader.read(self.cursor, sample_count);
        self.cursor = (self.cursor + sample_count) % length;
        channels
    }
}

/// Gives the frames to mix now (0: wait): an input that gives frames in real time is the clock, else the wall clock
/// (wbs_rackio lead.rs).
///
/// Why: the first open input was the clock. When it was fed by the POD16's own output, the mixer waited for itself
/// for good (Ward-Beck-Audio-Tap#52).
fn frames(inputs: &mut [Input], lead: &mut Lead, now: Instant) -> usize {
    let available: Vec<Option<usize>> = inputs.iter_mut().map(|input| if input.reader.is_some() { Some(input.available()) } else { None }).collect();
    let was = lead.at();
    let frame_count = lead.frames(&available, MAX_BLOCK, now);
    if let Some(clock) = lead.at().filter(|_| lead.at() != was) {
        inputs[clock].keep(frame_count);
    }
    frame_count
}

/// The loop of one POD16 until `stop`: opens the inputs (again each second while one is missing), follows the
/// DUCKER, moves the faders one sample at a time, mixes, and writes the output.
///
/// Why: the POD16 is a fader between two MXL (Media eXchange Layer) flows. An input that runs in real time is the
/// clock (`frames`); with no input, the worker writes silence at the rate of the flow, so that the output is always
/// there.
fn worker(id: &str, pod: &Shared, stop: &AtomicBool) {
    let (sources, key) = { let guard = lock(pod); (guard.inputs.clone(), guard.key.clone()) };
    // INPUT 1, INPUT 2, then the key of the DUCKER (read for its level, never mixed as a program).
    let mut inputs: Vec<Input> = sources.iter().chain(std::iter::once(&key)).map(|source| Input { source: source.clone(), reader: None, cursor: 0 }).collect();
    let mut tries = Instant::now() - Duration::from_secs(10);
    let mut quiet = Instant::now();
    let (mut lead, mut lead_rate) = (Lead::new(48000, Instant::now()), 48000);
    // The pace: 2 milliseconds (5 on the wall clock) while sound comes in or goes out, 20 milliseconds once all was
    // silent for 4 seconds (Ward-Beck-Audio-Tap#38). Why: four POD16s fed by silent announcer microphones took 4 % of
    // one core on an idle Tap.
    let mut pace = Pace::new(Instant::now(), Duration::from_millis(2), MIXER_REST);
    while !stop.load(Ordering::Acquire) {
        // Open each missing input again, each second.
        if inputs.iter().any(|input| !input.source.is_empty() && input.reader.is_none()) && tries.elapsed() >= Duration::from_secs(1) {
            tries = Instant::now();
            let mut why = Vec::new();
            for (index, input) in inputs.iter_mut().enumerate() {
                if input.source.is_empty() || input.reader.is_some() {
                    continue;
                }
                let name = if index == 2 { "DUCKER".to_string() } else { format!("INPUT {}", index + 1) };
                match Reader::open(&input.source) {
                    Some(reader) if (1..=MAX_CHANNELS).contains(&reader.channels()) => {
                        input.cursor = reader.head().unwrap_or(0);
                        let mut guard = lock(pod);
                        if index == 2 { guard.key_label = reader.label(); } else { guard.labels[index] = reader.label(); }
                        drop(guard);
                        input.reader = Some(reader);
                    }
                    Some(reader) => why.push(format!("{name}: {} channels (1 … {MAX_CHANNELS})", reader.channels())),
                    None => why.push(format!("{name}: {} not found", input.source)),
                }
            }
            open_output(id, pod, &inputs[..2]);
            lock(pod).error = why.join("; ");
        }
        // The clock is an input that runs in real time, else the wall clock. The other input gives what it has; the
        // rest is silence. The key is never the clock.
        if inputs[..2].iter().all(|input| input.reader.is_none()) {
            // Nothing comes in: write silence at the rate of the flow, so that the output is always there.
            if lock(pod).output.is_none() {
                open_silent(id, pod);
            }
            let (output, channels, rate) = { let guard = lock(pod); (guard.output.clone(), guard.channels.max(1), guard.rate.max(1)) };
            let frame_count = (rate as f64 * quiet.elapsed().as_secs_f64()) as usize;
            if frame_count > 0 {
                // The part of a frame that is left stays in the clock: else the output slips 50 milliseconds each 15
                // seconds or so.
                quiet = if frame_count < MAX_BLOCK { quiet + Duration::from_secs_f64(frame_count as f64 / rate as f64) } else { Instant::now() };
                if let Some(flow) = output {
                    wbs_mxl::write_planar(&flow, &vec![vec![0.0f64; frame_count.min(MAX_BLOCK)]; channels]);
                }
                let mut guard = lock(pod);
                guard.output_peak = vec![0.0; channels];
                guard.input_peak = Default::default();
            }
            // Silence only: a pass each 20 milliseconds keeps the output there (an input is looked for each second
            // above).
            std::thread::sleep(MIXER_REST);
            continue;
        }
        quiet = Instant::now();
        let rate = lock(pod).rate.max(1);
        if rate != lead_rate {
            (lead, lead_rate) = (Lead::new(rate, Instant::now()), rate);
        }
        let frame_count = frames(&mut inputs[..2], &mut lead, Instant::now());
        if frame_count == 0 {
            std::thread::sleep(if pace.resting(Instant::now()) { MIXER_REST } else { Duration::from_millis(5) });
            continue;
        }
        let blocks: Vec<Vec<Vec<f32>>> = inputs
            .iter_mut()
            .map(|input| { let available = input.available().min(frame_count); input.take(available) })
            .collect();
        let (output, mix) = {
            let mut guard = lock(pod);
            let channels = guard.channels.max(1);
            let meter_rate = guard.rate.max(1);
            let rate = meter_rate as f64;
            // The interrupt: a signal holds the program down for KEY_HOLD_SECONDS.
            if let Some(key_block) = blocks.get(2) {
                if inputs[2].reader.is_some() {
                    if !key_block.is_empty() {
                        peaks_at_rate(key_block, &mut guard.key_peak, meter_rate);
                    }
                    let limit = 10f32.powf(KEY_DECIBELS / 20.0);
                    let hot = key_block.iter().any(|channel| channel.iter().any(|sample| sample.abs() > limit));
                    guard.key_hold = if hot { KEY_HOLD_SECONDS * rate } else { (guard.key_hold - frame_count as f64).max(0.0) };
                } else {
                    guard.key_hold = 0.0;
                }
                guard.keyed = guard.key_hold > 0.0;
            }
            let time = if guard.fader.is_some() || guard.hands.is_some() { FADER_SECONDS } else { guard.time_seconds.max(SHORTEST_TIME) };
            let (target, step, mode) = (guard.target(), 1.0 / (time * rate), guard.mode);
            let mut mix = vec![vec![0.0f64; frame_count]; channels];
            // The gain of the program under the interrupt: down in CUT, back up in the fade time.
            let (low, down, up) = (gain(mode, 0.5), 1.0 / (SHORTEST_TIME * rate), 1.0 / (guard.time_seconds.max(SHORTEST_TIME) * rate));
            let key_on = guard.keyed;
            for frame in 0..frame_count {
                let key_target = if key_on { low } else { 1.0 };
                guard.key_gain = if guard.key_gain > key_target { (guard.key_gain - down).max(key_target) } else { (guard.key_gain + up).min(key_target) };
                let key_gain = guard.key_gain;
                // The faders move one sample towards their targets.
                let mut faders = guard.faders;
                advance(mode, &mut faders, target, step);
                guard.faders = faders;
                let (first_gain, second_gain) = (gain(mode, faders[0]) * key_gain, gain(mode, faders[1]) * key_gain);
                for (input, gain) in [(0usize, first_gain), (1, second_gain)] {
                    if gain == 0.0 {
                        continue;
                    }
                    for (channel, data) in blocks[input].iter().enumerate().take(channels) {
                        if let Some(sample) = data.get(frame) {
                            mix[channel][frame] += gain * *sample as f64;
                        }
                    }
                }
                // The interrupt is added on top, at unity.
                if key_on || key_gain < 1.0 {
                    if let Some(key_block) = blocks.get(2) {
                        for (channel, data) in key_block.iter().enumerate().take(channels) {
                            if let Some(sample) = data.get(frame) {
                                mix[channel][frame] += *sample as f64;
                            }
                        }
                    }
                }
            }
            for (input, block) in blocks.iter().enumerate().take(2) {
                if !block.is_empty() {
                    peaks_at_rate(block, &mut guard.input_peak[input], meter_rate);
                }
            }
            let mix32: Vec<Vec<f32>> = mix.iter().map(|channel| channel.iter().map(|sample| *sample as f32).collect()).collect();
            peaks_at_rate(&mix32, &mut guard.output_peak, meter_rate);
            (guard.output.clone(), mix)
        };
        // Sound in (the key too) or out keeps the short pace; a fader that moves too (its ramp must run smoothly).
        let moving = { let guard = lock(pod); guard.faders != guard.target() || guard.key_gain < 1.0 };
        let heard = blocks.iter().any(|block| loud(block)) || loud64(&mix) || moving;
        if let Some(flow) = output {
            wbs_mxl::write_planar(&flow, &mix);
        }
        // On the wall clock (no input runs) a pass each 5 milliseconds is enough; at rest one each 20 milliseconds.
        let wait = pace.after(heard, Instant::now());
        std::thread::sleep(if wait == MIXER_REST || lead.at().is_some() { wait } else { Duration::from_millis(5) });
    }
}

/// Opens the output of a POD16 that receives nothing: two channels at 48 kilohertz. Why: the output is always there.
fn open_silent(id: &str, pod: &Shared) {
    let mxl_engine = engine();
    let flow = Arc::new(MxlFlow::new(&mxl_engine.shm_base_dir(), &mxl_engine.domain_id(), &out_flow_id(id), &shown_name(id), 48000, 2, 48000 * RING_S, 256, "rack"));
    wbs_mxl::register_flow(flow.clone());
    let mut guard = lock(pod);
    guard.channels = 2;
    guard.rate = 48000;
    guard.output = Some(flow);
}

/// Opens the output of a POD16: as many channels as the wider input, at the rate of the first live input. It keeps
/// the flow when the width and the rate do not change.
///
/// Why: each routing point is any number of channels; a narrower input goes on the first channels of the output.
fn open_output(id: &str, pod: &Shared, inputs: &[Input]) {
    let live: Vec<&Reader> = inputs.iter().filter_map(|input| input.reader.as_ref()).collect();
    let Some(first) = live.first() else { return };
    let channels = live.iter().map(|reader| reader.channels()).max().unwrap_or(2);
    let rate = first.rate();
    if live.iter().any(|reader| reader.rate() != rate) {
        lock(pod).error = "INPUT 1 and INPUT 2 run at different rates".into();
    }
    {
        let guard = lock(pod);
        if guard.output.as_ref().is_some_and(|flow| flow.channel_count == channels && flow.sample_rate == rate) {
            return;
        }
    }
    close_output(pod);
    let mxl_engine = engine();
    let label = shown_name(id);
    let flow = Arc::new(MxlFlow::new(&mxl_engine.shm_base_dir(), &mxl_engine.domain_id(), &out_flow_id(id), &label, rate, channels, rate as usize * RING_S, 256, "rack"));
    wbs_mxl::register_flow(flow.clone());
    wbs_log::info("pods", &format!("{id}: writing {} ({channels} ch, {rate} Hz)", flow.flow_id));
    let mut guard = lock(pod);
    guard.channels = channels;
    guard.rate = rate;
    guard.output = Some(flow);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first input is fed by the output of the mixer itself: the output runs on, in real time, with and
    /// without another input (Ward-Beck-Audio-Tap#52).
    #[test]
    fn an_input_fed_by_its_own_output_does_not_stop_the_mixer() {
        let folder = std::env::temp_dir().join(format!("wbs-p160-loop-{}", std::process::id()));
        let flow = |id: &str| {
            let flow = Arc::new(MxlFlow::new(&folder.to_string_lossy(), "dom", id, id, 48000, 1, 480_000, 256, "rack"));
            flow.set_clock_locked(false);
            flow.birth();
            flow
        };
        let (output, source) = (flow("out"), flow("src"));
        let mut inputs: Vec<Input> = [&output, &source].iter().map(|flow| Input { source: flow.flow_id.clone(), reader: Some(Reader::Own((*flow).clone())), cursor: 0 }).collect();
        let start = Instant::now();
        let mut lead = Lead::new(48000, start);
        let mut all = 0;
        // 5 seconds in steps of 5 milliseconds; the other input comes after the first second.
        for step in 1..=1000u64 {
            if step > 200 {
                wbs_mxl::write_planar(&source, &[vec![0.5; 240]]);
            }
            let frame_count = frames(&mut inputs, &mut lead, start + Duration::from_millis(5 * step));
            for input in inputs.iter_mut() {
                let available = input.available().min(frame_count);
                input.cursor = (input.cursor + available) % 480_000;
            }
            if frame_count > 0 {
                wbs_mxl::write_planar(&output, &[vec![0.0; frame_count]]);
            }
            all += frame_count;
        }
        let _ = std::fs::remove_dir_all(&folder);
        assert!(all.abs_diff(5 * 48000) < 12_000, "{all} frames in 5 s");
    }
}

// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The audio worker of a POD16: reads INPUT 1, INPUT 2 and the DUCKER, mixes them on the fade law, and writes the
//! output flow.
//!
//! Why a separate file: the audio thread is one job, apart from the API (Application Programming Interface) and the
//! saved state. Used by: lib.rs (`start`), api.rs (`post`), store.rs (`restore`).

use crate::law::{advance, gain, FADER_SECONDS, KEY_DECIBELS, KEY_HOLD_SECONDS, SHORTEST_TIME};
use crate::{out_flow_id, shown_name, Pod, Shared};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wbs_mxl::{engine, MxlFlow};
use wbs_rackio::block_loop::{self, BlockWorker, Every};
use wbs_rackio::lead::Lead;
use wbs_rackio::pace::{loud, loud64, Pace, MIXER_REST};
use wbs_rackio::{lock, peaks_at_rate, Reader, MAXIMUM_BLOCK, MAXIMUM_CHANNELS, RING_SECONDS};

/// Starts the worker of a POD16, and stops its old worker first.
///
/// Why: each POD16 transmits (user, 2026-12-04: "each of these P160 modules shall generate an out"). With no inputs,
/// its flow is two channels of silence at 48 kilohertz, so that the router and the receivers can patch it.
pub(crate) fn run(id: &str, pod: &Shared) {
    let stop = take_over(pod);
    let (id, pod) = (id.to_string(), pod.clone());
    std::thread::Builder::new().name(format!("pod-{id}")).spawn(move || worker(&id, &pod, &stop)).ok();
}

/// Stops the worker of a POD16 and gives the stop flag of its next one. Why: in one step, so that two requests at the
/// same moment do not lose a flag: the worker of a lost flag would never stop.
fn take_over(pod: &Shared) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let mut guard = lock(pod);
    guard.error.clear();
    if let Some(old) = guard.stop.replace(stop.clone()) {
        old.store(true, Ordering::Release);
    }
    stop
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
    /// Gives the samples ready to read (at most MAXIMUM_BLOCK; an input that falls behind skips forward). A lost flow
    /// closes the reader.
    ///
    /// Why: the worker reads only what each input has.
    fn available(&mut self) -> usize {
        let Some(reader) = &self.reader else { return 0 };
        let Some(head) = reader.head() else {
            self.reader = None;
            return 0;
        };
        let length = reader.ring_length().max(1);
        let mut available = (head + length - self.cursor) % length;
        if available > MAXIMUM_BLOCK {
            self.cursor = (head + length - MAXIMUM_BLOCK) % length;
            available = MAXIMUM_BLOCK;
        }
        available
    }
    /// Lets all but the newest `frame_count` frames go. Why: what waited in an input while it was not the clock is old
    /// audio.
    fn keep(&mut self, frame_count: usize) {
        if let Some((head, length)) = self.reader.as_ref().and_then(|reader| reader.head().map(|head| (head, reader.ring_length().max(1)))) {
            self.cursor = (head + length - frame_count.min(length)) % length;
        }
    }
    /// Reads `sample_count` samples of each channel and moves the cursor on. Why: the worker mixes these blocks.
    fn take(&mut self, sample_count: usize) -> Vec<Vec<f32>> {
        let Some(reader) = &self.reader else { return Vec::new() };
        let length = reader.ring_length().max(1);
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
    let frame_count = lead.frames(&available, MAXIMUM_BLOCK, now);
    if let Some(clock) = lead.at().filter(|_| lead.at() != was) {
        inputs[clock].keep(frame_count);
    }
    frame_count
}

/// What the worker thread of one POD16 keeps from one pass to the next.
///
/// Why: `pass` (wbs_rackio `BlockWorker`) does one block and comes back, so a test can drive the mix one pass at a time.
struct Worker {
    id: String,
    pod: Shared,
    /// INPUT 1, INPUT 2, then the key of the DUCKER (read for its level, never mixed as a program).
    inputs: Vec<Input>,
    /// Opens the inputs that are not open, at most once a second.
    tries: Every,
    /// The last time of the clock for the silence that is written while no input is open.
    quiet: Instant,
    lead: Lead,
    lead_rate: u32,
    /// The pace: 2 milliseconds (5 on the wall clock) while sound comes in or goes out, 20 milliseconds once all was
    /// silent for 4 seconds (Ward-Beck-Audio-Tap#38). Why: four POD16s fed by silent announcer microphones took 4 % of
    /// one core on an idle Tap.
    pace: Pace,
}

impl Worker {
    /// Makes the worker of POD16 `id` with the sources that it has now, and no input open yet.
    fn new(id: &str, pod: &Shared) -> Worker {
        let (sources, key) = { let guard = lock(pod); (guard.inputs.clone(), guard.key.clone()) };
        Worker {
            id: id.to_string(),
            pod: pod.clone(),
            inputs: sources.iter().chain(std::iter::once(&key)).map(|source| Input { source: source.clone(), reader: None, cursor: 0 }).collect(),
            tries: Every::new(Duration::from_secs(1)),
            quiet: Instant::now(),
            lead: Lead::new(48000, Instant::now()),
            lead_rate: 48000,
            pace: Pace::new(Instant::now(), Duration::from_millis(2), MIXER_REST),
        }
    }

    /// Opens each missing input again, at most once a second, then the output that fits them.
    fn open_missing(&mut self) {
        let missing = self.inputs.iter().any(|input| !input.source.is_empty() && input.reader.is_none());
        if !missing || !self.tries.due(Instant::now()) {
            return;
        }
        let mut problems = Vec::new();
        for (number, input) in self.inputs.iter_mut().enumerate() {
            if input.source.is_empty() || input.reader.is_some() {
                continue;
            }
            open_input(&self.pod, number, input, &mut problems);
        }
        open_output(&self.id, &self.pod, &self.inputs[..2]);
        lock(&self.pod).error = problems.join("; ");
    }

    /// Writes the silence that is due at the rate of the flow, while no input is open. Why: the output is always
    /// there.
    fn write_silence(&mut self) {
        if lock(&self.pod).output.is_none() {
            open_silent(&self.id, &self.pod);
        }
        let (output, channels, rate) = { let guard = lock(&self.pod); (guard.output.clone(), guard.channels.max(1), guard.rate.max(1)) };
        let frame_count = (rate as f64 * self.quiet.elapsed().as_secs_f64()) as usize;
        if frame_count == 0 {
            return;
        }
        // The part of a frame that is left stays in the clock: else the output slips 50 milliseconds each 15
        // seconds or so.
        self.quiet = if frame_count < MAXIMUM_BLOCK { self.quiet + Duration::from_secs_f64(frame_count as f64 / rate as f64) } else { Instant::now() };
        if let Some(flow) = output {
            wbs_mxl::write_planar(&flow, &vec![vec![0.0f64; frame_count.min(MAXIMUM_BLOCK)]; channels]);
        }
        let mut guard = lock(&self.pod);
        guard.output_peak = vec![0.0; channels];
        guard.input_peak = Default::default();
    }

    /// Gives the frames to mix now from the clock (0: wait). The clock starts again when the rate of the flow changed.
    fn frames_due(&mut self) -> usize {
        let rate = lock(&self.pod).rate.max(1);
        if rate != self.lead_rate {
            (self.lead, self.lead_rate) = (Lead::new(rate, Instant::now()), rate);
        }
        frames(&mut self.inputs[..2], &mut self.lead, Instant::now())
    }

    /// Reads up to `frame_count` frames of each input, and of the key.
    fn read_blocks(&mut self, frame_count: usize) -> Vec<Vec<Vec<f32>>> {
        self.inputs
            .iter_mut()
            .map(|input| { let available = input.available().min(frame_count); input.take(available) })
            .collect()
    }

    /// Follows the DUCKER, mixes the blocks and sets the meters, all under one lock. Gives the output flow and the mix.
    fn mix(&self, blocks: &[Vec<Vec<f32>>], frame_count: usize) -> (Option<Arc<MxlFlow>>, Vec<Vec<f64>>) {
        let mut guard = lock(&self.pod);
        if let Some(key_block) = blocks.get(2) {
            follow_key(&mut guard, key_block, self.inputs[2].reader.is_some(), frame_count);
        }
        let mix = fade(&mut guard, blocks, frame_count);
        set_meters(&mut guard, blocks, &mix);
        (guard.output.clone(), mix)
    }
}

impl BlockWorker for Worker {
    /// Opens what is missing. Why: the sources are taken at the start; `run` makes a new worker when they change.
    fn rewire(&mut self) {
        self.open_missing();
    }

    /// Mixes the block that is due and writes the output, or silence while no input is open. Gives the time to wait
    /// before the next pass.
    fn mix_block(&mut self) -> Duration {
        // The clock is an input that runs in real time, else the wall clock. The other input gives what it has; the
        // rest is silence. The key is never the clock.
        if self.inputs[..2].iter().all(|input| input.reader.is_none()) {
            self.write_silence();
            // Silence only: a pass each 20 milliseconds keeps the output there (an input is looked for each second
            // above).
            return MIXER_REST;
        }
        self.quiet = Instant::now();
        let frame_count = self.frames_due();
        if frame_count == 0 {
            return block_loop::wait_without_a_block(&self.pace);
        }
        let blocks = self.read_blocks(frame_count);
        let (output, mix) = self.mix(&blocks, frame_count);
        // Sound in (the key too) or out keeps the short pace; a fader that moves too (its ramp must run smoothly).
        let moving = { let guard = lock(&self.pod); guard.faders != guard.target() || guard.key_gain < 1.0 };
        let heard = blocks.iter().any(|block| loud(block)) || loud64(&mix) || moving;
        if let Some(flow) = output {
            wbs_mxl::write_planar(&flow, &mix);
        }
        // On the wall clock (no input runs) a pass each 5 milliseconds is enough; at rest one each 20 milliseconds.
        let wait = self.pace.after(heard, Instant::now());
        if wait == MIXER_REST || self.lead.at().is_some() { wait } else { Duration::from_millis(5) }
    }
}

/// Opens input `number` (0: INPUT 1, 1: INPUT 2, 2: DUCKER) at its head and takes its label, or says in `problems` why
/// not.
fn open_input(pod: &Shared, number: usize, input: &mut Input, problems: &mut Vec<String>) {
    let name = if number == 2 { "DUCKER".to_string() } else { format!("INPUT {}", number + 1) };
    match Reader::open(&input.source) {
        Some(reader) if (1..=MAXIMUM_CHANNELS).contains(&reader.channels()) => {
            input.cursor = reader.head().unwrap_or(0);
            let mut guard = lock(pod);
            if number == 2 { guard.key_label = reader.label(); } else { guard.labels[number] = reader.label(); }
            drop(guard);
            input.reader = Some(reader);
        }
        Some(reader) => problems.push(format!("{name}: {} channels (1 … {MAXIMUM_CHANNELS})", reader.channels())),
        None => problems.push(format!("{name}: {} not found", input.source)),
    }
}

/// The interrupt: a signal on the DUCKER holds the program down for KEY_HOLD_SECONDS.
fn follow_key(pod: &mut Pod, key_block: &[Vec<f32>], key_open: bool, frame_count: usize) {
    let meter_rate = pod.rate.max(1);
    let rate = meter_rate as f64;
    if key_open {
        if !key_block.is_empty() {
            peaks_at_rate(key_block, &mut pod.key_peak, meter_rate);
        }
        let limit = 10f32.powf(KEY_DECIBELS / 20.0);
        let hot = key_block.iter().any(|channel| channel.iter().any(|sample| sample.abs() > limit));
        pod.key_hold = if hot { KEY_HOLD_SECONDS * rate } else { (pod.key_hold - frame_count as f64).max(0.0) };
    } else {
        pod.key_hold = 0.0;
    }
    pod.keyed = pod.key_hold > 0.0;
}

/// Moves the faders and the gain under the interrupt one sample at a time, and gives the mix of `frame_count` frames.
fn fade(pod: &mut Pod, blocks: &[Vec<Vec<f32>>], frame_count: usize) -> Vec<Vec<f64>> {
    let channels = pod.channels.max(1);
    let rate = pod.rate.max(1) as f64;
    let time = if pod.fader.is_some() || pod.hands.is_some() { FADER_SECONDS } else { pod.time_seconds.max(SHORTEST_TIME) };
    let (target, step, mode) = (pod.target(), 1.0 / (time * rate), pod.mode);
    let mut mix = vec![vec![0.0f64; frame_count]; channels];
    // The gain of the program under the interrupt: down in CUT, back up in the fade time.
    let (low, down, up) = (gain(mode, 0.5), 1.0 / (SHORTEST_TIME * rate), 1.0 / (pod.time_seconds.max(SHORTEST_TIME) * rate));
    let key_on = pod.keyed;
    for frame in 0..frame_count {
        let key_target = if key_on { low } else { 1.0 };
        pod.key_gain = if pod.key_gain > key_target { (pod.key_gain - down).max(key_target) } else { (pod.key_gain + up).min(key_target) };
        let key_gain = pod.key_gain;
        // The faders move one sample towards their targets.
        let mut faders = pod.faders;
        advance(mode, &mut faders, target, step);
        pod.faders = faders;
        let (first_gain, second_gain) = (gain(mode, faders[0]) * key_gain, gain(mode, faders[1]) * key_gain);
        for (input, gain) in [(0usize, first_gain), (1, second_gain)] {
            if gain != 0.0 {
                add_frame(&mut mix, &blocks[input], frame, gain);
            }
        }
        // The interrupt is added on top, at unity.
        if key_on || key_gain < 1.0 {
            if let Some(key_block) = blocks.get(2) {
                add_frame(&mut mix, key_block, frame, 1.0);
            }
        }
    }
    mix
}

/// Adds one frame of `block` times `gain` into the channels of `mix` that both have.
fn add_frame(mix: &mut [Vec<f64>], block: &[Vec<f32>], frame: usize, gain: f64) {
    for (channel_mix, data) in mix.iter_mut().zip(block) {
        if let Some(sample) = data.get(frame) {
            channel_mix[frame] += gain * *sample as f64;
        }
    }
}

/// Sets the held peaks of the two inputs and of the output.
fn set_meters(pod: &mut Pod, blocks: &[Vec<Vec<f32>>], mix: &[Vec<f64>]) {
    let meter_rate = pod.rate.max(1);
    for (input, block) in blocks.iter().enumerate().take(2) {
        if !block.is_empty() {
            peaks_at_rate(block, &mut pod.input_peak[input], meter_rate);
        }
    }
    let single_precision: Vec<Vec<f32>> = mix.iter().map(|channel| channel.iter().map(|sample| *sample as f32).collect()).collect();
    peaks_at_rate(&single_precision, &mut pod.output_peak, meter_rate);
}

/// Runs one POD16 on this thread until `stop`: each pass opens the inputs (again each second while one is missing),
/// follows the DUCKER, moves the faders one sample at a time, mixes, and writes the output.
///
/// Why: the POD16 is a fader between two MXL (Media eXchange Layer) flows. An input that runs in real time is the
/// clock (`frames`); with no input, the worker writes silence at the rate of the flow, so that the output is always
/// there. The two steps are those of wbs_rackio `BlockWorker`; the loop is not `block_loop::run`, which would give
/// this thread real-time priority, and a POD16 runs at ordinary priority.
fn worker(id: &str, pod: &Shared, stop: &AtomicBool) {
    let mut worker = Worker::new(id, pod);
    while !stop.load(Ordering::Acquire) {
        let wait = worker.pass();
        std::thread::sleep(wait);
    }
}

/// Opens the output of a POD16 that receives nothing: two channels at 48 kilohertz. Why: the output is always there.
fn open_silent(id: &str, pod: &Shared) {
    let mxl_engine = engine();
    let flow = Arc::new(MxlFlow::new(&mxl_engine.shared_memory_base_folder(), &mxl_engine.domain_id(), &out_flow_id(id), &shown_name(id), 48000, 2, 48000 * RING_SECONDS, 256, "rack"));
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
    let flow = Arc::new(MxlFlow::new(&mxl_engine.shared_memory_base_folder(), &mxl_engine.domain_id(), &out_flow_id(id), &label, rate, channels, rate as usize * RING_SECONDS, 256, "rack"));
    wbs_mxl::register_flow(flow.clone());
    wbs_log::information("pods", &format!("{id}: writing {} ({channels} ch, {rate} Hz)", flow.flow_id));
    let mut guard = lock(pod);
    guard.channels = channels;
    guard.rate = rate;
    guard.output = Some(flow);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two requests at the same moment stop each worker but the last.
    #[test]
    fn requests_at_the_same_moment_leave_one_worker() {
        let pod: Shared = Arc::new(std::sync::Mutex::new(crate::Pod::new()));
        let flags: Vec<Arc<AtomicBool>> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..8).map(|_| scope.spawn(|| (0..500).map(|_| take_over(&pod)).collect::<Vec<_>>())).collect();
            threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
        });
        assert_eq!(flags.iter().filter(|flag| !flag.load(Ordering::Acquire)).count(), 1);
    }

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

    /// One pass writes each sample of INPUT 1 and INPUT 2 with the gains of its own step of the fade.
    #[test]
    fn a_pass_writes_every_sample_of_the_fade() {
        const FRAMES: usize = 480;
        let source = |id: &str| {
            // The rings of a test are in a folder of its own (wbs_log::test_folder), not in one that two programs share.
            std::env::remove_var("WBS_SHM_BASE");
            let media = engine();
            let flow = Arc::new(MxlFlow::new(&media.shared_memory_base_folder(), &media.domain_id(), id, id, 48000, 1, 480_000, 256, "rack"));
            flow.birth();
            flow.set_clock_locked(false);
            wbs_mxl::register_flow(flow.clone());
            flow
        };
        let (first, second) = (source("wbs-p160-test-first"), source("wbs-p160-test-second"));
        let shared = crate::pod("POD16.99").unwrap();
        lock(&shared).inputs = [first.flow_id.clone(), second.flow_id.clone()];
        let mut worker = Worker::new("POD16.99", &shared);
        // A clock from the future gives no frames: the first pass only opens the inputs and the output.
        worker.lead = Lead::new(48000, Instant::now() + Duration::from_secs(60));
        worker.pass();
        let output = lock(&shared).output.clone().unwrap();
        output.birth();
        output.set_clock_locked(false);
        lock(&shared).select = 2; // fade from INPUT 1 to INPUT 2 in 1 second
        let samples = |scale: f64| -> Vec<f64> { (0..FRAMES).map(|frame| scale * (frame + 1) as f64 / FRAMES as f64).collect() };
        let (first_block, second_block) = (samples(0.5), samples(-0.25));
        first.write_planar(std::slice::from_ref(&first_block));
        second.write_planar(std::slice::from_ref(&second_block));
        worker.lead = Lead::new(48000, Instant::now() - Duration::from_millis(200));

        worker.pass();

        let length = output.buffer_length;
        let written = output.read_planar((output.write_head() + length - FRAMES) % length, FRAMES);
        let mode = lock(&shared).mode;
        let mut faders = [1.0, 0.0];
        for frame in 0..FRAMES {
            advance(mode, &mut faders, [0.0, 1.0], 1.0 / 48000.0);
            // The samples go through the source rings as 32 bits.
            let expected = gain(mode, faders[0]) * f64::from(first_block[frame] as f32) + gain(mode, faders[1]) * f64::from(second_block[frame] as f32);
            assert_eq!(written[0][frame], expected as f32, "frame {frame}");
        }
        assert_eq!(lock(&shared).faders, faders);
    }
}

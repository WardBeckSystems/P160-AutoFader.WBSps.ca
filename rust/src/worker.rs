// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The audio worker of a POD16: reads INPUT 1, INPUT 2 and the DUCKER, mixes them on the fade law, and writes the
//! output flow.
//!
//! Why a separate file: the audio thread is one job, apart from the API (Application Programming Interface) and the
//! saved state. Used by: lib.rs (`start`), api.rs (`post`), store.rs (`restore`). The opener thread of the POD16
//! (wbs_rackio opener.rs, clerk.rs) opens and closes the inputs and makes the output, and each buffer stays from pass to
//! pass, so that a pass opens no file and allocates nothing (WardBeckSystems/WBSps.ca-Site-building-tools#64;
//! allocation_tests.rs is the proof).

use crate::clerk::PodClerk;
use crate::law::{advance, gain, FADER_SECONDS, KEY_DECIBELS, KEY_HOLD_SECONDS, SHORTEST_TIME};
use crate::{Pod, Shared};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wbs_rackio::block_loop::{self, BlockWorker};
use wbs_rackio::lead::Lead;
use wbs_rackio::opener::Opener;
use wbs_rackio::pace::{loud, loud64, Pace, MIXER_REST};
use wbs_rackio::{hold_peak, lock, peaks_at_rate, real_time, Buffers, HeldReader, MAXIMUM_BLOCK, MAXIMUM_CHANNELS};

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

/// The inputs of a POD16: INPUT 1, INPUT 2, then the key of the DUCKER.
const INPUTS: usize = 3;
/// The width and the rate of a POD16 that receives nothing. Why: the output is always there.
const SILENT_OUTPUT: (usize, u32) = (2, 48000);

/// One input. The opener has the name of its flow.
#[derive(Default)]
struct Input {
    reader: Option<HeldReader>,
    /// The opener thread opens the flow now.
    is_waiting: bool,
}

/// The block of an input: None with no flow, no channels while the flow opens.
type Block<'block> = Option<&'block [Vec<f32>]>;

impl Input {
    /// Gives the samples ready to read (at most MAXIMUM_BLOCK; an input that falls behind skips forward), or None when no
    /// flow is open. A flow that opens now counts as an open one with no samples, so that it stays the clock.
    fn available(&mut self) -> Option<usize> {
        match &mut self.reader {
            Some(reader) => Some(reader.available().unwrap_or(0)),
            None => self.is_waiting.then_some(0),
        }
    }
    /// Reads what each channel has, at most `frame_count` samples. Why the check first: a read of a flow that its writer
    /// made again would make its old files again.
    fn take(&mut self, frame_count: usize) -> Block<'_> {
        match &mut self.reader {
            Some(reader) if !reader.is_let_go() => {
                let ready = reader.available().unwrap_or(0).min(frame_count);
                Some(reader.read(ready, ready))
            }
            Some(_) => None,
            None => self.is_waiting.then_some(&[]),
        }
    }
}

/// Gives the frames to mix now (0: wait): an input that gives frames in real time is the clock, else the wall clock
/// (wbs_rackio lead.rs).
///
/// Why: the first open input was the clock. When it was fed by the POD16's own output, the mixer waited for itself
/// for good (Ward-Beck-Audio-Tap#52).
fn frames(inputs: &mut [Input], lead: &mut Lead, now: Instant) -> usize {
    let ready: [Option<usize>; INPUTS] = std::array::from_fn(|number| inputs.get_mut(number).and_then(Input::available));
    let was = lead.at();
    let frame_count = lead.frames(&ready, MAXIMUM_BLOCK, now);
    if let Some(clock) = lead.at().filter(|_| lead.at() != was) {
        // What waited in the input while it was not the clock is old audio.
        if let Some(reader) = &mut inputs[clock].reader {
            reader.keep(frame_count);
        }
    }
    frame_count
}

/// What the worker thread of one POD16 keeps from one pass to the next.
///
/// Why: `pass` (wbs_rackio `BlockWorker`) does one block and comes back, so a test can drive the mix one pass at a time.
struct Worker {
    /// The time now. A test gives its own.
    now: fn() -> Instant,
    pod: Shared,
    /// INPUT 1, INPUT 2, then the key of the DUCKER (read for its level, never mixed as a program).
    inputs: [Input; INPUTS],
    /// The thread that opens and closes the inputs, one place for each, and makes the output.
    opener: Opener,
    /// The last time of the clock for the silence that is written while no input is open.
    quiet: Instant,
    lead: Lead,
    lead_rate: u32,
    /// The pace: 2 milliseconds (5 on the wall clock) while sound comes in or goes out, 20 milliseconds once all was
    /// silent for 4 seconds (Ward-Beck-Audio-Tap#38). Why: four POD16s fed by silent announcer microphones took 4 % of
    /// one core on an idle Tap.
    pace: Pace,
    /// The block of the output.
    mixed: Buffers<f64>,
}

impl Worker {
    /// Makes the worker of a POD16 with the sources that it has now, and no input open yet.
    fn new(pod: &Shared, now: fn() -> Instant, mut opener: Opener) -> Worker {
        {
            let guard = lock(pod);
            for (number, source) in guard.inputs.iter().chain([&guard.key]).enumerate() {
                opener.want(number, source, now());
            }
        }
        opener.ask(); // the error text follows the sources
        Worker {
            now,
            pod: pod.clone(),
            inputs: Default::default(),
            opener,
            quiet: now(),
            lead: Lead::new(SILENT_OUTPUT.1, now()),
            lead_rate: SILENT_OUTPUT.1,
            pace: Pace::new(now(), Duration::from_millis(2), MIXER_REST),
            mixed: Buffers::new(MAXIMUM_CHANNELS),
        }
    }

    /// Gives the readers of the flows that were made again back, and takes what was opened since the last pass, each from
    /// its head.
    fn meet(&mut self) {
        let Worker { inputs, opener, now, .. } = self;
        let now = now();
        for (number, input) in inputs.iter_mut().enumerate() {
            if let Some(reader) = input.reader.take_if(|reader| reader.is_let_go()) {
                opener.again(number, reader, now);
            }
        }
        opener.meet(|number, reader| inputs[number].reader.replace(reader));
        for (number, input) in inputs.iter_mut().enumerate() {
            input.is_waiting = input.reader.is_none() && opener.is_waiting(number, now);
        }
    }

    /// Says which output the POD16 must have: as many channels as the wider input, at the rate of the first open one, and
    /// asks the opener thread for it when it is another one. With no open input the output stays; the first one of a POD16
    /// that receives nothing is `SILENT_OUTPUT`.
    fn want_output(&mut self) {
        let is_waiting = self.inputs[..2].iter().any(|input| input.is_waiting);
        let mut open = self.inputs[..2].iter().filter_map(|input| input.reader.as_ref()).map(|reader| (reader.reader().channels(), reader.reader().rate()));
        let first = open.next();
        let second = open.next();
        let mut pod = lock(&self.pod);
        pod.rates_differ = first.zip(second).is_some_and(|(first, second)| first.1 != second.1);
        match first {
            Some((channels, rate)) if !is_waiting => pod.wanted = Some((channels.max(second.map_or(0, |second| second.0)), rate)),
            None if !is_waiting && pod.output.is_none() => pod.wanted = Some(SILENT_OUTPUT),
            _ => {}
        }
        if !pod.has_wanted_output() {
            self.opener.ask();
        }
    }

    /// Writes the silence that is due at the rate of the flow, while no input is open. Why: the output is always
    /// there.
    fn write_silence(&mut self) {
        let mut guard = lock(&self.pod);
        let (channels, rate) = (guard.channels.max(1), guard.rate.max(1));
        let now = (self.now)();
        let frame_count = (rate as f64 * now.saturating_duration_since(self.quiet).as_secs_f64()) as usize;
        if frame_count == 0 {
            return;
        }
        // The part of a frame that is left stays in the clock: else the output slips 50 milliseconds each 15
        // seconds or so.
        self.quiet = if frame_count < MAXIMUM_BLOCK { self.quiet + Duration::from_secs_f64(frame_count as f64 / rate as f64) } else { now };
        if let Some(flow) = &guard.output {
            wbs_mxl::write_planar(flow, self.mixed.silent(channels, frame_count.min(MAXIMUM_BLOCK)));
        }
        guard.output_peak.clear();
        guard.output_peak.resize(channels, 0.0);
        guard.input_peak.iter_mut().for_each(Vec::clear);
    }

    /// Gives the frames to mix now from the clock (0: wait). The clock starts again when the rate of the flow changed.
    /// None are due while the opener thread makes the first output, or the output at another rate.
    fn frames_due(&mut self) -> usize {
        let (rate, wanted) = { let guard = lock(&self.pod); (guard.rate, guard.wanted) };
        if rate == 0 || wanted.is_some_and(|(_, wanted_rate)| wanted_rate != rate) {
            return 0;
        }
        if rate != self.lead_rate {
            (self.lead, self.lead_rate) = (Lead::new(rate, (self.now)()), rate);
        }
        frames(&mut self.inputs[..2], &mut self.lead, (self.now)())
    }

    /// Reads up to `frame_count` frames of each input and of the key, follows the DUCKER, mixes, sets the meters and writes
    /// the output, all under one lock. Gives true when sound comes in (the key too) or goes out, or a fader moves: its ramp
    /// must run smoothly.
    ///
    /// Why the output too: the opener thread takes a flow out under the lock before it closes the flow (clerk.rs). The
    /// inputs are read before it: a read waits while the Tap sleeps.
    fn mix(&mut self, frame_count: usize) -> bool {
        let mut inputs = self.inputs.iter_mut();
        let blocks: [Block; INPUTS] = std::array::from_fn(|_| inputs.next().and_then(|input| input.take(frame_count)));
        let mut guard = lock(&self.pod);
        let pod = &mut *guard;
        follow_key(pod, blocks[2], frame_count);
        // Until the opener thread has made the output again at its new width, it goes on at the old one.
        let mix = self.mixed.silent(pod.channels.max(1), frame_count);
        fade(pod, &blocks, mix);
        set_meters(pod, &blocks, mix);
        if let Some(flow) = &pod.output {
            wbs_mxl::write_planar(flow, mix);
        }
        blocks.iter().flatten().any(|block| loud(block)) || loud64(mix) || pod.faders != pod.target() || pod.key_gain < 1.0
    }
}

impl BlockWorker for Worker {
    /// Takes what was opened, and says which output it needs. Why: the sources are taken at the start; `run` makes a new
    /// worker when they change.
    fn rewire(&mut self) {
        self.meet();
        self.want_output();
    }

    /// Mixes the block that is due and writes the output, or silence while no input is open. Gives the time to wait
    /// before the next pass.
    fn mix_block(&mut self) -> Duration {
        // The clock is an input that runs in real time, else the wall clock. The other input gives what it has; the
        // rest is silence. The key is never the clock.
        if self.inputs[..2].iter().all(|input| input.reader.is_none() && !input.is_waiting) {
            self.write_silence();
            // Silence only: a pass each 20 milliseconds keeps the output there (the opener thread looks for an input each
            // second).
            return MIXER_REST;
        }
        self.quiet = (self.now)();
        let frame_count = self.frames_due();
        if frame_count == 0 {
            return block_loop::wait_without_a_block(&self.pace);
        }
        let heard = self.mix(frame_count);
        // On the wall clock (no input runs) a pass each 5 milliseconds is enough; at rest one each 20 milliseconds.
        let wait = self.pace.after(heard, (self.now)());
        if wait == MIXER_REST || self.lead.at().is_some() { wait } else { Duration::from_millis(5) }
    }
}

/// The interrupt: a signal on the DUCKER holds the program down for KEY_HOLD_SECONDS.
fn follow_key(pod: &mut Pod, key_block: Block, frame_count: usize) {
    let meter_rate = pod.rate.max(1);
    let rate = meter_rate as f64;
    if let Some(key_block) = key_block {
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

/// Moves the faders and the gain under the interrupt one sample at a time, and adds the inputs into the silent `mix`.
fn fade(pod: &mut Pod, blocks: &[Block; INPUTS], mix: &mut [Vec<f64>]) {
    let rate = pod.rate.max(1) as f64;
    let time = if pod.fader.is_some() || pod.hands.is_some() { FADER_SECONDS } else { pod.time_seconds.max(SHORTEST_TIME) };
    let (target, step, mode) = (pod.target(), 1.0 / (time * rate), pod.mode);
    let [first, second, key_block] = blocks.map(Option::unwrap_or_default);
    // The gain of the program under the interrupt: down in CUT, back up in the fade time.
    let (low, down, up) = (gain(mode, 0.5), 1.0 / (SHORTEST_TIME * rate), 1.0 / (pod.time_seconds.max(SHORTEST_TIME) * rate));
    let key_on = pod.keyed;
    for frame in 0..mix.first().map_or(0, Vec::len) {
        let key_target = if key_on { low } else { 1.0 };
        pod.key_gain = if pod.key_gain > key_target { (pod.key_gain - down).max(key_target) } else { (pod.key_gain + up).min(key_target) };
        let key_gain = pod.key_gain;
        // The faders move one sample towards their targets.
        advance(mode, &mut pod.faders, target, step);
        let (first_gain, second_gain) = (gain(mode, pod.faders[0]) * key_gain, gain(mode, pod.faders[1]) * key_gain);
        for (block, gain) in [(first, first_gain), (second, second_gain)] {
            if gain != 0.0 {
                add_frame(mix, block, frame, gain);
            }
        }
        // The interrupt is added on top, at unity.
        if key_on || key_gain < 1.0 {
            add_frame(mix, key_block, frame, 1.0);
        }
    }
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
fn set_meters(pod: &mut Pod, blocks: &[Block; INPUTS], mix: &[Vec<f64>]) {
    let meter_rate = pod.rate.max(1);
    for (held, block) in pod.input_peak.iter_mut().zip(blocks) {
        if let Some(block) = block.filter(|block| !block.is_empty()) {
            peaks_at_rate(block, held, meter_rate);
        }
    }
    pod.output_peak.resize(mix.len(), 0.0);
    for (held_peak, channel) in pod.output_peak.iter_mut().zip(mix) {
        hold_peak(held_peak, channel.iter().map(|sample| *sample as f32), channel.len(), meter_rate);
    }
}

/// Runs one POD16 on this thread until `stop`: each pass takes the inputs that were opened, follows the DUCKER, moves the
/// faders one sample at a time, mixes, and writes the output.
///
/// Why: the POD16 is a fader between two MXL (Media eXchange Layer) flows. An input that runs in real time is the
/// clock (`frames`); with no input, the worker writes silence at the rate of the flow, so that the output is always
/// there. The two steps are those of wbs_rackio `BlockWorker`; the loop is not `block_loop::run`, which would give
/// this thread real-time priority, and a POD16 runs at ordinary priority. It is an audio thread all the same: wbs_mxl
/// leaves its file work to another thread.
fn worker(id: &str, pod: &Shared, stop: &AtomicBool) {
    let opener = Opener::start(&format!("open-{id}"), INPUTS, PodClerk::new(id, pod));
    let mut worker = Worker::new(pod, Instant::now, opener);
    real_time::declare_audio_thread();
    while !stop.load(Ordering::Acquire) {
        let wait = worker.pass();
        std::thread::sleep(wait);
    }
}

/// The recorded blocks of a run.
#[cfg(test)]
#[path = "recording_tests.rs"]
mod recording_tests;

/// The proof that a warm pass allocates nothing and opens no file, and what comes later.
#[cfg(test)]
#[path = "allocation_tests.rs"]
mod allocation_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use wbs_mxl::{engine, MxlFlow};
    use wbs_rackio::Reader;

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
        let mut inputs: Vec<Input> = [&output, &source].iter().map(|flow| Input { reader: HeldReader::new(Reader::Own((*flow).clone())), is_waiting: false }).collect();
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
                input.take(frame_count);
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
        let mut worker = Worker::new(&shared, Instant::now, Opener::new(INPUTS));
        // A clock from the future gives no frames: the first passes only take the inputs and the output.
        worker.lead = Lead::new(48000, Instant::now() + Duration::from_secs(60));
        let mut clerk = PodClerk::new("POD16.99", &shared);
        for _look in 0..3 {
            worker.pass();
            worker.opener.desk().look(Instant::now(), &mut clerk);
        }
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

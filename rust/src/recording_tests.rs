// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The blocks of a POD16 in a run that is the same each time, with noise in the inputs: each sample, its place and the
//! meters, compared with `tests/golden/recorded-blocks.json` (WardBeckSystems/WBSps.ca-Site-building-tools#64).
//!
//! The test gives the clock (wbs-pass-proof `TestClock`). The changes come while the clock stands still.
//!
//! A meant change of the sound: `WBS_GOLDEN_BLESS=1 cargo test -p wbs-pods recorded`, then commit the file. The whole
//! recording: `WBS_RECORD_FILE=<file>`.

use super::{PodClerk, Worker, INPUTS};
use crate::{Mode, Pod, Shared};
use serde_json::{json, Map, Value};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use wbs_pass_proof::{Noise, Recording, TestClock};
use wbs_rackio::block_loop::BlockWorker;
use wbs_rackio::lock;
use wbs_rackio::opener::Opener;

/// The time between two passes, and its frames at 48 kHz.
const STEP: Duration = Duration::from_millis(2);
const STEP_FRAMES: usize = 96;
/// The POD16 of these tests.
const ID: &str = "POD16.98";
/// The width of each source of the test, by its number. The last one is for the DUCKER.
const WIDTHS: [usize; 4] = [1, 2, 6, 1];

/// Gives the name of source `source_index`.
pub(super) fn source_name(source_index: usize) -> String {
    format!("test-pod-source-{}", source_index + 1)
}

/// Keeps the POD16 of these tests, its flows and the clock for one test at a time.
pub(super) fn alone() -> MutexGuard<'static, ()> {
    static ALONE: Mutex<()> = Mutex::new(());
    lock(&ALONE)
}

/// The POD16 with its sources, driven by the test.
pub(super) struct Studio {
    pub(super) pod: Shared,
    pub(super) worker: Worker,
    clerk: PodClerk,
    sources: Vec<Noise>,
    recording: Recording,
    pass: usize,
}

impl Studio {
    /// Makes the POD16 as new, with sources of several widths.
    pub(super) fn new() -> Studio {
        TestClock::start_again();
        let mut sources: Vec<Noise> = WIDTHS.iter().enumerate().map(|(source_index, width)| Noise::new(&source_name(source_index), *width, 0.2)).collect();
        sources.iter_mut().for_each(|source| source.write(STEP_FRAMES)); // their places are the clock's
        let pod = crate::pod(ID).expect("a good id");
        *lock(&pod) = Pod::new();
        let worker = Worker::new(&pod, TestClock::now, Opener::new(INPUTS));
        Studio { clerk: PodClerk::new(ID, &pod), pod, worker, sources, recording: Recording::new("wbs-pod-pod16-98"), pass: 0 }
    }

    /// Changes the sources, with a new worker as `run` makes it, while the clock stands still.
    pub(super) fn patch(&mut self, first: &str, second: &str, key: &str) {
        {
            let mut pod = lock(&self.pod);
            (pod.inputs, pod.key) = ([first.to_string(), second.to_string()], key.to_string());
            pod.error.clear();
        }
        self.clerk = PodClerk::new(ID, &self.pod);
        self.worker = Worker::new(&self.pod, TestClock::now, Opener::new(INPUTS));
    }

    /// Lets the worker take a change while the clock stands still.
    pub(super) fn settle(&mut self) {
        for _look in 0..3 {
            self.worker.pass();
            self.recording.follow();
            self.look();
            self.recording.follow();
        }
        self.worker.pass();
        self.recording.take();
    }

    /// Does one look of the opener thread. Why: the test has no thread, so that each run is the same.
    pub(super) fn look(&mut self) {
        self.worker.opener.desk().look(TestClock::now(), &mut self.clerk);
    }

    /// Moves the clock one step on, and writes each source that `runs`.
    pub(super) fn feed(&mut self, runs: impl Fn(usize) -> bool) {
        TestClock::advance(STEP);
        self.pass += 1;
        for (source_index, source) in self.sources.iter_mut().enumerate() {
            // Each source rests one pass in seven, another one each time, and gives its frames on the next.
            let place = (self.pass + source_index) % 7;
            if runs(source_index) && place != 0 {
                source.write(if place == 1 { 2 * STEP_FRAMES } else { STEP_FRAMES });
            }
        }
    }

    /// Does `passes` recorded passes.
    pub(super) fn run(&mut self, passes: usize, runs: impl Fn(usize) -> bool) {
        for _pass in 0..passes {
            self.feed(&runs);
            self.worker.pass();
            self.look();
            self.recording.take();
        }
    }

    /// Makes the source `source_index` again, with `channels` channels, as its writer does.
    pub(super) fn make_again(&mut self, source_index: usize, channels: usize) {
        let before = std::mem::replace(&mut self.sources[source_index], Noise::new(&source_name(source_index), channels, 0.2));
        before.flow.close();
        self.sources[source_index].write(STEP_FRAMES);
    }

    /// Gives the digest of the output until now, and the POD16 as text: no reading of numbers can change it.
    fn result(&self) -> Value {
        json!({"flows": self.recording.digests(), "pod": lock(&self.pod).json(ID).to_string()})
    }
}

/// Tells if a source is a program, not the key.
fn program(source_index: usize) -> bool {
    source_index != 3
}

#[test]
fn the_recorded_blocks_are_the_same() {
    let _alone = alone();
    let mut results = Map::new();
    let mut studio = Studio::new();
    studio.settle();
    studio.run(60, |_| true); // no input: silence
    results.insert("silence".into(), studio.result());

    studio.patch(&source_name(0), &source_name(1), &source_name(3));
    studio.settle();
    studio.run(100, program);
    (lock(&studio.pod).select, lock(&studio.pod).time_seconds) = (2, 0.2);
    studio.run(150, program);
    results.insert("log fade".into(), studio.result());

    // The interrupt speaks, then it stops and the program comes back.
    studio.run(60, |_| true);
    studio.run(500, program);
    lock(&studio.pod).mode = Mode::V;
    lock(&studio.pod).duck = true;
    studio.run(150, program);
    results.insert("ducked".into(), studio.result());

    // By hand past unity, and the clock stops.
    lock(&studio.pod).hands = Some([0.6, 1.2]);
    studio.run(100, |source_index| source_index == 1);
    lock(&studio.pod).mode = Mode::Cross;
    studio.run(100, |_| false);
    results.insert("hands".into(), studio.result());

    studio.patch(&source_name(2), &source_name(1), "test-missing");
    studio.settle();
    studio.run(200, |_| true);
    results.insert("wider".into(), studio.result());

    studio.patch("", "", "");
    studio.settle();
    studio.run(50, |_| true);
    results.insert("silence again".into(), studio.result());

    studio.recording.write_file();
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/recorded-blocks.json");
    Recording::check(&golden, &Value::Object(results));
}

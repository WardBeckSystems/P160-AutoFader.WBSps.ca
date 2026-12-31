// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The times of a POD16 beside its FADE TIME: a time of its own for the input that falls, and a delay before each
//! direction of a take (XTM (Ward-Beck XTM console) #446).
//!
//! Why a separate file: what moves the faders, and when, is one job with no audio in it, so the tests run it one sample
//! at a time. Used by: lib.rs (the state and the answer), worker.rs (each sample), api.rs (the keys), store.rs (pods.json).
//!
//! The FADE TIME (`time_s`) is the time IN: the input that rises. Each time here starts at 0, and a POD16 whose times
//! are all 0 fades as it did before these times were there.

use crate::law::{advance_apart, FADER_SECONDS, LONGEST_TIME, SHORTEST_TIME};
use crate::Pod;
use serde_json::{Map, Value};

/// The longest delay before a direction of a take starts, seconds.
pub const LONGEST_DELAY: f64 = 10.0;

/// The names of the times on the wire and in pods.json, each in seconds.
pub(crate) const FIELDS: [&str; 3] = ["time_out_s", "delay_in_s", "delay_out_s"];

/// The saved times of one POD16 beside its FADE TIME, seconds.
///
/// Why: the input that falls can have a time of its own, and each direction can wait after the INPUT key.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(crate) struct Timing {
    /// The time OUT, of the input that falls. 0: the same as the time IN.
    pub(crate) time_out_seconds: f64,
    /// The wait after an INPUT key before the new input rises.
    pub(crate) delay_in_seconds: f64,
    /// The wait after an INPUT key before the old input falls.
    pub(crate) delay_out_seconds: f64,
}

impl Timing {
    /// Sets the time with the wire name `field`, inside its range. A time OUT below the shortest fade is 0: the same as
    /// the time IN. Why: the API (Application Programming Interface) and pods.json give the times by these names.
    pub(crate) fn put(&mut self, field: &str, seconds: f64) {
        match field {
            "time_out_s" => self.time_out_seconds = if seconds < SHORTEST_TIME { 0.0 } else { seconds.min(LONGEST_TIME) },
            "delay_in_s" => self.delay_in_seconds = seconds.clamp(0.0, LONGEST_DELAY),
            "delay_out_s" => self.delay_out_seconds = seconds.clamp(0.0, LONGEST_DELAY),
            _ => {}
        }
    }

    /// Sets each time that the request names. A time that is not a number is refused. Why: a recall can write the
    /// times in any order, each alone.
    pub(crate) fn read(&mut self, request: &Map<String, Value>) -> Result<(), String> {
        for field in FIELDS {
            if let Some(value) = request.get(field) {
                self.put(field, value.as_f64().filter(|seconds| seconds.is_finite()).ok_or(format!("{field} must be a number of seconds"))?);
            }
        }
        Ok(())
    }

    /// Gives the times of a saved POD16. A time that the file does not have is 0. Why: a pods.json of before these
    /// times gives the fade of before.
    pub(crate) fn saved(value: &Value) -> Timing {
        let mut timing = Timing::default();
        for field in FIELDS {
            timing.put(field, value.get(field).and_then(Value::as_f64).filter(|seconds| seconds.is_finite()).unwrap_or(0.0));
        }
        timing
    }

    /// Gives the time of the input that falls, for the time IN `time_in_seconds`.
    pub(crate) fn falling_seconds(&self, time_in_seconds: f64) -> f64 {
        if self.time_out_seconds > 0.0 { self.time_out_seconds } else { time_in_seconds }
    }
}

/// One take: what an INPUT key started. The delays count from its press.
///
/// Why: DUCK and a hand have no delay, so only a take keeps the count.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Take {
    /// The samples since the press.
    frames: f64,
}

impl Take {
    /// Makes the take of an INPUT key that was pressed now.
    fn new() -> Take {
        Take { frames: 0.0 }
    }
}

impl Pod {
    /// Takes an INPUT key: fades to input `select` (1 or 2) and takes the faders back from DUCK and from a hand. The
    /// other key starts a new take from where the faders are. The same key again leaves a running take as it is.
    ///
    /// Why: the delays count from the press that changed the input, and a second push must not start them again.
    pub(crate) fn press_input(&mut self, select: u8) {
        if select != self.select {
            self.take = Some(Take::new());
        }
        self.select = select;
        self.duck = false;
        self.fader = None;
        self.hands = None;
    }

    /// Ends the take: its delays are over. Why: DUCK and a hand win at any moment, with no delay.
    pub(crate) fn end_take(&mut self) {
        self.take = None;
    }

    /// Gives the step of one sample for the fader that rises and for the one that falls, at `rate` samples a second. A
    /// hand has both at once. A direction whose delay still runs has a step of 0.
    fn steps(&self, rate: f64) -> (f64, f64) {
        if self.fader.is_some() || self.hands.is_some() {
            let step = 1.0 / (FADER_SECONDS * rate);
            return (step, step);
        }
        let time_in_seconds = self.time_seconds.max(SHORTEST_TIME);
        let waited = self.take.map(|take| take.frames);
        let step = |seconds: f64, delay_seconds: f64| if waited.is_some_and(|frames| frames < delay_seconds * rate) { 0.0 } else { 1.0 / (seconds * rate) };
        (step(time_in_seconds, self.timing.delay_in_seconds), step(self.timing.falling_seconds(time_in_seconds), self.timing.delay_out_seconds))
    }

    /// Moves the two faders one sample towards their targets, each direction in its own time and after its own delay,
    /// and counts the sample of the take.
    ///
    /// Why: the worker calls it once for each sample.
    pub(crate) fn move_faders(&mut self, rate: f64) {
        let target = self.target();
        let (rising_step, falling_step) = self.steps(rate);
        advance_apart(self.mode, &mut self.faders, target, rising_step, falling_step);
        if let Some(take) = &mut self.take {
            take.frames += 1.0;
            if self.faders == target {
                self.take = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::law::{advance, targets, Mode};

    /// The samples of one second in these tests.
    const RATE: f64 = 1000.0;

    /// Runs a POD16 for `samples` samples, and gives for each fader the sample of its first move and the sample at
    /// which it came to its target (0: never).
    fn run(pod: &mut Pod, samples: usize) -> [(usize, usize); 2] {
        let mut seen = [(0, 0); 2];
        for sample in 1..=samples {
            let before = pod.faders;
            pod.move_faders(RATE);
            for fader in 0..2 {
                if seen[fader].0 == 0 && pod.faders[fader] != before[fader] { seen[fader].0 = sample; }
                if seen[fader].1 == 0 && pod.faders[fader] != before[fader] && pod.faders[fader] == pod.target()[fader] { seen[fader].1 = sample; }
            }
        }
        seen
    }

    /// Makes a POD16 on INPUT 1 with a time IN of 0.1 seconds and the times given by their wire names.
    fn pod_with(mode: Mode, times: &[(&str, f64)]) -> Pod {
        let mut pod = Pod::new();
        (pod.mode, pod.time_seconds) = (mode, 0.1);
        for (field, seconds) in times {
            pod.timing.put(field, *seconds);
        }
        pod
    }

    /// Tells if two sample counts are the same but for the rounding of one step.
    fn near(found: usize, wanted: usize) -> bool {
        found.abs_diff(wanted) <= 1
    }

    #[test]
    fn times_of_zero_give_the_fade_of_before() {
        for mode in [Mode::Log, Mode::Cross, Mode::V] {
            let mut pod = pod_with(mode, &[]);
            let mut before = pod.faders;
            pod.press_input(2);
            for _sample in 0..150 {
                pod.move_faders(RATE);
                advance(mode, &mut before, targets(2, false), 1.0 / (0.1 * RATE));
                assert_eq!(pod.faders, before, "{mode:?}");
            }
            assert_eq!((pod.faders, pod.take), (targets(2, false), None));
        }
    }

    #[test]
    fn the_time_out_alone() {
        let mut pod = pod_with(Mode::Log, &[("time_out_s", 0.4)]);
        pod.press_input(2);
        let [falling, rising] = run(&mut pod, 600);
        assert!(falling.0 == 1 && near(falling.1, 400) && rising.0 == 1 && near(rising.1, 100), "fall {falling:?}, rise {rising:?}");
        // V: half of the time OUT, then half of the time IN.
        let mut pod = pod_with(Mode::V, &[("time_out_s", 0.4)]);
        pod.press_input(2);
        let [falling, rising] = run(&mut pod, 600);
        assert!(near(falling.1, 200) && near(rising.0, 201) && near(rising.1, 250), "V: fall {falling:?}, rise {rising:?}");
    }

    #[test]
    fn the_delay_in_alone() {
        let mut pod = pod_with(Mode::Cross, &[("delay_in_s", 0.25)]);
        pod.press_input(2);
        let [falling, rising] = run(&mut pod, 600);
        assert!(falling.0 == 1 && near(falling.1, 100) && rising.0 == 251 && near(rising.1, 350), "fall {falling:?}, rise {rising:?}");
    }

    #[test]
    fn the_delay_out_alone() {
        let mut pod = pod_with(Mode::Cross, &[("delay_out_s", 0.25)]);
        pod.press_input(2);
        let [falling, rising] = run(&mut pod, 600);
        assert!(falling.0 == 251 && near(falling.1, 350) && rising.0 == 1 && near(rising.1, 100), "fall {falling:?}, rise {rising:?}");
        // V: the rise waits until the other is down, so the delay of the fall holds it too.
        let mut pod = pod_with(Mode::V, &[("delay_out_s", 0.25)]);
        pod.press_input(2);
        let [falling, rising] = run(&mut pod, 600);
        assert!(falling.0 == 251 && near(falling.1, 300) && near(rising.0, 301) && near(rising.1, 350), "V: fall {falling:?}, rise {rising:?}");
    }

    #[test]
    fn a_key_during_a_delay() {
        let mut pod = pod_with(Mode::Cross, &[("delay_in_s", 0.25), ("delay_out_s", 0.05)]);
        pod.press_input(2);
        run(&mut pod, 100);
        let held = pod.faders;
        assert!(held[0] < 1.0 && held[1] == 0.0, "the fall runs, the rise waits: {held:?}");
        // The same key again changes nothing: the rise starts 250 samples after the first press.
        pod.press_input(2);
        let [_, rising] = run(&mut pod, 400);
        assert_eq!(rising.0, 151);
        // The other key starts a new take from where the faders are, with its own delays.
        let mut pod = pod_with(Mode::Cross, &[("delay_in_s", 0.25), ("delay_out_s", 0.05)]);
        pod.press_input(2);
        run(&mut pod, 100);
        let from = pod.faders;
        pod.press_input(1);
        let [rising, _] = run(&mut pod, 400);
        assert!(from[0] < 1.0 && rising.0 == 251 && pod.faders == targets(1, false), "from {from:?}, rise {rising:?}");
    }

    #[test]
    fn duck_and_a_hand_have_no_delay() {
        let mut pod = pod_with(Mode::Cross, &[("delay_in_s", 0.25), ("delay_out_s", 0.25)]);
        pod.press_input(2);
        run(&mut pod, 10);
        assert_eq!(pod.faders, targets(1, false), "the delays run");
        (pod.duck, pod.take) = (true, None); // DUCK ends the take (api.rs)
        let [first, second] = run(&mut pod, 10);
        assert_eq!((first.0, second.0), (0, 1), "INPUT 1 stays up, and INPUT 2 comes half way up at once");
        let mut pod = pod_with(Mode::Cross, &[("delay_in_s", 0.25), ("delay_out_s", 0.25)]);
        pod.press_input(2);
        pod.end_take();
        pod.hands = Some([0.5, 0.5]);
        let [first, second] = run(&mut pod, 10);
        assert!(first.0 == 1 && second.0 == 1 && near(first.1, 5) && near(second.1, 5), "a hand has the faders at once: {first:?}, {second:?}");
    }

    #[test]
    fn the_times_stay_in_their_ranges() {
        let mut timing = Timing::default();
        let request = |text: &str| serde_json::from_str::<Map<String, Value>>(text).unwrap();
        timing.read(&request(r#"{"time_out_s": 99, "delay_in_s": -1, "delay_out_s": 99}"#)).unwrap();
        assert_eq!(timing, Timing { time_out_seconds: LONGEST_TIME, delay_in_seconds: 0.0, delay_out_seconds: LONGEST_DELAY });
        timing.read(&request(r#"{"time_out_s": 0.001}"#)).unwrap();
        assert_eq!(timing.time_out_seconds, 0.0, "below the shortest fade: the same as the time IN");
        assert!(timing.read(&request(r#"{"delay_in_s": "soon"}"#)).is_err());
        assert_eq!(timing.falling_seconds(0.3), 0.3);
    }
}

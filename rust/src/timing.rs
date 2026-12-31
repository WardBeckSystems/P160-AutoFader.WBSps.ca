// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The times of a POD16 beside its FADE TIME: a time of its own for the input that falls, a delay before each
//! direction of a take, the forced release that goes back to the other input, and REHEARSE, which tries the fade to the
//! other input while its key is held (XTM (Ward-Beck XTM console) #446).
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

/// The longest forced release, seconds (one hour).
pub const LONGEST_RELEASE: f64 = 3600.0;

/// The longest way back after REHEARSE is let go, seconds. Why: the output must be right again at once.
pub const REHEARSAL_RETURN_SECONDS: f64 = 0.5;
/// REHEARSE lets go by itself this long after its fade came to the other input, seconds. Why: a page that is lost
/// while the key is held never says that it was let go.
pub const REHEARSAL_LIMIT_SECONDS: f64 = 5.0;

/// The names of the times on the wire and in pods.json, each in seconds.
pub(crate) const FIELDS: [&str; 4] = ["time_out_s", "delay_in_s", "delay_out_s", "release_s"];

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
    /// The forced release: a take goes back to the other input this long after the new input is fully up. 0: never.
    pub(crate) release_seconds: f64,
}

impl Timing {
    /// Sets the time with the wire name `field`, inside its range. A time OUT below the shortest fade is 0: the same as
    /// the time IN. Why: the API (Application Programming Interface) and pods.json give the times by these names.
    pub(crate) fn put(&mut self, field: &str, seconds: f64) {
        match field {
            "time_out_s" => self.time_out_seconds = if seconds < SHORTEST_TIME { 0.0 } else { seconds.min(LONGEST_TIME) },
            "delay_in_s" => self.delay_in_seconds = seconds.clamp(0.0, LONGEST_DELAY),
            "delay_out_s" => self.delay_out_seconds = seconds.clamp(0.0, LONGEST_DELAY),
            "release_s" => self.release_seconds = seconds.clamp(0.0, LONGEST_RELEASE),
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

/// One take: what an INPUT key started. The delays count from its press, and the forced release from the sample at
/// which the faders came to their targets.
///
/// Why: DUCK and a hand have no delay and no release, so only a take keeps the counts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Take {
    /// The samples since the press.
    frames: f64,
    /// The samples that the new input was fully up, while a forced release waits. None: this take does not go back.
    stayed: Option<f64>,
}

/// One REHEARSE: the output fades to the other input while the key is held, then goes back. The INPUT key that is on,
/// DUCK and the values of a hand stay as they are, and nothing of it is saved.
///
/// Why: a fade can be tried with its delays and its times, without a take.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Rehearsal {
    /// The key is held. False: it was let go, and the faders go back.
    held: bool,
    /// The samples since the press: the delays count from it.
    frames: f64,
    /// The samples that the faders were at the other input.
    arrived: f64,
}

impl Pod {
    /// Tells if REHEARSE is held: the faders go to the other input, or are there.
    pub(crate) fn rehearses(&self) -> bool {
        self.rehearsal.is_some_and(|rehearsal| rehearsal.held)
    }

    /// Holds REHEARSE or lets it go. With MANUAL off, a press is refused, as the INPUT keys are. A press while it is
    /// held changes nothing. Why: the key of the face and the parameter `rehearse` come here.
    pub(crate) fn rehearse(&mut self, id: &str, held: bool) -> Result<(), String> {
        if !held {
            if let Some(rehearsal) = &mut self.rehearsal {
                rehearsal.held = false;
            }
            return Ok(());
        }
        if !self.manual {
            return Err(format!("{id}: MANUAL is off, REHEARSE is locked out"));
        }
        if !self.rehearses() {
            self.rehearsal = Some(Rehearsal { held: true, frames: 0.0, arrived: 0.0 });
        }
        Ok(())
    }

    /// Takes an INPUT key: fades to input `select` (1 or 2) and takes the faders back from DUCK and from a hand. The
    /// other key starts a new take from where the faders are. The same key again leaves the delays and the fade of a
    /// running take as they are.
    ///
    /// The forced release: a take goes back when the release time is set at the press. A key while a release waits
    /// ends the wait: the same key stays on its input, the other key goes back by hand, and neither starts a new release.
    ///
    /// Why: the delays count from the press that changed the input, and a second push must not start them again.
    pub(crate) fn press_input(&mut self, select: u8) {
        let waited = self.release_waits();
        if select != self.select {
            self.take = Some(Take { frames: 0.0, stayed: (self.timing.release_seconds > 0.0 && !waited).then_some(0.0) });
        } else if let Some(take) = &mut self.take {
            take.stayed = None;
        }
        self.rehearsal = None;
        self.select = select;
        self.duck = false;
        self.fader = None;
        self.hands = None;
    }

    /// Ends the take and the rehearsal: the delays and the forced release are over, and the faders go from where they
    /// are. Why: DUCK and a hand win at any moment, with no delay.
    pub(crate) fn end_take(&mut self) {
        self.take = None;
        self.rehearsal = None;
    }

    /// Tells if a forced release waits: the take goes back to the other input when its time is over.
    pub(crate) fn release_waits(&self) -> bool {
        self.timing.release_seconds > 0.0 && self.take.is_some_and(|take| take.stayed.is_some())
    }

    /// Gives the seconds until the forced release goes back (to a tenth), or None when none waits. The count starts
    /// when the new input is fully up. Why: the answer of the API says it, and the face shows it.
    pub(crate) fn release_left_seconds(&self) -> Option<f64> {
        let stayed = self.take.and_then(|take| take.stayed).filter(|_| self.timing.release_seconds > 0.0)?;
        Some(((self.timing.release_seconds - stayed / f64::from(self.rate.max(1))).max(0.0) * 10.0).round() / 10.0)
    }

    /// Gives the input for pods.json: the selected one, or the input that a waiting release goes back to. Why: a restart
    /// of the Tap then ends the stay.
    pub(crate) fn saved_select(&self) -> u8 {
        if self.release_waits() { 3 - self.select } else { self.select }
    }

    /// Gives the step of one sample for the fader that rises and for the one that falls, at `rate` samples a second. A
    /// hand has both at once. A direction whose delay still runs has a step of 0. REHEARSE has the times and the delays
    /// of a take while it is held, and goes back in the same times, at most `REHEARSAL_RETURN_SECONDS`.
    fn steps(&self, rate: f64) -> (f64, f64) {
        let (waited, longest_seconds) = match self.rehearsal {
            Some(rehearsal) if rehearsal.held => (Some(rehearsal.frames), f64::INFINITY),
            Some(_) => (None, REHEARSAL_RETURN_SECONDS),
            None if self.fader.is_some() || self.hands.is_some() => {
                let step = 1.0 / (FADER_SECONDS * rate);
                return (step, step);
            }
            None => (self.take.map(|take| take.frames), f64::INFINITY),
        };
        let time_in_seconds = self.time_seconds.max(SHORTEST_TIME);
        let step = |seconds: f64, delay_seconds: f64| if waited.is_some_and(|frames| frames < delay_seconds * rate) { 0.0 } else { 1.0 / (seconds.min(longest_seconds) * rate) };
        (step(time_in_seconds, self.timing.delay_in_seconds), step(self.timing.falling_seconds(time_in_seconds), self.timing.delay_out_seconds))
    }

    /// Moves the two faders one sample towards their targets, each direction in its own time and after its own delay,
    /// and counts the sample of the rehearsal, or else of the take: the counts of a take stand still while REHEARSE runs.
    ///
    /// Why: the worker calls it once for each sample.
    pub(crate) fn move_faders(&mut self, rate: f64) {
        let target = self.target();
        let (rising_step, falling_step) = self.steps(rate);
        advance_apart(self.mode, &mut self.faders, target, rising_step, falling_step);
        let arrived = self.faders == target;
        if self.rehearsal.is_some() { self.count_rehearsal(arrived, rate) } else { self.count_take(arrived, rate) }
    }

    /// Counts one sample of the rehearsal. Held: it lets go by itself `REHEARSAL_LIMIT_SECONDS` after the faders came to
    /// the other input. Let go: it is over when the faders are back.
    fn count_rehearsal(&mut self, arrived: bool, rate: f64) {
        let Some(rehearsal) = &mut self.rehearsal else { return };
        if !rehearsal.held {
            if arrived {
                self.rehearsal = None;
            }
            return;
        }
        rehearsal.frames += 1.0;
        if arrived {
            rehearsal.arrived += 1.0;
            rehearsal.held = rehearsal.arrived < REHEARSAL_LIMIT_SECONDS * rate;
        }
    }

    /// Counts one sample of the take. At its targets, a take with no release is over; one with a release counts its
    /// stay, and goes back to the other input when the release time is over: once, with the delays and the times of
    /// a take, and with no release of its own.
    fn count_take(&mut self, arrived: bool, rate: f64) {
        let release_frames = self.timing.release_seconds * rate;
        let Some(take) = &mut self.take else { return };
        take.frames += 1.0;
        if !arrived {
            return;
        }
        match take.stayed.filter(|_| release_frames > 0.0) {
            None => self.take = None,
            Some(stayed) if stayed + 1.0 >= release_frames => {
                self.select = 3 - self.select;
                self.take = Some(Take { frames: 0.0, stayed: None });
            }
            Some(stayed) => take.stayed = Some(stayed + 1.0),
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
        assert_eq!(timing, Timing { time_out_seconds: LONGEST_TIME, delay_in_seconds: 0.0, delay_out_seconds: LONGEST_DELAY, release_seconds: 0.0 });
        timing.read(&request(r#"{"release_s": 99999}"#)).unwrap();
        assert_eq!(timing.release_seconds, LONGEST_RELEASE);
        timing.read(&request(r#"{"time_out_s": 0.001}"#)).unwrap();
        assert_eq!(timing.time_out_seconds, 0.0, "below the shortest fade: the same as the time IN");
        assert!(timing.read(&request(r#"{"delay_in_s": "soon"}"#)).is_err());
        assert_eq!(timing.falling_seconds(0.3), 0.3);
    }

    #[test]
    fn the_release_goes_back_once() {
        let mut pod = pod_with(Mode::Cross, &[("release_s", 0.5), ("delay_in_s", 0.05), ("time_out_s", 0.2)]);
        pod.rate = RATE as u32;
        assert_eq!(pod.release_left_seconds(), None);
        pod.press_input(2);
        assert_eq!((pod.release_left_seconds(), pod.saved_select()), (Some(0.5), 1), "the count waits for the fade; pods.json has the way back");
        // The fall takes 200 samples; the rise waits 50 and takes 100. The stay counts from sample 200.
        run(&mut pod, 450);
        assert_eq!((pod.select, pod.faders, pod.release_left_seconds()), (2, targets(2, false), Some(0.2)));
        let [rising, falling] = run(&mut pod, 600);
        // Back at sample 700 of the take (250 of this run), with the delay and the times of a take.
        assert!(near(falling.0, 251) && near(falling.1, 450) && near(rising.0, 301) && near(rising.1, 400), "back: fall {falling:?}, rise {rising:?}");
        assert_eq!((pod.select, pod.faders, pod.take, pod.release_left_seconds(), pod.saved_select()), (1, targets(1, false), None, None, 1));
        run(&mut pod, 2000);
        assert_eq!((pod.select, pod.faders), (1, targets(1, false)), "no second release");
    }

    #[test]
    fn a_key_duck_and_a_hand_end_the_release() {
        let waiting = || {
            let mut pod = pod_with(Mode::Cross, &[("release_s", 0.5)]);
            pod.press_input(2);
            run(&mut pod, 300);
            assert!(pod.release_waits());
            pod
        };
        // The same key: it stays on INPUT 2.
        let mut pod = waiting();
        pod.press_input(2);
        run(&mut pod, 2000);
        assert_eq!((pod.select, pod.faders, pod.take), (2, targets(2, false), None));
        // The other key: back by hand, and no release from INPUT 1.
        let mut pod = waiting();
        pod.press_input(1);
        assert!(!pod.release_waits());
        run(&mut pod, 2000);
        assert_eq!((pod.select, pod.faders), (1, targets(1, false)));
        // DUCK and a hand end the take (api.rs).
        let mut pod = waiting();
        pod.end_take();
        pod.duck = true;
        run(&mut pod, 2000);
        assert_eq!((pod.select, pod.faders), (2, targets(2, true)));
        // MANUAL off does not end it.
        let mut pod = waiting();
        pod.manual = false;
        run(&mut pod, 2000);
        assert_eq!((pod.select, pod.faders), (1, targets(1, false)));
        // A release time of 0, set while it waits: never.
        let mut pod = waiting();
        pod.timing.put("release_s", 0.0);
        run(&mut pod, 2000);
        assert_eq!((pod.select, pod.take), (2, None));
    }

    #[test]
    fn a_take_with_no_release_time_does_not_go_back() {
        let mut pod = pod_with(Mode::Log, &[]);
        pod.press_input(2);
        pod.timing.put("release_s", 0.2); // set after the press: the next take has it
        run(&mut pod, 2000);
        assert_eq!((pod.select, pod.take), (2, None));
        pod.press_input(1);
        run(&mut pod, 2000);
        assert_eq!(pod.select, 2, "the take to INPUT 1 went back");
    }

    #[test]
    fn rehearse_goes_to_the_other_input_and_back() {
        let mut pod = pod_with(Mode::Cross, &[("time_out_s", 0.2), ("delay_in_s", 0.05)]);
        pod.time_seconds = 0.8;
        pod.rehearse("POD16", true).unwrap();
        assert!(pod.rehearses());
        // With the delays and the times of a take: the fall takes 200 samples, the rise waits 50 and takes 800.
        let [falling, rising] = run(&mut pod, 1000);
        assert!(falling.0 == 1 && near(falling.1, 200) && rising.0 == 51 && near(rising.1, 850), "fall {falling:?}, rise {rising:?}");
        assert_eq!((pod.faders, pod.select, pod.duck, pod.hands, pod.take), (targets(2, false), 1, false, None, None), "the output is on INPUT 2; the keys are as before");
        // Let go: back with no delay, the fall in its 200 samples, the rise in 500 (not its 800).
        pod.rehearse("POD16", false).unwrap();
        assert!(!pod.rehearses());
        let [rising, falling] = run(&mut pod, 1000);
        assert!(rising.0 == 1 && near(rising.1, 500) && falling.0 == 1 && near(falling.1, 200), "back: rise {rising:?}, fall {falling:?}");
        assert_eq!((pod.faders, pod.select, pod.rehearsal), (targets(1, false), 1, None));
    }

    #[test]
    fn rehearse_leaves_duck_and_a_hand_as_they_were() {
        let mut pod = pod_with(Mode::Log, &[]);
        pod.duck = true;
        run(&mut pod, 200);
        assert_eq!(pod.faders, targets(1, true));
        pod.rehearse("POD16", true).unwrap();
        run(&mut pod, 200);
        assert_eq!((pod.faders, pod.duck), (targets(2, false), true));
        pod.rehearse("POD16", false).unwrap();
        run(&mut pod, 200);
        assert_eq!((pod.faders, pod.duck, pod.select, pod.rehearsal), (targets(1, true), true, 1, None));
        // A hand: the faders come back to where the hand has them.
        let mut pod = pod_with(Mode::Log, &[]);
        pod.hands = Some([0.7, 0.2]);
        run(&mut pod, 200);
        pod.rehearse("POD16", true).unwrap();
        run(&mut pod, 200);
        assert_eq!(pod.faders, targets(2, false));
        pod.rehearse("POD16", false).unwrap();
        run(&mut pod, 200);
        assert_eq!((pod.faders, pod.hands, pod.select), ([0.7, 0.2], Some([0.7, 0.2]), 1));
    }

    #[test]
    fn rehearse_lets_go_by_itself_after_five_seconds() {
        let mut pod = pod_with(Mode::Cross, &[]);
        pod.rehearse("POD16", true).unwrap();
        run(&mut pod, 100 + 4990);
        assert!(pod.rehearses() && pod.faders == targets(2, false), "held for 5 seconds after the fade came there");
        run(&mut pod, 20);
        assert!(!pod.rehearses(), "let go by the Tap");
        run(&mut pod, 200);
        assert_eq!((pod.faders, pod.rehearsal), (targets(1, false), None));
        pod.rehearse("POD16", false).unwrap(); // the page lets go late: nothing
        assert_eq!(pod.rehearsal, None);
    }

    #[test]
    fn rehearse_is_refused_with_manual_off_and_ends_with_a_key_or_a_hand() {
        let mut pod = pod_with(Mode::Cross, &[]);
        pod.manual = false;
        assert!(pod.rehearse("POD16", true).is_err() && pod.rehearsal.is_none());
        pod.manual = true;
        pod.rehearse("POD16", true).unwrap();
        run(&mut pod, 30);
        pod.manual = false;
        pod.rehearse("POD16", false).unwrap(); // letting go is never refused
        assert!(!pod.rehearses());
        pod.manual = true;
        pod.rehearse("POD16", true).unwrap();
        run(&mut pod, 30);
        pod.press_input(2); // a key: a take from where the faders are
        assert!(pod.rehearsal.is_none() && pod.take.is_some());
        pod.rehearse("POD16", true).unwrap();
        pod.end_take(); // DUCK or a hand (api.rs)
        assert!(pod.rehearsal.is_none());
    }

    #[test]
    fn rehearse_starts_no_release_and_a_waiting_one_stands_still() {
        let mut pod = pod_with(Mode::Cross, &[("release_s", 0.5)]);
        pod.rate = RATE as u32;
        pod.rehearse("POD16", true).unwrap();
        run(&mut pod, 3000);
        pod.rehearse("POD16", false).unwrap();
        run(&mut pod, 3000);
        assert_eq!((pod.select, pod.faders, pod.take), (1, targets(1, false), None), "no release from a rehearsal");
        pod.press_input(2);
        run(&mut pod, 300);
        assert_eq!(pod.release_left_seconds(), Some(0.3));
        pod.rehearse("POD16", true).unwrap();
        run(&mut pod, 1000);
        assert_eq!((pod.release_left_seconds(), pod.faders), (Some(0.3), targets(1, false)), "the count stands still");
        pod.rehearse("POD16", false).unwrap();
        run(&mut pod, 100);
        assert_eq!((pod.faders, pod.select, pod.rehearsal), (targets(2, false), 2, None));
        run(&mut pod, 400);
        assert_eq!(pod.select, 1, "then the release goes back");
    }
}

// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The fade laws of the POD16: the three modes, the gain of a fader position, the targets of the INPUT keys, DUCK and
//! the side fader, and the step of a fade.
//!
//! Why a separate file: the laws are pure math with no audio or state. The tests check them alone. Used by: lib.rs,
//! worker.rs, api.rs, store.rs.

/// The shortest fade time (CUT, 10 milliseconds), seconds. Why: the manual says "variable from 10 mS - 2 seconds".
pub const SHORTEST_TIME: f64 = 0.01;
/// The longest fade time, seconds. Why: the manual stops at 2 seconds; the user wants 10 (2026-12-13: "should go all
/// the way to 10 seconds").
pub const LONGEST_TIME: f64 = 10.0;
/// The range of the decibel tables: 255 counts of 0.1875 decibels (DBK in the simulator) = 48.1 decibels, then off.
/// Why: LOG and V copy the firmware tables.
pub(crate) const DECIBEL_RANGE: f64 = 48.1;

/// The fade mode of a POD16, as its front panel keys set it.
///
/// Why: the firmware has three tables. Each gives a different sound in the middle of a fade.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    /// LOG FADE: a linear decibel cross fade (the firmware's db_table).
    Log,
    /// CROSS FADE: a linear voltage cross fade (linear_table).
    Cross,
    /// V-FADE: a linear decibel V-fade. The outgoing input fades out, then the incoming fades in (the firmware's
    /// xdb_table).
    V,
}

impl Mode {
    /// Reads a mode name ("log", "cross", "v"; case ignored). Why: the API (Application Programming Interface) and
    /// pods.json give the mode as text.
    pub(crate) fn parse(name: &str) -> Option<Mode> {
        match name.to_ascii_lowercase().as_str() {
            "log" => Some(Mode::Log),
            "cross" => Some(Mode::Cross),
            "v" => Some(Mode::V),
            _ => None,
        }
    }
    /// Gives the mode name for the API and pods.json. Why: the reverse of `parse`.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Mode::Log => "log",
            Mode::Cross => "cross",
            Mode::V => "v",
        }
    }
}

/// The gain at the top of a side fader, decibels: the −15 mark of its scale is unity (user, 2026-12-16: "across all
/// things 0 is the top and -15 is unity and the starting point").
pub const HEADROOM_DECIBELS: f64 = 15.0;
/// The top of the travel of a side fader: 1 is unity, and past it the decibel law goes on up to `HEADROOM_DECIBELS`.
/// Why: only a hand on a fader goes past unity; the INPUT keys, DUCK and the fades stay at or below 1.
pub const FADER_TOP: f64 = 1.0 + HEADROOM_DECIBELS / DECIBEL_RANGE;

/// Gives the gain of a fader position (0 … `FADER_TOP`) on a decibel law: 0 is off, 1 is unity, linear in decibels
/// over DECIBEL_RANGE below it and with the same slope above it.
///
/// Why: LOG and V use this law, and each mode uses it above unity.
fn decibel_law(position: f64) -> f64 {
    if position <= 0.0 { 0.0 } else { 10f64.powf(-DECIBEL_RANGE * (1.0 - position.min(FADER_TOP)) / 20.0) }
}

/// Gives the gain of a fader position on the law of the mode (CROSS: linear voltage; LOG and V: linear decibels).
///
/// Why: the worker changes each fader position into a gain with it.
pub fn gain(mode: Mode, position: f64) -> f64 {
    let position = position.clamp(0.0, FADER_TOP);
    if mode == Mode::Cross && position <= 1.0 { position } else { decibel_law(position) }
}

/// Gives the target of each input fader: the selected input up, the other off. With DUCK: the other up and the
/// selected half way.
///
/// Why: the INPUT keys and DUCK set the fade with it (user, 2026-12-04: "a Duck like a half way fade").
pub fn targets(select: u8, duck: bool) -> [f64; 2] {
    let (on, other) = if duck { (0.5, 1.0) } else { (1.0, 0.0) };
    if select == 2 { [other, on] } else { [on, other] }
}

/// Gives the targets of the two faders for the side fader at `side`. In V, the outgoing goes fully down before the
/// incoming starts.
///
/// Why: the FADER side module takes the fade by hand (user, 2026-12-04: "a side module that is just a fader").
pub fn fader_targets(mode: Mode, side: f64) -> [f64; 2] {
    let side = side.clamp(0.0, 1.0);
    match mode {
        Mode::V => [(1.0 - 2.0 * side).max(0.0), (2.0 * side - 1.0).max(0.0)],
        _ => [1.0 - side, side],
    }
}

/// The level of the DUCKER input that counts as signal: a peak over KEY_DECIBELS on one of its channels, decibels full
/// scale. Why: the interrupt lowers the program only while it has signal.
pub const KEY_DECIBELS: f32 = -40.0;
/// The time that the program stays down after the last peak of the interrupt, seconds. Why: short gaps between words
/// must not bring the program back up.
pub const KEY_HOLD_SECONDS: f64 = 0.5;

/// The time of a full throw while a hand is on the side fader, seconds (at most 10 milliseconds). Why: the sound
/// follows the hand, not the fade time.
pub(crate) const FADER_SECONDS: f64 = 0.01;

/// Moves the two faders one sample towards their targets. A fade takes the time of `step`. A V-fade takes the same
/// time in two halves: the faders that go down move first (at two times the rate), and the faders that go up wait.
///
/// Why: the worker calls it once for each sample, so that the fade is smooth at each rate.
pub fn advance(mode: Mode, faders: &mut [f64; 2], target: [f64; 2], step: f64) {
    advance_apart(mode, faders, target, step, step);
}

/// Moves the two faders one sample towards their targets, with a step of its own for each direction: a fader that goes
/// up moves by `rising_step` (the time IN), one that goes down by `falling_step` (the time OUT). A step of 0 holds that
/// direction (a delay). In V, each half runs at two times its step, and the faders that go up wait until none goes
/// down: so a held fall holds the rise too.
///
/// Why: the input that rises and the input that falls can each have a time of their own (XTM (Ward-Beck XTM console)
/// #446). Equal steps give the fade of `advance`.
pub fn advance_apart(mode: Mode, faders: &mut [f64; 2], target: [f64; 2], rising_step: f64, falling_step: f64) {
    let two_halves = mode == Mode::V;
    let falling = (0..2).any(|fader| faders[fader] > target[fader] + 1e-12);
    for fader in 0..2 {
        if faders[fader] > target[fader] {
            let fader_step = if two_halves { 2.0 * falling_step } else { falling_step };
            faders[fader] = (faders[fader] - fader_step).max(target[fader]);
        } else if faders[fader] < target[fader] && !(two_halves && falling) {
            let fader_step = if two_halves { 2.0 * rising_step } else { rising_step };
            faders[fader] = (faders[fader] + fader_step).min(target[fader]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs a fade to its end, and gives the gains on the way (at each 1 % of the time).
    fn fade(mode: Mode, from: [f64; 2], to: [f64; 2]) -> Vec<(f64, f64)> {
        let mut faders = from;
        (0..=100).map(|_| { let gains = (gain(mode, faders[0]), gain(mode, faders[1])); advance(mode, &mut faders, to, 0.01); gains }).collect()
    }

    #[test]
    fn the_three_laws() {
        let (one, two) = (targets(1, false), targets(2, false));
        assert_eq!((one, two), ([1.0, 0.0], [0.0, 1.0]));
        for mode in [Mode::Log, Mode::Cross, Mode::V] {
            let gains = fade(mode, one, two);
            assert_eq!(gains[0], (1.0, 0.0), "{mode:?} starts on INPUT 1");
            assert_eq!(*gains.last().unwrap(), (0.0, 1.0), "{mode:?} ends on INPUT 2, in the fade time");
        }
        // Linear voltage: half and half at the middle. Linear decibels: each 24 decibels down.
        let (first, second) = fade(Mode::Cross, one, two)[50];
        assert!((first - 0.5).abs() < 1e-9 && (second - 0.5).abs() < 1e-9);
        let (first, second) = fade(Mode::Log, one, two)[50];
        assert!((20.0 * first.log10() + DECIBEL_RANGE / 2.0).abs() < 1e-6 && (first - second).abs() < 1e-9);
        // V: the outgoing is off at the middle, before the incoming starts.
        let halves = fade(Mode::V, one, two);
        assert!(halves[50].0 < 1e-9 && halves[50].1 == 0.0);
        assert!(halves[25].1 == 0.0 && halves[75].0 == 0.0 && halves[75].1 > 0.0);
    }

    #[test]
    fn unity_has_15_decibels_in_hand() {
        for mode in [Mode::Log, Mode::Cross, Mode::V] {
            assert_eq!(gain(mode, 1.0), 1.0, "{mode:?}: 1 is unity");
            assert!((20.0 * gain(mode, FADER_TOP).log10() - 15.0).abs() < 1e-9, "{mode:?}: the top is +15 dB");
            assert_eq!(gain(mode, 9.0), gain(mode, FADER_TOP), "{mode:?}: never more than the top");
        }
    }

    #[test]
    fn the_side_fader() {
        assert_eq!(fader_targets(Mode::Cross, 0.25), [0.75, 0.25]);
        assert_eq!(fader_targets(Mode::V, 0.25), [0.5, 0.0]);
        assert_eq!(fader_targets(Mode::V, 0.5), [0.0, 0.0]);
        assert_eq!(fader_targets(Mode::Log, 1.0), targets(2, false));
    }

    #[test]
    fn duck_is_a_half_way_fade() {
        // On INPUT 1, DUCK: INPUT 2 comes fully up, INPUT 1 goes half way down its law.
        assert_eq!(targets(1, true), [0.5, 1.0]);
        let end = *fade(Mode::Log, targets(1, false), targets(1, true)).last().unwrap();
        assert!((20.0 * end.0.log10() + DECIBEL_RANGE / 2.0).abs() < 1e-6 && end.1 == 1.0, "LOG: -24 dB under");
        let end = *fade(Mode::Cross, targets(1, false), targets(1, true)).last().unwrap();
        assert!((end.0 - 0.5).abs() < 1e-9 && end.1 == 1.0, "CROSS: -6 dB under");
        assert_eq!(*fade(Mode::Log, targets(1, true), targets(1, false)).last().unwrap(), (1.0, 0.0), "again: back");
    }

    /// The step that `advance` had before it called `advance_apart` (XTM #446), kept here as the reference.
    fn advance_as_before(mode: Mode, faders: &mut [f64; 2], target: [f64; 2], step: f64) {
        let two_halves = mode == Mode::V;
        let falling = (0..2).any(|fader| faders[fader] > target[fader] + 1e-12);
        for fader in 0..2 {
            let fader_step = if two_halves { 2.0 * step } else { step };
            if faders[fader] > target[fader] {
                faders[fader] = (faders[fader] - fader_step).max(target[fader]);
            } else if faders[fader] < target[fader] && !(two_halves && falling) {
                faders[fader] = (faders[fader] + fader_step).min(target[fader]);
            }
        }
    }

    #[test]
    fn equal_steps_give_the_values_of_before() {
        for mode in [Mode::Log, Mode::Cross, Mode::V] {
            for (from, to) in [(targets(1, false), targets(2, false)), (targets(2, false), targets(1, true)), ([0.3, 1.2], [1.0, 0.0])] {
                let (mut before, mut apart) = (from, from);
                for _sample in 0..500 {
                    advance_as_before(mode, &mut before, to, 0.003);
                    advance_apart(mode, &mut apart, to, 0.003, 0.003);
                    assert_eq!(before, apart, "{mode:?} from {from:?} to {to:?}");
                }
                assert_eq!(apart, to);
            }
        }
    }

    /// Counts the samples until each fader is at its target: (INPUT 1, INPUT 2).
    fn samples_to_arrive(mode: Mode, rising_step: f64, falling_step: f64) -> (usize, usize) {
        let (mut faders, to) = (targets(1, false), targets(2, false));
        let mut arrived = (0, 0);
        for sample in 1..=10_000 {
            advance_apart(mode, &mut faders, to, rising_step, falling_step);
            if arrived.0 == 0 && faders[0] == to[0] { arrived.0 = sample; }
            if arrived.1 == 0 && faders[1] == to[1] { arrived.1 = sample; }
        }
        arrived
    }

    #[test]
    fn unequal_steps_give_each_direction_its_time() {
        // The fall takes 400 samples, the rise 100: side by side in LOG and CROSS.
        for mode in [Mode::Log, Mode::Cross] {
            let (fall, rise) = samples_to_arrive(mode, 1.0 / 100.0, 1.0 / 400.0);
            assert!(fall.abs_diff(400) <= 1 && rise.abs_diff(100) <= 1, "{mode:?}: fall {fall}, rise {rise}");
        }
        // V: half of the time OUT, then half of the time IN.
        let (fall, rise) = samples_to_arrive(Mode::V, 1.0 / 100.0, 1.0 / 400.0);
        assert!(fall.abs_diff(200) <= 1 && rise.abs_diff(250) <= 1, "V: fall {fall}, rise {rise}");
    }

    #[test]
    fn a_step_of_zero_holds_its_direction() {
        let to = targets(2, false);
        for mode in [Mode::Log, Mode::Cross, Mode::V] {
            // The fall is held: in V the rise waits too, in the other modes it runs.
            let mut faders = targets(1, false);
            for _sample in 0..50 { advance_apart(mode, &mut faders, to, 0.01, 0.0); }
            assert_eq!(faders[0], 1.0, "{mode:?}: the fall is held");
            assert_eq!(faders[1] > 0.0, mode != Mode::V, "{mode:?}");
            // The rise is held: the fall runs.
            let mut faders = targets(1, false);
            for _sample in 0..50 { advance_apart(mode, &mut faders, to, 0.0, 0.01); }
            assert!(faders[0] < 1.0 && faders[1] == 0.0, "{mode:?}: the rise is held");
        }
    }
}

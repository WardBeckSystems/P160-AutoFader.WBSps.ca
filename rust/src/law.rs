// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The fade laws of the POD16: the three modes, the gain of a fader position, the targets of the INPUT keys, DUCK and
//! the side fader, and the step of a fade.
//!
//! Why a separate file: the laws are pure math with no audio or state. The tests check them alone. Used by: lib.rs,
//! worker.rs, api.rs, store.rs.

/// The shortest fade time (CUT, 10 ms), s. Why: the manual says "variable from 10 mS - 2 seconds".
pub const TIME_MIN: f64 = 0.01;
/// The longest fade time, s. Why: the manual stops at 2 s; the user wants 10 (2026-12-13: "should go all the way to 10 seconds").
pub const TIME_MAX: f64 = 10.0;
/// The range of the dB tables: 255 counts of 0.1875 dB (DBK in the simulator) = 48.1 dB, then off.
/// Why: LOG and V copy the firmware tables.
pub(crate) const DB_RANGE: f64 = 48.1;

/// The fade mode of a POD16, as its front panel keys set it.
///
/// Why: the firmware has three tables. Each gives a different sound in the middle of a fade.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    /// LOG FADE: a linear dB cross fade (db_table).
    Log,
    /// CROSS FADE: a linear voltage cross fade (linear_table).
    Cross,
    /// V-FADE: a linear dB V-fade. The outgoing input fades out, then the incoming fades in (xdb_table).
    V,
}

impl Mode {
    /// Reads a mode name ("log", "cross", "v"; case ignored). Why: the API and pods.json give the mode as text.
    pub(crate) fn parse(s: &str) -> Option<Mode> {
        match s.to_ascii_lowercase().as_str() {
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

/// The gain at the top of a side fader, dB: the −15 mark of its scale is unity (user, 2026-12-16: "across all things 0 is the top
/// and -15 is unity and the starting point").
pub const HEADROOM_DB: f64 = 15.0;
/// The top of the travel of a side fader: 1 is unity, and past it the dB law goes on up to `HEADROOM_DB`.
/// Why: only a hand on a fader goes past unity; the INPUT keys, DUCK and the fades stay at or below 1.
pub const FADER_TOP: f64 = 1.0 + HEADROOM_DB / DB_RANGE;

/// Gives the gain of a fader position (0 … `FADER_TOP`) on a dB law: 0 is off, 1 is unity, linear in dB over DB_RANGE
/// below it and with the same slope above it.
///
/// Why: LOG and V use this law, and each mode uses it above unity.
fn db_law(x: f64) -> f64 {
    if x <= 0.0 { 0.0 } else { 10f64.powf(-DB_RANGE * (1.0 - x.min(FADER_TOP)) / 20.0) }
}

/// Gives the gain of a fader position on the law of the mode (CROSS: linear voltage; LOG and V: linear dB).
///
/// Why: the worker changes each fader position into a gain with it.
pub fn gain(mode: Mode, a: f64) -> f64 {
    let a = a.clamp(0.0, FADER_TOP);
    if mode == Mode::Cross && a <= 1.0 { a } else { db_law(a) }
}

/// Gives the target of each input fader: the selected input up, the other off. With DUCK: the other up and the
/// selected half way.
///
/// Why: the INPUT keys and DUCK set the fade with it (user, 2026-12-04: "a Duck like a half way fade").
pub fn targets(select: u8, duck: bool) -> [f64; 2] {
    let (on, other) = if duck { (0.5, 1.0) } else { (1.0, 0.0) };
    if select == 2 { [other, on] } else { [on, other] }
}

/// Gives the targets of the two faders for the side fader at `f`. In V, the outgoing goes fully down before the
/// incoming starts.
///
/// Why: the FADER side module takes the fade by hand (user, 2026-12-04: "a side module that is just a fader").
pub fn fader_targets(mode: Mode, f: f64) -> [f64; 2] {
    let f = f.clamp(0.0, 1.0);
    match mode {
        Mode::V => [(1.0 - 2.0 * f).max(0.0), (2.0 * f - 1.0).max(0.0)],
        _ => [1.0 - f, f],
    }
}

/// The level of the DUCKER input that counts as signal: a peak over KEY_DB on one of its channels, dBFS.
/// Why: the interrupt lowers the program only while it has signal.
pub const KEY_DB: f32 = -40.0;
/// The time that the program stays down after the last peak of the interrupt, s. Why: short gaps between words
/// must not bring the program back up.
pub const KEY_HOLD_S: f64 = 0.5;

/// The time of a full throw while a hand is on the side fader, s (max. 10 ms). Why: the sound follows the hand, not
/// the fade time.
pub(crate) const FADER_S: f64 = 0.01;

/// Moves the two faders one sample towards their targets. A fade takes the time of `step`. A V-fade takes the same
/// time in two halves: the faders that go down move first (at two times the rate), and the faders that go up wait.
///
/// Why: the worker calls it once for each sample, so that the fade is smooth at each rate.
pub fn advance(mode: Mode, a: &mut [f64; 2], target: [f64; 2], step: f64) {
    let v = mode == Mode::V;
    let falling = (0..2).any(|k| a[k] > target[k] + 1e-12);
    for k in 0..2 {
        let st = if v { 2.0 * step } else { step };
        if a[k] > target[k] {
            a[k] = (a[k] - st).max(target[k]);
        } else if a[k] < target[k] && !(v && falling) {
            a[k] = (a[k] + st).min(target[k]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs a fade to its end, and gives the gains on the way (at each 1 % of the time).
    fn fade(mode: Mode, from: [f64; 2], to: [f64; 2]) -> Vec<(f64, f64)> {
        let mut a = from;
        (0..=100).map(|_| { let g = (gain(mode, a[0]), gain(mode, a[1])); advance(mode, &mut a, to, 0.01); g }).collect()
    }

    #[test]
    fn the_three_laws() {
        let (one, two) = (targets(1, false), targets(2, false));
        assert_eq!((one, two), ([1.0, 0.0], [0.0, 1.0]));
        for m in [Mode::Log, Mode::Cross, Mode::V] {
            let f = fade(m, one, two);
            assert_eq!(f[0], (1.0, 0.0), "{m:?} starts on INPUT 1");
            assert_eq!(*f.last().unwrap(), (0.0, 1.0), "{m:?} ends on INPUT 2, in the fade time");
        }
        // Linear voltage: half and half at the middle. Linear dB: each 24 dB down.
        let (a, b) = fade(Mode::Cross, one, two)[50];
        assert!((a - 0.5).abs() < 1e-9 && (b - 0.5).abs() < 1e-9);
        let (a, b) = fade(Mode::Log, one, two)[50];
        assert!((20.0 * a.log10() + DB_RANGE / 2.0).abs() < 1e-6 && (a - b).abs() < 1e-9);
        // V: the outgoing is off at the middle, before the incoming starts.
        let v = fade(Mode::V, one, two);
        assert!(v[50].0 < 1e-9 && v[50].1 == 0.0);
        assert!(v[25].1 == 0.0 && v[75].0 == 0.0 && v[75].1 > 0.0);
    }

    #[test]
    fn unity_has_15_db_in_hand() {
        for m in [Mode::Log, Mode::Cross, Mode::V] {
            assert_eq!(gain(m, 1.0), 1.0, "{m:?}: 1 is unity");
            assert!((20.0 * gain(m, FADER_TOP).log10() - 15.0).abs() < 1e-9, "{m:?}: the top is +15 dB");
            assert_eq!(gain(m, 9.0), gain(m, FADER_TOP), "{m:?}: never more than the top");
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
        assert!((20.0 * end.0.log10() + DB_RANGE / 2.0).abs() < 1e-6 && end.1 == 1.0, "LOG: -24 dB under");
        let end = *fade(Mode::Cross, targets(1, false), targets(1, true)).last().unwrap();
        assert!((end.0 - 0.5).abs() < 1e-9 && end.1 == 1.0, "CROSS: -6 dB under");
        assert_eq!(*fade(Mode::Log, targets(1, true), targets(1, false)).last().unwrap(), (1.0, 0.0), "again: back");
    }
}

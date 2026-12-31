// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The P160 rack of the Tap (the P160 tab of the XTM (Ward-Beck XTM console), shown as AUTOFADER): POD16 stereo audio faders, after the
//! Ward-Beck POD16 (1998|31, firmware POD16V101, pd16v101.asm).
//!
//! A POD16 is a unity-gain two-by-one fader: two MXL (Media eXchange Layer) receivers (INPUT 1, INPUT 2), the transition, and
//! one MXL transmitter. As each routing point here, it is any number of channels: its output has as many channels as the wider input
//! (1 … 64). A narrower input goes on the first channels.
//!
//! The front panel, as the firmware reads it:
//!   MANUAL      On: the INPUT keys select. Off: they are locked out (the POD16 then follows its tallies).
//!   LOG FADE    A linear decibel cross fade (the firmware's db_table).
//!   CROSS FADE  A linear voltage cross fade (linear_table).
//!   V-FADE      A linear decibel V-fade: the outgoing input fades out, then the incoming fades in (the firmware's
//!               xdb_table).
//!   INPUT 1 / 2 Fades to that input.
//!   FADE TIME   The transition, CUT (10 milliseconds) … 10 seconds. IN is the time of the input that rises, OUT the time
//!               of the input that falls (0: the same as IN). After an INPUT key, each direction can wait first
//!               (`delay_in_s`, `delay_out_s`); DUCK and a hand never wait (XTM #446, timing.rs).
//!   RELEASE     The forced release (`release_s`, 0: never): a take goes back to the other input this long after the
//!               new input is fully up. It runs once. An INPUT key, DUCK or a hand ends the wait.
//!   REHEARSE    While it is held (`rehearse`), the output fades to the other input with the delays and the times of a
//!               take; let go, it goes back in at most 0.5 seconds. The keys and the hands stay as they are. The Tap
//!               lets go by itself 5 seconds after the fade came there. With MANUAL off it is refused.
//!   DUCK        A half-way fade (user, 2026-12-04: "a Duck like a half way fade"). The other input comes fully up.
//!               The input on air goes only half way down its law (LOG / V: −24 decibels, CROSS: −6 decibels). Push again to go
//!               back.
//!   DUCKER      A third receiver, the interrupt (user, 2026-12-04: "ducker input … the thing that lowers the program
//!               on one thing"). While it has signal (peaks over KEY_DECIBELS, held for KEY_HOLD_SECONDS after), the program on
//!               air goes half way down the law of the mode (LOG / V −24 decibels, CROSS −6 decibels), and the interrupt is heard
//!               on top. It goes down in CUT (10 milliseconds) and comes back up in the FADE TIME.
//!   FADER       The side module: two faders, INPUT 1 then INPUT 2 (user, 2026-12-13: "these need two faders... one
//!               then the other"), each 0 (off) … 1 (unity) … 1.312 (+15 decibels) on the law of the mode. A move
//!               of either takes both by hand (fader1 / fader2); an INPUT key or DUCK gives them back to the POD16.
//!               The older one-fader cross fade (fader: 0 INPUT 1 … 1 INPUT 2) still works through the API
//!               (Application Programming Interface).
//!
//! The requests (`?` an optional field, `time_s` the fade time in seconds, `time_out_s` 0 or 0.01 … 10, the delays
//! 0 … 10 seconds, `release_s` 0 … 3600 seconds; duck is true or false):
//!
//! ```text
//! GET  /api/pods                                   each POD16: inputs, mode, time, the position of the fade, peaks
//! POST /api/pods {id, in1?, in2?, duck_in?, mode?: "log"|"cross"|"v", manual?, select?: 1|2, duck?: true|false, fader?: 0…1|null, fader1?: 0…1.312|null, fader2?: 0…1.312|null, time_s?, time_out_s?, delay_in_s?, delay_out_s?, release_s?, rehearse?: true|false}
//! ```
//! The ids are POD16, POD16.2 … POD16.99. The Tap keeps them in pods.json next to the log.
//!
//! Files: this file holds the POD16 state and the ids. law.rs has the fade laws, timing.rs the times of each
//! direction. worker.rs is the audio thread, and
//! clerk.rs its work with files, on another thread.
//! api.rs answers /api/pods. store.rs keeps pods.json. plugin.rs plugs it all into the Tap.
//!
//! # Build with it
//!
//! The fade laws run alone, with no Tap: move the two faders a sample at a time, and take the gain of each.
//!
//! ```
//! use wbs_pods::{advance, gain, targets, Mode};
//!
//! let mode = Mode::Cross;
//! let mut faders = targets(1, false); // INPUT 1 is up
//! let step = 1.0 / (0.5 * 48_000.0); // FADE TIME 0.5 seconds at 48 kilohertz
//! for _ in 0..12_000 {
//!     advance(mode, &mut faders, targets(2, false), step); // fade to INPUT 2
//! }
//! let (one, two) = (gain(mode, faders[0]), gain(mode, faders[1]));
//! assert!((one - 0.5).abs() < 1e-6 && (two - 0.5).abs() < 1e-6); // half way after 0.25 seconds
//! ```

mod api;
mod clerk;
mod law;
mod plugin;
mod store;
mod timing;
mod worker;
pub use api::{devices, post, status};
pub use law::{advance, advance_apart, fader_targets, gain, targets, Mode, FADER_TOP, HEADROOM_DECIBELS, KEY_DECIBELS, KEY_HOLD_SECONDS, LONGEST_TIME, SHORTEST_TIME};
pub use plugin::plug;
pub use timing::{LONGEST_DELAY, LONGEST_RELEASE, REHEARSAL_LIMIT_SECONDS, REHEARSAL_RETURN_SECONDS};

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};
use wbs_mxl::MxlFlow;
use wbs_rackio::lock;

/// Gives an empty list of held peaks with room for the widest flow. Why: the audio thread then never makes it longer.
fn room_for_peaks() -> Vec<f32> {
    Vec::with_capacity(wbs_rackio::MAXIMUM_CHANNELS)
}

/// The state of one POD16: its inputs, its keys, the fade, the DUCKER, the output flow and the meters.
///
/// Why: the API, the worker and the store share this state under the lock of the POD16.
#[derive(Clone)]
struct Pod {
    /// The flow ids of INPUT 1 and INPUT 2 ("" = none).
    inputs: [String; 2],
    /// The labels of the two input flows.
    labels: [String; 2],
    mode: Mode,
    manual: bool,
    /// The input faded to (1 or 2).
    select: u8,
    /// DUCK is held: the other input up, this one half way.
    duck: bool,
    /// The flow id of the DUCKER key.
    key: String,
    /// The label of the DUCKER flow.
    key_label: String,
    /// True while the DUCKER lowers the program.
    keyed: bool,
    /// The samples of hold that are left after the last peak of the DUCKER.
    key_hold: f64,
    key_peak: Vec<f32>,
    /// The gain of the program under the interrupt (1: not lowered).
    key_gain: f64,
    /// The side fader while a hand is on it (0: INPUT 1 … 1: INPUT 2). Kept for the API; the face has two faders now.
    fader: Option<f64>,
    /// The two faders of the side module while a hand has them: INPUT 1, then INPUT 2, each 0 (off) … 1 (unity).
    /// Why: user, 2026-12-13: "these need two faders... one then the other".
    hands: Option<[f64; 2]>,
    /// The fade time, seconds: the time IN, of the input that rises.
    time_seconds: f64,
    /// The time OUT and the delays (timing.rs).
    timing: timing::Timing,
    /// The take that an INPUT key started, while its delays or its fade run or its forced release waits.
    take: Option<timing::Take>,
    /// REHEARSE, from its press until the faders are back. It is never saved.
    rehearsal: Option<timing::Rehearsal>,
    /// The fader of each input, 0 … 1.
    faders: [f64; 2],
    channels: usize,
    rate: u32,
    output: Option<Arc<MxlFlow>>,
    /// The channels and the rate that the output must have. The worker says it, and the opener thread makes the flow
    /// (clerk.rs). None: no input was looked for yet.
    wanted: Option<(usize, u32)>,
    /// INPUT 1 and INPUT 2 run at different rates.
    rates_differ: bool,
    input_peak: [Vec<f32>; 2],
    output_peak: Vec<f32>,
    error: String,
    /// The stop flag of the running worker. None when no worker runs.
    stop: Option<Arc<AtomicBool>>,
}

impl Pod {
    /// Makes a POD16 as the module starts: LOG, MANUAL on, INPUT 1 on air, 1 s fade, no inputs.
    fn new() -> Pod {
        Pod {
            inputs: Default::default(),
            labels: Default::default(),
            mode: Mode::Log,
            manual: true,
            select: 1,
            duck: false,
            key: String::new(),
            key_label: String::new(),
            keyed: false,
            key_hold: 0.0,
            key_peak: room_for_peaks(),
            key_gain: 1.0,
            fader: None,
            hands: None,
            time_seconds: 1.0,
            timing: timing::Timing::default(),
            take: None,
            rehearsal: None,
            faders: [1.0, 0.0],
            channels: 0,
            rate: 0,
            output: None,
            wanted: None,
            rates_differ: false,
            input_peak: [room_for_peaks(), room_for_peaks()],
            output_peak: room_for_peaks(),
            error: String::new(),
            stop: None,
        }
    }

    /// Gives this POD16 as JSON (JavaScript Object Notation) for the API (peaks and gains in decibels full scale, −120
    /// for silence).
    ///
    /// Why: GET /api/pods and each POST answer with it.
    fn json(&self, id: &str) -> Value {
        let decibels = |peaks: &[f32]| peaks.iter().map(|peak| if *peak > 1e-6 { (20.0 * peak.log10() * 10.0).round() / 10.0 } else { -120.0 }).collect::<Vec<_>>();
        let gain_decibels = self.faders.map(|fader| gain(self.mode, fader)).map(|linear| if linear > 1e-6 { (20.0 * linear.log10() * 10.0).round() / 10.0 } else { -120.0 });
        json!({
            "id": id, "in1": self.inputs[0], "in2": self.inputs[1], "in1_label": self.labels[0], "in2_label": self.labels[1],
            "mode": self.mode.name(), "manual": self.manual, "select": self.select, "duck": self.duck,
            "duck_in": self.key, "duck_in_label": self.key_label, "keyed": self.keyed, "duck_in_dbfs": decibels(&self.key_peak), "fader": self.fader, "hands": self.hands, "time_s": self.time_seconds,
            "time_out_s": self.timing.time_out_seconds, "delay_in_s": self.timing.delay_in_seconds, "delay_out_s": self.timing.delay_out_seconds,
            "release_s": self.timing.release_seconds, "release_left_s": self.release_left_seconds(), "rehearse": self.rehearses(),
            "faders": self.faders.map(|fader| (fader * 1000.0).round() / 1000.0), "fading": (0..2).any(|fader| (self.faders[fader] - self.target()[fader]).abs() > 1e-6),
            "gain_db": gain_decibels,
            "channels": self.channels, "rate": self.rate,
            "out_flow": self.output.as_ref().map(|flow| flow.flow_id.clone()), "out_label": self.output.as_ref().map(|flow| flow.label.clone()),
            "in1_dbfs": decibels(&self.input_peak[0]), "in2_dbfs": decibels(&self.input_peak[1]), "out_dbfs": decibels(&self.output_peak), "error": self.error,
        })
    }

    /// Tells if the output has the width and the rate that the worker wants.
    fn has_wanted_output(&self) -> bool {
        self.wanted.is_none() || self.output.as_ref().map(|flow| (flow.channel_count, flow.sample_rate)) == self.wanted
    }

    /// Gives the targets of the two faders: the other input while REHEARSE is held, else from the side fader while a
    /// hand is on it, else from the INPUT keys and DUCK. Why: the worker fades towards these targets.
    fn target(&self) -> [f64; 2] {
        if self.rehearses() {
            return targets(3 - self.select, false);
        }
        if let Some(hands) = self.hands {
            return hands;
        }
        match self.fader {
            Some(side) => fader_targets(self.mode, side),
            None => targets(self.select, self.duck),
        }
    }
}

/// One POD16, shared between the API and its worker.
type Shared = Arc<Mutex<Pod>>;

/// Gives the map of all POD16s, by id. Why: the API, the store and the devices list find each POD16 here.
fn state() -> &'static Mutex<BTreeMap<String, Shared>> {
    static STATE: OnceLock<Mutex<BTreeMap<String, Shared>>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// Tells if `id` is a POD16 id: POD16, POD16.2 … POD16.99. Why: the API refuses other ids. The number has one spelling
/// only (not `.02`), so that there are no more than 99.
fn valid_id(id: &str) -> bool {
    let mut parts = id.split('.');
    parts.next() == Some("POD16") && parts.next().is_none_or(|number| (2..100u32).any(|copy| copy.to_string() == number)) && parts.next().is_none()
}

/// Gives the output flow id of a POD16 (POD16.3 → `wbs-pod-pod16-3`).
///
/// Why: the worker, the devices list, the signal path and the API must use the same id.
pub fn out_flow_id(id: &str) -> String {
    format!("wbs-pod-{}", id.to_ascii_lowercase().replace('.', "-"))
}

/// Gives the POD16 with `id`, and makes it when it is not there. Why: a POST can make a new POD16.
fn pod(id: &str) -> Result<Shared, String> {
    if !valid_id(id) {
        return Err(format!("no POD16 '{id}' (POD16, POD16.2 … POD16.99)"));
    }
    Ok(lock(state()).entry(id.to_string()).or_insert_with(|| Arc::new(Mutex::new(Pod::new()))).clone())
}

/// Gives each POD16 made so far with its id. Why: whoever goes through them waits for the lock of each one, and must not hold
/// the map's meanwhile.
fn all_pods() -> Vec<(String, Shared)> {
    lock(state()).iter().map(|(id, shared)| (id.clone(), shared.clone())).collect()
}

/// The POD16s of the P160 (the XTM's P160 tab: POD16, POD16.2 … POD16.5). Each runs and transmits from the start.
pub const P160: [&str; 5] = ["POD16", "POD16.2", "POD16.3", "POD16.4", "POD16.5"];

/// Brings back the saved POD16s and starts each POD16 of the P160.
///
/// An empty input of POD16 … POD16.4 gets an M7886 announcer, two for each POD16 (user, 2026-12-06: "all the
/// announcers should feed this by default"): POD16 gets announcers 1 + 2, POD16.2 gets 3 + 4 … POD16.4 gets 7 + 8
/// (SUB MODULE - COMS.WBSps.ca/rust wbs-coms-mic<number>). An input that the user picked stays as picked.
///
/// Why: plugin.rs calls it when the Tap starts.
pub fn start() {
    store::restore();
    for (index, id) in P160.iter().enumerate().take(4) {
        if let Ok(shared) = pod(id) {
            let (set, running) = {
                let mut guard = lock(&shared);
                let mut set = false;
                for input in 0..2 {
                    if guard.inputs[input].is_empty() { guard.inputs[input] = format!("wbs-coms-mic{}", 2 * index + input + 1); set = true; }
                }
                (set, guard.stop.is_some())
            };
            // A restored POD16 that runs already must open its new receivers.
            if set && running { worker::run(id, &shared); }
        }
    }
    for id in P160 {
        if let Ok(shared) = pod(id) {
            if lock(&shared).stop.is_none() {
                worker::run(id, &shared);
            }
        }
    }
}


/// Gives the name of a POD16 on the screen and on its flow: POD16 → "AutoFader", POD16.5 → "AutoFader 5".
///
/// Why: user, 2026-12-07: "this should be called AutoFader". The id stays POD16 …, so that saved racks and the API
/// keep working.
pub fn shown_name(id: &str) -> String {
    match id.strip_prefix("POD16").and_then(|rest| rest.strip_prefix('.')) {
        Some(number) => format!("AutoFader {number}"),
        None => "AutoFader".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert!(valid_id("POD16") && valid_id("POD16.10"));
        assert!(!valid_id("POD16.1") && !valid_id("POD17") && !valid_id("POD16.2.3"));
        assert!(["POD16.02", "POD16.+2", "POD16.002", "POD16."].iter().all(|id| !valid_id(id)), "one spelling for each");
        assert_eq!(out_flow_id("POD16.3"), "wbs-pod-pod16-3");
    }
}

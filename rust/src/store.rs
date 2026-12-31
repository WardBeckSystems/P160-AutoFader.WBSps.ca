// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The saved state of the POD16s: pods.json next to the log of the Tap.
//!
//! Why a separate file: the disk is one job. Used by: api.rs (`save` after each POST), lib.rs (`restore` at the start).

use crate::law::{Mode, LONGEST_TIME, SHORTEST_TIME};
use crate::worker::run;
use crate::timing::Timing;
use crate::{all_pods, pod, Pod};
use wbs_rackio::lock;
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::sync::Mutex;

/// Gives the path of pods.json, next to the log of the Tap. Why: the POD16s stay with the other Tap state.
fn file() -> PathBuf {
    wbs_log::log_path().with_file_name("pods.json")
}

/// Writes the inputs and keys of each POD16 to pods.json. A failure goes to the log. While a forced release waits, the
/// input is the one that it goes back to.
///
/// Why: the POD16s must come back as they were after a restart of the Tap.
pub(crate) fn save() {
    // One save at a time, so that the file has the last change; no other route waits for the file.
    static SAVING: Mutex<()> = Mutex::new(());
    let _one = lock(&SAVING);
    let saved: Map<String, Value> = all_pods()
        .into_iter()
        .map(|(id, shared)| {
            let pod = lock(&shared).clone();
            (id, json!({"in1": pod.inputs[0], "in2": pod.inputs[1], "duck_in": pod.key, "mode": pod.mode.name(), "manual": pod.manual, "select": pod.saved_select(), "duck": pod.duck, "time_s": pod.time_seconds,
                "time_out_s": pod.timing.time_out_seconds, "delay_in_s": pod.timing.delay_in_seconds, "delay_out_s": pod.timing.delay_out_seconds, "release_s": pod.timing.release_seconds}))
        })
        .collect();
    let path = file();
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if let Err(error) = std::fs::write(&path, serde_json::to_string_pretty(&Value::Object(saved)).unwrap_or_default()) {
        wbs_log::warn("pods", &format!("could not save {}: {error}", path.display()));
    }
}

/// Reads pods.json and starts each saved POD16, with its faders already at their targets.
///
/// Why: `start` brings back the POD16s as the user left them.
pub(crate) fn restore() {
    let Ok(text) = std::fs::read_to_string(file()) else { return };
    let Ok(Value::Object(saved)) = serde_json::from_str::<Value>(&text) else { return };
    for (id, value) in saved {
        let Ok(shared) = pod(&id) else { continue };
        set_saved(&mut lock(&shared), &value);
        run(&id, &shared);
    }
}

/// Sets a POD16 as `value` of pods.json has it, with its faders already at their targets. A field that the file does
/// not have gets the value of a new POD16; a time of timing.rs that it does not have is 0.
///
/// Why: a pods.json of an older Tap must give the fade that it gave there.
fn set_saved(pod: &mut Pod, value: &Value) {
    let text = |field: &str| value.get(field).and_then(Value::as_str).unwrap_or_default().to_string();
    pod.inputs = [text("in1"), text("in2")];
    pod.key = text("duck_in");
    pod.mode = Mode::parse(&text("mode")).unwrap_or(Mode::Log);
    pod.manual = value.get("manual").and_then(Value::as_bool).unwrap_or(true);
    pod.select = if value.get("select").and_then(Value::as_u64) == Some(2) { 2 } else { 1 };
    pod.time_seconds = value.get("time_s").and_then(Value::as_f64).unwrap_or(1.0).clamp(SHORTEST_TIME, LONGEST_TIME);
    pod.timing = Timing::saved(value);
    pod.duck = value.get("duck").and_then(Value::as_bool).unwrap_or(false);
    pod.faders = pod.target();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::law::advance;

    /// A POD16 of a pods.json of before the times of timing.rs fades as it did: one time for both directions, no delay.
    #[test]
    fn an_old_file_gives_the_fade_of_before() {
        let mut pod = Pod::new();
        set_saved(&mut pod, &json!({"in1": "first", "in2": "", "duck_in": "", "mode": "v", "manual": true, "select": 2, "duck": false, "time_s": 0.05}));
        assert_eq!((pod.timing, pod.faders, pod.inputs[0].as_str()), (Timing::default(), [0.0, 1.0], "first"));
        let mut before = pod.faders;
        pod.press_input(1);
        for _sample in 0..60 {
            pod.move_faders(1000.0);
            advance(Mode::V, &mut before, [1.0, 0.0], 1.0 / (0.05 * 1000.0));
            assert_eq!(pod.faders, before);
        }
        assert_eq!(pod.faders, [1.0, 0.0]);
    }

    /// A file with the times gives them back, each inside its range.
    #[test]
    fn a_file_with_the_times_gives_them_back() {
        let mut pod = Pod::new();
        set_saved(&mut pod, &json!({"time_s": 2, "time_out_s": 3.5, "delay_in_s": 0.5, "delay_out_s": 99, "release_s": 30}));
        assert_eq!(pod.timing, Timing { time_out_seconds: 3.5, delay_in_seconds: 0.5, delay_out_seconds: 10.0, release_seconds: 30.0 });
        assert!(pod.take.is_none() && !pod.release_waits(), "a restart ends the stay: no release waits");
    }
}

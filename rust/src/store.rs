// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The saved state of the POD16s: pods.json next to the log of the Tap.
//!
//! Why a separate file: the disk is one job. Used by: api.rs (`save` after each POST), lib.rs (`restore` at the start).

use crate::law::{Mode, LONGEST_TIME, SHORTEST_TIME};
use crate::worker::run;
use crate::{all_pods, pod};
use wbs_rackio::lock;
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::sync::Mutex;

/// Gives the path of pods.json, next to the log of the Tap. Why: the POD16s stay with the other Tap state.
fn file() -> PathBuf {
    wbs_log::log_path().with_file_name("pods.json")
}

/// Writes the inputs and keys of each POD16 to pods.json. A failure goes to the log.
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
            (id, json!({"in1": pod.inputs[0], "in2": pod.inputs[1], "duck_in": pod.key, "mode": pod.mode.name(), "manual": pod.manual, "select": pod.select, "duck": pod.duck, "time_s": pod.time_seconds}))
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
        {
            let mut pod = lock(&shared);
            let text = |field: &str| value.get(field).and_then(Value::as_str).unwrap_or_default().to_string();
            pod.inputs = [text("in1"), text("in2")];
            pod.key = text("duck_in");
            pod.mode = Mode::parse(&text("mode")).unwrap_or(Mode::Log);
            pod.manual = value.get("manual").and_then(Value::as_bool).unwrap_or(true);
            pod.select = if value.get("select").and_then(Value::as_u64) == Some(2) { 2 } else { 1 };
            pod.time_seconds = value.get("time_s").and_then(Value::as_f64).unwrap_or(1.0).clamp(SHORTEST_TIME, LONGEST_TIME);
            pod.duck = value.get("duck").and_then(Value::as_bool).unwrap_or(false);
            pod.faders = pod.target();
        }
        run(&id, &shared);
    }
}

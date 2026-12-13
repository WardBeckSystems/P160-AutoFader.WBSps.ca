// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The saved state of the POD16s: pods.json next to the log of the Tap.
//!
//! Why a separate file: the disk is one job. Used by: api.rs (`save` after each POST), lib.rs (`restore` at the start).

use crate::law::{Mode, TIME_MAX, TIME_MIN};
use crate::worker::run;
use crate::{pod, state};
use wbs_rackio::lock;
use serde_json::{json, Map, Value};
use std::path::PathBuf;

/// Gives the path of pods.json, next to the log of the Tap. Why: the POD16s stay with the other Tap state.
fn file() -> PathBuf {
    wbs_log::log_path().with_file_name("pods.json")
}

/// Writes the inputs and keys of each POD16 to pods.json. A failure goes to the log.
///
/// Why: the POD16s must come back as they were after a restart of the Tap.
pub(crate) fn save() {
    let s = lock(state());
    let m: Map<String, Value> = s
        .iter()
        .map(|(id, p)| {
            let g = lock(p);
            (id.clone(), json!({"in1": g.inputs[0], "in2": g.inputs[1], "duck_in": g.key, "mode": g.mode.name(), "manual": g.manual, "select": g.select, "duck": g.duck, "time_s": g.time_s}))
        })
        .collect();
    let f = file();
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Err(e) = std::fs::write(&f, serde_json::to_string_pretty(&Value::Object(m)).unwrap_or_default()) {
        wbs_log::warn("pods", &format!("could not save {}: {e}", f.display()));
    }
}

/// Reads pods.json and starts each saved POD16, with its faders already at their targets.
///
/// Why: `start` brings back the POD16s as the user left them.
pub(crate) fn restore() {
    let Ok(text) = std::fs::read_to_string(file()) else { return };
    let Ok(Value::Object(saved)) = serde_json::from_str::<Value>(&text) else { return };
    for (id, v) in saved {
        let Ok(p) = pod(&id) else { continue };
        {
            let mut g = lock(&p);
            let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
            g.inputs = [s("in1"), s("in2")];
            g.key = s("duck_in");
            g.mode = Mode::parse(&s("mode")).unwrap_or(Mode::Log);
            g.manual = v.get("manual").and_then(Value::as_bool).unwrap_or(true);
            g.select = if v.get("select").and_then(Value::as_u64) == Some(2) { 2 } else { 1 };
            g.time_s = v.get("time_s").and_then(Value::as_f64).unwrap_or(1.0).clamp(TIME_MIN, TIME_MAX);
            g.duck = v.get("duck").and_then(Value::as_bool).unwrap_or(false);
            g.a = g.target();
        }
        run(&id, &p);
    }
}

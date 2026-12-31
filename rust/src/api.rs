// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The API (Application Programming Interface) of the P160 rack: GET and POST /api/pods, and the devices list (GET /api/plugins).
//!
//! Why a separate file: the API reads and changes the POD16s, but does not play audio or touch the disk itself.
//! Used by: lib.rs (re-exports `status`, `post`, `devices`), plugin.rs.

use crate::law::{Mode, LONGEST_TIME, SHORTEST_TIME};
use crate::store::save;
use crate::worker::run;
use crate::{all_pods, out_flow_id, pod, shown_name, Pod, Shared, P160};
use serde_json::{json, Map, Value};
use wbs_rackio::{lock, MAXIMUM_CHANNELS};

/// Gives the state for GET /api/pods: each POD16, the range of the fade time, the modes and the channel limit.
///
/// Why: the P160 face of the XTM (Ward-Beck XTM console) draws from this answer.
pub fn status() -> Value {
    let pods: Map<String, Value> = all_pods()
        .into_iter()
        .map(|(id, shared)| {
            let answer = json_of(&id, &shared);
            (id, answer)
        })
        .collect();
    json!({"pods": pods, "time_range": [SHORTEST_TIME, LONGEST_TIME], "modes": ["log", "cross", "v"], "max_channels": MAXIMUM_CHANNELS})
}

/// Gives POD16 `id` as the API shows it. Why: its audio thread waits for its lock, so the lock is held for a copy only, and the
/// text is built after that.
fn json_of(id: &str, shared: &Shared) -> Value {
    let pod = lock(shared).clone();
    pod.json(id)
}

/// Gives the devices of the rack (GET /api/plugins): the POD16s of the P160, then each other POD16 made over the API.
///
/// Why: the Tap lists each device of each plugin. The call is fast: it reads the state of each POD16 under its lock.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let pods = all_pods();
    let mut devices: Vec<wbs_plugin::Device> = P160.iter().filter(|id| !pods.iter().any(|(made, _)| made == *id)).map(|id| pod_device(id, None)).collect();
    devices.extend(pods.iter().map(|(id, shared)| pod_device(id, Some(&lock(shared)))));
    devices.sort_by_key(|device| pod_order(&device.id));
    devices
}

/// Gives the sort key of a POD16 id: POD16 first, then POD16.2, POD16.3 … by number.
fn pod_order(id: &str) -> u32 {
    id.strip_prefix("POD16.").and_then(|number| number.parse().ok()).unwrap_or(1)
}

/// Makes the device of one POD16. With no state (`None`), the device is idle. Why: `devices` lists the P160 POD16s
/// before they start.
fn pod_device(id: &str, state: Option<&Pod>) -> wbs_plugin::Device {
    let mut device = wbs_plugin::Device {
        id: id.to_string(),
        label: shown_name(id),
        kind: "pod16".into(),
        writes: vec![out_flow_id(id)],
        endpoints: vec![format!("/api/pods#{id}")],
        ..Default::default()
    };
    if let Some(pod) = state {
        device.on = pod.stop.is_some();
        device.reads = pod.inputs.iter().chain(std::iter::once(&pod.key)).filter(|flow| !flow.is_empty()).cloned().collect();
        device.extra = json!({"mode": pod.mode.name(), "manual": pod.manual, "select": pod.select, "duck": pod.duck, "keyed": pod.keyed,
            "channels": pod.channels, "rate": pod.rate, "error": pod.error});
    }
    device
}

/// Does one POST /api/pods and answers with that POD16. A new input or DUCKER restarts its worker. Each POST saves
/// pods.json.
///
/// Why: each key, knob and pick on the P160 face comes here. With MANUAL off, the INPUT keys and DUCK are locked out,
/// as on the module.
pub fn post(request: &Map<String, Value>) -> Result<Value, String> {
    let id = request.get("id").and_then(Value::as_str).ok_or("id is missing")?.to_string();
    let shared = pod(&id)?;
    {
        let mut pod = lock(&shared);
        if let Some(mode) = request.get("mode") {
            pod.mode = Mode::parse(mode.as_str().unwrap_or_default()).ok_or("mode must be log, cross or v")?;
        }
        if let Some(manual) = request.get("manual") {
            pod.manual = wbs_values::is_switched_on(manual);
        }
        if let Some(time) = request.get("time_s") {
            pod.time_seconds = time.as_f64().ok_or("time_s must be a number")?.clamp(SHORTEST_TIME, LONGEST_TIME);
        }
        if let Some(select) = request.get("select") {
            let select = select.as_u64().filter(|select| *select == 1 || *select == 2).ok_or("select must be 1 or 2")? as u8;
            if !pod.manual {
                return Err(format!("{id}: MANUAL is off, the INPUT keys are locked out"));
            }
            pod.select = select;
            pod.duck = false;
            pod.fader = None;
            pod.hands = None;
        }
        if let Some(duck) = request.get("duck") {
            if !pod.manual {
                return Err(format!("{id}: MANUAL is off, DUCK is locked out"));
            }
            pod.duck = wbs_values::is_switched_on(duck);
            pod.fader = None;
            pod.hands = None;
        }
        if let Some(fader) = request.get("fader") {
            pod.fader = if fader.is_null() { None } else { Some(fader.as_f64().ok_or("fader must be 0 … 1 or null")?.clamp(0.0, 1.0)) };
            // The INPUT key that is on is the side nearer to the fader.
            if let Some(side) = pod.fader {
                pod.select = if side > 0.5 { 2 } else { 1 };
                pod.duck = false;
            }
            pod.hands = None;
        }
        // The two faders of the side module: INPUT 1, then INPUT 2. A hand on one takes both, from where they are.
        for (index, key) in ["fader1", "fader2"].into_iter().enumerate() {
            let Some(value) = request.get(key) else { continue };
            if value.is_null() {
                pod.hands = None;
                continue;
            }
            let position = value.as_f64().ok_or(format!("{key} must be 0 … {:.3} or null (1 = unity)", crate::law::FADER_TOP))?.clamp(0.0, crate::law::FADER_TOP);
            let mut hands = pod.hands.unwrap_or(pod.faders);
            hands[index] = position;
            pod.hands = Some(hands);
            pod.fader = None;
            pod.duck = false;
            // The INPUT key that is on is the input that is higher.
            pod.select = if hands[1] > hands[0] { 2 } else { 1 };
        }
    }
    let mut restart = false;
    if let Some(value) = request.get("duck_in") {
        let flow = value.as_str().unwrap_or_default().trim().to_string();
        if flow == out_flow_id(&id) {
            return Err(format!("{id} cannot key from its own output"));
        }
        let mut pod = lock(&shared);
        if pod.key != flow {
            pod.key = flow;
            pod.keyed = false;
            pod.key_hold = 0.0;
            pod.key_peak.clear();
            pod.key_label.clear();
            restart = true;
        }
    }
    for (field, input) in [("in1", 0usize), ("in2", 1)] {
        if let Some(value) = request.get(field) {
            let flow = value.as_str().unwrap_or_default().trim().to_string();
            if flow == out_flow_id(&id) {
                return Err(format!("{id} cannot take its own output"));
            }
            let mut pod = lock(&shared);
            if pod.inputs[input] != flow {
                pod.inputs[input] = flow;
                restart = true;
            }
        }
    }
    if restart || lock(&shared).stop.is_none() {
        run(&id, &shared);
    }
    save();
    Ok(json_of(&id, &shared))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_are_the_five_autofaders_of_the_rack() {
        let devices = devices();
        let ids: Vec<&str> = devices.iter().map(|device| device.id.as_str()).collect();
        assert_eq!(ids, P160);
        assert_eq!(devices[2].kind, "pod16");
        assert_eq!(devices[2].writes, ["wbs-pod-pod16-3"]);
        assert_eq!(devices[4].label, "AutoFader 5");
    }
}

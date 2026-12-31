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
///
/// The first POD16 has a second endpoint, `/api/pods#1`: its parameters are `pods/1/…`, and its id has no number of
/// its own, so its board on the console found no settings (XTM (Ward-Beck XTM console) #446).
fn pod_device(id: &str, state: Option<&Pod>) -> wbs_plugin::Device {
    let mut device = wbs_plugin::Device {
        id: id.to_string(),
        label: shown_name(id),
        kind: "pod16".into(),
        writes: vec![out_flow_id(id)],
        endpoints: vec![format!("/api/pods#{id}")],
        ..Default::default()
    };
    if id == "POD16" {
        device.endpoints.push("/api/pods#1".into());
    }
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
        set_keys(&mut pod, &id, request)?;
        set_hands(&mut pod, request)?;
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

/// Sets the mode, MANUAL, the times and the keys that the request names. With MANUAL off, the INPUT keys, DUCK and a
/// press of REHEARSE are refused.
///
/// Why: apart from `post`, so that a test can push a key without a worker and without pods.json.
fn set_keys(pod: &mut Pod, id: &str, request: &Map<String, Value>) -> Result<(), String> {
    if let Some(mode) = request.get("mode") {
        pod.mode = Mode::parse(mode.as_str().unwrap_or_default()).ok_or("mode must be log, cross or v")?;
    }
    if let Some(manual) = request.get("manual") {
        pod.manual = wbs_values::is_switched_on(manual);
    }
    if let Some(time) = request.get("time_s") {
        pod.time_seconds = time.as_f64().ok_or("time_s must be a number")?.clamp(SHORTEST_TIME, LONGEST_TIME);
    }
    pod.timing.read(request)?;
    if let Some(select) = request.get("select") {
        let select = select.as_u64().filter(|select| *select == 1 || *select == 2).ok_or("select must be 1 or 2")? as u8;
        if !pod.manual {
            return Err(format!("{id}: MANUAL is off, the INPUT keys are locked out"));
        }
        pod.press_input(select);
    }
    if let Some(duck) = request.get("duck") {
        if !pod.manual {
            return Err(format!("{id}: MANUAL is off, DUCK is locked out"));
        }
        pod.duck = wbs_values::is_switched_on(duck);
        pod.end_take();
        pod.fader = None;
        pod.hands = None;
    }
    if let Some(rehearse) = request.get("rehearse") {
        pod.rehearse(id, wbs_values::is_switched_on(rehearse))?;
    }
    Ok(())
}

/// Sets the faders that a hand has: the side fader (`fader`) or the two faders of the side module (`fader1`,
/// `fader2`). A hand ends the take and the rehearsal: the delays and the forced release are over.
///
/// Why: a hand wins at any moment.
fn set_hands(pod: &mut Pod, request: &Map<String, Value>) -> Result<(), String> {
    if ["fader", "fader1", "fader2"].iter().any(|key| request.contains_key(*key)) {
        pod.end_take();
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
    Ok(())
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
        // The first one also answers to the number of its parameters (pods/1/…); the others have theirs in the id.
        assert_eq!(devices[0].endpoints, ["/api/pods#POD16", "/api/pods#1"]);
        assert_eq!(devices[1].endpoints, ["/api/pods#POD16.2"]);
    }

    /// Reads a request from its text.
    fn request(text: &str) -> Map<String, Value> {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_request_sets_the_times_in_any_order() {
        let mut pod = Pod::new();
        set_keys(&mut pod, "POD16", &request(r#"{"delay_in_s": 0.5}"#)).unwrap();
        set_keys(&mut pod, "POD16", &request(r#"{"time_out_s": 3, "time_s": 1}"#)).unwrap();
        let answer = pod.json("POD16");
        assert_eq!((answer["time_s"].as_f64(), answer["time_out_s"].as_f64(), answer["delay_in_s"].as_f64(), answer["delay_out_s"].as_f64()), (Some(1.0), Some(3.0), Some(0.5), Some(0.0)));
        assert!(set_keys(&mut pod, "POD16", &request(r#"{"time_out_s": "long"}"#)).is_err());
    }

    #[test]
    fn duck_and_a_hand_end_the_take_of_a_key() {
        let mut pod = Pod::new();
        set_keys(&mut pod, "POD16", &request(r#"{"delay_in_s": 5, "select": 2}"#)).unwrap();
        assert!(pod.take.is_some());
        set_keys(&mut pod, "POD16", &request(r#"{"duck": true}"#)).unwrap();
        assert!(pod.take.is_none(), "DUCK has no delay");
        set_keys(&mut pod, "POD16", &request(r#"{"select": 1}"#)).unwrap();
        assert!(pod.take.is_some());
        set_hands(&mut pod, &request(r#"{"fader2": 0.5}"#)).unwrap();
        assert!(pod.take.is_none() && pod.hands == Some([1.0, 0.5]), "a hand has no delay");
        // The forced release: the answer counts it, and a hand ends it.
        set_keys(&mut pod, "POD16", &request(r#"{"release_s": 12, "select": 2}"#)).unwrap();
        assert_eq!((pod.json("POD16")["release_s"].as_f64(), pod.json("POD16")["release_left_s"].as_f64()), (Some(12.0), Some(12.0)));
        set_hands(&mut pod, &request(r#"{"fader": 0.9}"#)).unwrap();
        assert!(pod.json("POD16")["release_left_s"].is_null());
        pod.manual = false;
        assert!(set_keys(&mut pod, "POD16", &request(r#"{"select": 2}"#)).is_err(), "MANUAL off: the INPUT keys are locked out");
    }

    #[test]
    fn rehearse_is_a_key_that_is_held() {
        let mut pod = Pod::new();
        set_keys(&mut pod, "POD16", &request(r#"{"rehearse": true}"#)).unwrap();
        let answer = pod.json("POD16");
        assert_eq!((answer["rehearse"].as_bool(), answer["select"].as_u64(), answer["fading"].as_bool()), (Some(true), Some(1), Some(true)));
        set_keys(&mut pod, "POD16", &request(r#"{"rehearse": false}"#)).unwrap();
        assert_eq!(pod.json("POD16")["rehearse"].as_bool(), Some(false));
        set_keys(&mut pod, "POD16", &request(r#"{"rehearse": true}"#)).unwrap();
        set_hands(&mut pod, &request(r#"{"fader1": 0.5}"#)).unwrap();
        assert!(pod.rehearsal.is_none(), "a hand ends the rehearsal");
        pod.manual = false;
        let refused = set_keys(&mut pod, "POD16", &request(r#"{"rehearse": true}"#)).unwrap_err();
        assert!(refused.contains("MANUAL is off"), "{refused}");
    }
}

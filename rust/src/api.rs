// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The API of the P160 rack: GET and POST /api/pods, and the devices list (GET /api/plugins).
//!
//! Why a separate file: the API reads and changes the POD16s, but does not play audio or touch the disk itself.
//! Used by: lib.rs (re-exports `status`, `post`, `devices`), plugin.rs.

use crate::law::{Mode, TIME_MAX, TIME_MIN};
use crate::store::save;
use crate::worker::run;
use crate::{out_flow_id, pod, shown_name, state, Pod, Shared, P160};
use serde_json::{json, Map, Value};
use wbs_rackio::{lock, MAX_CHANNELS};

/// Gives the state for GET /api/pods: each POD16, the range of the fade time, the modes and the channel limit.
///
/// Why: the P160 face of the XTM draws from this answer.
pub fn status() -> Value {
    let s = lock(state());
    let pods: Map<String, Value> = s.iter().map(|(id, p)| (id.clone(), lock(p).json(id))).collect();
    json!({"pods": pods, "time_range": [TIME_MIN, TIME_MAX], "modes": ["log", "cross", "v"], "max_channels": MAX_CHANNELS})
}

/// Gives the devices of the rack (GET /api/plugins): the POD16s of the P160, then each other POD16 made over the API.
///
/// Why: the Tap lists each device of each plugin. The call is fast: it reads the state of each POD16 under its lock.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let pods: Vec<(String, Shared)> = lock(state()).iter().map(|(id, p)| (id.clone(), p.clone())).collect();
    let mut v: Vec<wbs_plugin::Device> = P160.iter().filter(|id| !pods.iter().any(|(k, _)| k == *id)).map(|id| pod_device(id, None)).collect();
    v.extend(pods.iter().map(|(id, p)| pod_device(id, Some(&lock(p)))));
    v.sort_by_key(|d| pod_order(&d.id));
    v
}

/// Gives the sort key of a POD16 id: POD16 first, then POD16.2, POD16.3 … by number.
fn pod_order(id: &str) -> u32 {
    id.strip_prefix("POD16.").and_then(|n| n.parse().ok()).unwrap_or(1)
}

/// Makes the device of one POD16. With no state (`None`), the device is idle. Why: `devices` lists the P160 POD16s
/// before they start.
fn pod_device(id: &str, p: Option<&Pod>) -> wbs_plugin::Device {
    let mut d = wbs_plugin::Device {
        id: id.to_string(),
        label: shown_name(id),
        kind: "pod16".into(),
        writes: vec![out_flow_id(id)],
        endpoints: vec![format!("/api/pods#{id}")],
        ..Default::default()
    };
    if let Some(p) = p {
        d.on = p.stop.is_some();
        d.reads = p.inputs.iter().chain(std::iter::once(&p.key)).filter(|f| !f.is_empty()).cloned().collect();
        d.extra = json!({"mode": p.mode.name(), "manual": p.manual, "select": p.select, "duck": p.duck, "keyed": p.keyed,
            "channels": p.channels, "rate": p.rate, "error": p.error});
    }
    d
}

/// Does one POST /api/pods and answers with that POD16. A new input or DUCKER restarts its worker. Each POST saves
/// pods.json.
///
/// Why: each key, knob and pick on the P160 face comes here. With MANUAL off, the INPUT keys and DUCK are locked out,
/// as on the module.
pub fn post(d: &Map<String, Value>) -> Result<Value, String> {
    let id = d.get("id").and_then(Value::as_str).ok_or("id is missing")?.to_string();
    let p = pod(&id)?;
    {
        let mut g = lock(&p);
        if let Some(m) = d.get("mode") {
            g.mode = Mode::parse(m.as_str().unwrap_or_default()).ok_or("mode must be log, cross or v")?;
        }
        if let Some(m) = d.get("manual") {
            g.manual = wbs_pyshim::truthy(m);
        }
        if let Some(t) = d.get("time_s") {
            g.time_s = t.as_f64().ok_or("time_s must be a number")?.clamp(TIME_MIN, TIME_MAX);
        }
        if let Some(s) = d.get("select") {
            let s = s.as_u64().filter(|s| *s == 1 || *s == 2).ok_or("select must be 1 or 2")? as u8;
            if !g.manual {
                return Err(format!("{id}: MANUAL is off, the INPUT keys are locked out"));
            }
            g.select = s;
            g.duck = false;
            g.fader = None;
            g.hands = None;
        }
        if let Some(dk) = d.get("duck") {
            if !g.manual {
                return Err(format!("{id}: MANUAL is off, DUCK is locked out"));
            }
            g.duck = wbs_pyshim::truthy(dk);
            g.fader = None;
            g.hands = None;
        }
        if let Some(f) = d.get("fader") {
            g.fader = if f.is_null() { None } else { Some(f.as_f64().ok_or("fader must be 0 … 1 or null")?.clamp(0.0, 1.0)) };
            // The INPUT key that is on is the side nearer to the fader.
            if let Some(f) = g.fader {
                g.select = if f > 0.5 { 2 } else { 1 };
                g.duck = false;
            }
            g.hands = None;
        }
        // The two faders of the side module: INPUT 1, then INPUT 2. A hand on one takes both, from where they are.
        for (k, key) in ["fader1", "fader2"].into_iter().enumerate() {
            let Some(f) = d.get(key) else { continue };
            if f.is_null() {
                g.hands = None;
                continue;
            }
            let f = f.as_f64().ok_or(format!("{key} must be 0 … {:.3} or null (1 = unity)", crate::law::FADER_TOP))?.clamp(0.0, crate::law::FADER_TOP);
            let mut h = g.hands.unwrap_or(g.a);
            h[k] = f;
            g.hands = Some(h);
            g.fader = None;
            g.duck = false;
            // The INPUT key that is on is the input that is higher.
            g.select = if h[1] > h[0] { 2 } else { 1 };
        }
    }
    let mut restart = false;
    if let Some(v) = d.get("duck_in") {
        let v = v.as_str().unwrap_or_default().trim().to_string();
        if v == out_flow_id(&id) {
            return Err(format!("{id} cannot key from its own output"));
        }
        let mut g = lock(&p);
        if g.key != v {
            g.key = v;
            g.keyed = false;
            g.key_hold = 0.0;
            g.key_peak.clear();
            g.key_label.clear();
            restart = true;
        }
    }
    for (k, i) in [("in1", 0usize), ("in2", 1)] {
        if let Some(v) = d.get(k) {
            let v = v.as_str().unwrap_or_default().trim().to_string();
            if v == out_flow_id(&id) {
                return Err(format!("{id} cannot take its own output"));
            }
            let mut g = lock(&p);
            if g.inputs[i] != v {
                g.inputs[i] = v;
                restart = true;
            }
        }
    }
    if restart || lock(&p).stop.is_none() {
        run(&id, &p);
    }
    save();
    let v = lock(&p).json(&id);
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_the_p160_pod16s() {
        let d = devices();
        let ids: Vec<&str> = d.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, P160);
        assert_eq!(d[2].kind, "pod16");
        assert_eq!(d[2].writes, ["wbs-pod-pod16-3"]);
        assert_eq!(d[4].label, "AutoFader 5");
    }
}

// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Plugs the P160 rack into the Tap: /api/pods, the devices, the signal path of each POD16 output, and the
//! parameters for the registry.
//!
//! Why a separate file: the plugin contract of the Tap (`wbs_plugin`) is one job. Used by: lib.rs (`plug`).

use wbs_plugin::reply::loads_object;
use wbs_plugin::{json_reply, Plugin, RouteResult};

/// The P160 plugin. Why: the Tap host routes /api/pods to it.
struct PodsPlugin;

/// The routes and devices of the rack. Why: the Tap host calls these for each request.
impl Plugin for PodsPlugin {
    wbs_plugin::endpoints!();
    /// The plugin name: "pods".
    fn name(&self) -> &'static str {
        "pods"
    }

    /// The POD16s. Why: GET /api/plugins lists them.
    fn devices(&self) -> Vec<wbs_plugin::Device> {
        crate::devices()
    }

    /// Answers GET /api/pods.
    fn get(&self, path: &str, _query: &str) -> Option<RouteResult> {
        match path {
            "/api/pods" => Some(Ok(json_reply(&crate::status()))),
            _ => None,
        }
    }

    /// Answers POST /api/pods.
    fn post(&self, path: &str, body: &str) -> Option<RouteResult> {
        match path {
            "/api/pods" => Some(loads_object(body).and_then(|request| crate::post(&request)).map(|answer| json_reply(&answer))),
            _ => None,
        }
    }
}

/// Plugs the POD16s into the host, and starts them 3 seconds later.
///
/// Why: the Tap calls each plugin at the start. The POD16s must wait until the MXL (Media eXchange Layer) engine is up.
pub fn plug() {
    wbs_plugin::register(&PodsPlugin);
    wbs_plugin::path::provide(hop);
    wbs_plugin::shape::declare(&APP);
    wbs_plugin::params::declare(parameters());
    // The POD16s receive again when the MXL engine is up.
    wbs_plugin::spawn_named("p160-start", || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        crate::start();
    });
}

/// Gives the signal path of a POD16 output (wbs_plugin::path): its two inputs, the DUCKER and the fade between them.
///
/// Why: the path view of the XTM (Ward-Beck XTM console) explains where each flow comes from.
fn hop(flow: &str) -> Option<wbs_plugin::path::Hop> {
    use wbs_plugin::path::Hop;
    if !flow.starts_with("wbs-pod-") {
        return None;
    }
    let status = crate::status();
    let (id, pod) = status["pods"].as_object()?.iter().find(|(id, _)| crate::out_flow_id(id) == flow)?;
    let mut hop = Hop::new().flow(pod["in1"].as_str().unwrap_or("")).flow(pod["in2"].as_str().unwrap_or(""));
    let key = pod["duck_in"].as_str().unwrap_or("");
    if !key.is_empty() {
        hop = hop.flow(key);
    }
    let gains = pod["gain_db"].as_array().map(|values| values.iter().map(|value| format!("{:+.1} dB", value.as_f64().unwrap_or(-120.0))).collect::<Vec<_>>()).unwrap_or_default();
    // No input set: the POD16 waits for one by design (idle on the signal map, XTM #25).
    let unfed = hop.inputs.is_empty();
    let hop = hop.step(format!(
        "{}: {} fade, {} s, {}, INPUT {} selected{}{}",
        crate::shown_name(id),
        pod["mode"].as_str().unwrap_or(""),
        pod["time_s"].as_f64().unwrap_or(0.0),
        if pod["manual"].as_bool().unwrap_or(false) { "MANUAL" } else { "AUTO" },
        pod["select"],
        if pod["duck"].as_bool().unwrap_or(false) { ", DUCK on (half-way)" } else { "" },
        if gains.len() == 2 { format!(", gains INPUT 1 {} / INPUT 2 {}", gains[0], gains[1]) } else { String::new() },
    ));
    Some(if unfed { hop.idle() } else { hop })
}

/// Gives the parameters of the five POD16s of the P160 (POD16, POD16.2 … POD16.5) for the registry
/// (the parameter registry of the wbs_plugin crate): pods/<number>/…. A POD16 is made the first time it is set.
/// Until then, its values read nothing.
///
/// Why: IS-07, IS-12 (the NMOS (Networked Media Open Specifications) event and control interfaces), the API
/// (Application Programming Interface) card and LOGIC read and set the rack through these parameters.
pub fn parameters() -> Vec<wbs_plugin::params::Parameter> {
    use wbs_plugin::params::Parameter;
    const MODULE: &str = "pods";
    const ADDRESS: &str = "/api/pods";
    let mut parameters = Vec::new();
    for number in 1..=5 {
        let id = if number == 1 { "POD16".to_string() } else { format!("POD16.{number}") };
        let (path, label, pointer) = (format!("pods/{number}"), id.clone(), format!("/pods/{id}"));
        let body = |key: &str| format!(r#"{{"id": "{id}", "{key}": $v}}"#);
        parameters.push(Parameter::options(MODULE, format!("{path}/mode"), format!("{label} · MODE"), &["log", "cross", "v"]).read(ADDRESS, format!("{pointer}/mode")).write(ADDRESS, body("mode")));
        parameters.push(Parameter::boolean(MODULE, format!("{path}/manual"), format!("{label} · MANUAL")).read(ADDRESS, format!("{pointer}/manual")).write(ADDRESS, body("manual")));
        parameters.push(Parameter::number(MODULE, format!("{path}/input"), format!("{label} · INPUT"), 1.0, 2.0, "", 1.0).read(ADDRESS, format!("{pointer}/select")));
        parameters.push(Parameter::action(MODULE, format!("{path}/input/1"), format!("{label} · INPUT 1")).write(ADDRESS, format!(r#"{{"id": "{id}", "select": 1}}"#)).on_air());
        parameters.push(Parameter::action(MODULE, format!("{path}/input/2"), format!("{label} · INPUT 2")).write(ADDRESS, format!(r#"{{"id": "{id}", "select": 2}}"#)).on_air());
        parameters.push(Parameter::boolean(MODULE, format!("{path}/duck"), format!("{label} · DUCK")).read(ADDRESS, format!("{pointer}/duck")).write(ADDRESS, body("duck")).on_air());
        parameters.push(Parameter::number(MODULE, format!("{path}/time"), format!("{label} · FADE TIME"), crate::SHORTEST_TIME, crate::LONGEST_TIME, "s", 0.01).read(ADDRESS, format!("{pointer}/time_s")).write(ADDRESS, body("time_s")));
        parameters.push(Parameter::number(MODULE, format!("{path}/time_out"), format!("{label} · FADE TIME OUT (0: as FADE TIME)"), 0.0, crate::LONGEST_TIME, "s", 0.01).read(ADDRESS, format!("{pointer}/time_out_s")).write(ADDRESS, body("time_out_s")));
        parameters.push(Parameter::number(MODULE, format!("{path}/delay_in"), format!("{label} · DELAY IN"), 0.0, crate::LONGEST_DELAY, "s", 0.01).read(ADDRESS, format!("{pointer}/delay_in_s")).write(ADDRESS, body("delay_in_s")));
        parameters.push(Parameter::number(MODULE, format!("{path}/delay_out"), format!("{label} · DELAY OUT"), 0.0, crate::LONGEST_DELAY, "s", 0.01).read(ADDRESS, format!("{pointer}/delay_out_s")).write(ADDRESS, body("delay_out_s")));
        parameters.push(Parameter::number(MODULE, format!("{path}/release"), format!("{label} · RELEASE (0: never)"), 0.0, crate::LONGEST_RELEASE, "s", 0.1).read(ADDRESS, format!("{pointer}/release_s")).write(ADDRESS, body("release_s")));
        // REHEARSE is heard on the output, and is on only while it is held: no snapshot stores it (the Tap's scope.rs),
        // and the change log does not keep it (`without_undo`): an undo must never hold it again.
        parameters.push(Parameter::boolean(MODULE, format!("{path}/rehearse"), format!("{label} · REHEARSE")).read(ADDRESS, format!("{pointer}/rehearse")).write(ADDRESS, body("rehearse")).on_air().momentary().without_undo());
        parameters.push(Parameter::number(MODULE, format!("{path}/fader"), format!("{label} · FADER"), 0.0, 1.0, "", 0.01).read(ADDRESS, format!("{pointer}/fader")).write(ADDRESS, body("fader")).on_air());
        parameters.push(Parameter::number(MODULE, format!("{path}/fader1"), format!("{label} · FADER 1"), 0.0, crate::law::FADER_TOP, "", 0.01).read(ADDRESS, format!("{pointer}/faders/0")).write(ADDRESS, body("fader1")).on_air());
        parameters.push(Parameter::number(MODULE, format!("{path}/fader2"), format!("{label} · FADER 2"), 0.0, crate::law::FADER_TOP, "", 0.01).read(ADDRESS, format!("{pointer}/faders/1")).write(ADDRESS, body("fader2")).on_air());
        parameters.push(Parameter::text(MODULE, format!("{path}/in1"), format!("{label} · INPUT 1 SOURCE")).read(ADDRESS, format!("{pointer}/in1")).write(ADDRESS, body("in1")).on_air());
        parameters.push(Parameter::text(MODULE, format!("{path}/in2"), format!("{label} · INPUT 2 SOURCE")).read(ADDRESS, format!("{pointer}/in2")).write(ADDRESS, body("in2")).on_air());
        parameters.push(Parameter::text(MODULE, format!("{path}/duck_in"), format!("{label} · DUCKER SOURCE")).read(ADDRESS, format!("{pointer}/duck_in")).write(ADDRESS, body("duck_in")).on_air());
    }
    parameters
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_parameter_reads_a_value_and_its_body_parses() {
        // Make the POD16s in memory only. A POST would write pods.json over the file of the live Tap.
        for id in ["POD16", "POD16.2", "POD16.3", "POD16.4", "POD16.5"] {
            crate::pod(id).unwrap();
        }
        let status = crate::status();
        for parameter in super::parameters() {
            if let Some((_, pointer)) = &parameter.get {
                assert!(status.pointer(pointer).is_some(), "{} reads nothing at {pointer}", parameter.path);
            }
            let probe = match &parameter.kind {
                wbs_plugin::params::Kind::Enum(options) => serde_json::json!(options[0]),
                wbs_plugin::params::Kind::Text => serde_json::json!(""),
                _ => serde_json::json!(0),
            };
            if parameter.set.is_some() {
                parameter.body(&probe).unwrap_or_else(|error| panic!("{error}"));
            }
            // Only REHEARSE is of the moment: held, on air, and in no change log.
            let rehearse = parameter.path.ends_with("/rehearse");
            assert_eq!((parameter.momentary, parameter.without_undo), (rehearse, rehearse), "{}", parameter.path);
            assert!(!rehearse || parameter.on_air, "{} is heard on the output", parameter.path);
        }
    }

    /// A source set on INPUT 2 or the DUCKER joins the POD16's path; cleared it leaves it. Set in memory only: a POST
    /// would write pods.json and start a worker. Why: the SDP (Session Description Protocol) contract (host/tests/sdp_paths.rs): the path follows
    /// what is added to the fade and what is taken from it.
    #[test]
    fn the_path_follows_what_is_added_and_taken() {
        use wbs_plugin::path::Input;
        let id = "POD16.5";
        let output = crate::out_flow_id(id);
        let shared = crate::pod(id).unwrap();
        let set = |second_input: &str, key: &str| {
            let mut pod = wbs_rackio::lock(&shared);
            pod.inputs[1] = second_input.into();
            pod.key = key.into();
        };
        let (second, ducker) = (Input::Flow("wbs-path-test-pod-in2".into()), Input::Flow("wbs-path-test-pod-key".into()));
        assert!(super::hop("wbs-not-a-pod").is_none());
        set("", "");
        let before = super::hop(&output).unwrap();
        assert!(!before.inputs.contains(&second) && !before.inputs.contains(&ducker));
        set("wbs-path-test-pod-in2", "");
        let hop = super::hop(&output).unwrap();
        assert!(hop.inputs.contains(&second) && !hop.inputs.contains(&ducker), "INPUT 2 added: {:?}", hop.inputs);
        set("wbs-path-test-pod-in2", "wbs-path-test-pod-key");
        assert!(super::hop(&output).unwrap().inputs.contains(&ducker), "the DUCKER added");
        set("", "");
        assert_eq!(super::hop(&output).unwrap(), before, "both taken: the path as before");
    }
}

/// The POD16 AutoFaders, as they declare themselves (plugin/src/shape.rs): each one's output `wbs-pod-<id>`.
///
/// Why: each application that makes MXL flows declares its name, model and domain (the SDP contract).
static APP: wbs_plugin::shape::App = wbs_plugin::shape::App {
    name: "AUTOFADER",
    model: "POD16",
    domain: wbs_plugin::shape::Domain::Mixers,
    flows: &["wbs-pod-"],
};

#[cfg(test)]
mod shape_tests {
    /// Its flows are known by its application.
    #[test]
    fn it_declares_itself() {
        wbs_plugin::shape::declare(&super::APP);
        let application = wbs_plugin::shape::app_of(&crate::out_flow_id("POD16.1")).expect("a POD16's output");
        assert_eq!((application.name, application.domain), ("AUTOFADER", wbs_plugin::shape::Domain::Mixers));
    }
}

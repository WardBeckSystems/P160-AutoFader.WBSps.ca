// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The work around the inputs and the output of one POD16 that is not for its audio thread: the labels, the error text,
//! and the output flow that is made again. It runs on the opener thread (wbs_rackio opener.rs).
//!
//! Why a separate file: worker.rs is the audio loop, which opens no file and allocates nothing
//! (WardBeckSystems/WBSps.ca-Site-building-tools#64).

use crate::{out_flow_id, shown_name, Pod, Shared};
use std::sync::{Arc, Mutex};
use wbs_mxl::{engine, MxlFlow};
use wbs_rackio::opener::{Clerk, Tried};
use wbs_rackio::{lock, MAXIMUM_CHANNELS, RING_SECONDS};

/// The clerk of one POD16: what is wrong with INPUT 1, INPUT 2 and the DUCKER.
pub(crate) struct PodClerk {
    id: String,
    pod: Shared,
    problems: [String; 3],
}

impl PodClerk {
    /// Makes the clerk of POD16 `id`.
    pub(crate) fn new(id: &str, pod: &Shared) -> PodClerk {
        PodClerk { id: id.to_string(), pod: pod.clone(), problems: Default::default() }
    }

    /// Notes the label of an input that was opened, or gives what is wrong with it. One that is too wide is refused.
    fn settle_input(&self, entry: &mut Tried) -> String {
        let name = ["INPUT 1", "INPUT 2", "DUCKER"][entry.place];
        let Some(opened) = &entry.reader else { return format!("{name}: {} not found", entry.source) };
        let (channels, label) = (opened.channels(), opened.label());
        if !(1..=MAXIMUM_CHANNELS).contains(&channels) {
            entry.reader = None;
            return format!("{name}: {channels} channels (1 … {MAXIMUM_CHANNELS})");
        }
        let mut pod = lock(&self.pod);
        if source_of(&pod, entry.place) == &entry.source {
            if entry.place == 2 { pod.key_label = label } else { pod.labels[entry.place] = label }
        }
        String::new()
    }
}

/// Gives the flow id of an input (0: INPUT 1, 1: INPUT 2, 2: DUCKER).
fn source_of(pod: &Pod, place: usize) -> &String {
    if place == 2 { &pod.key } else { &pod.inputs[place] }
}

impl Clerk for PodClerk {
    /// Notes the labels and what is wrong, and makes the output that is due.
    fn settle(&mut self, tried: &mut [Tried]) {
        for entry in tried.iter_mut().filter(|entry| entry.is_new) {
            self.problems[entry.place] = self.settle_input(entry);
        }
        {
            let mut pod = lock(&self.pod);
            let rates = if pod.rates_differ { "INPUT 1 and INPUT 2 run at different rates" } else { "" };
            let problems = self.problems.iter().map(String::as_str).chain([rates]);
            pod.error = problems.filter(|problem| !problem.is_empty()).collect::<Vec<_>>().join("; ");
        }
        make_output(&self.id, &self.pod);
    }
}

/// Makes the output flow (again) when its width or its rate is not the one that the worker wants (`Pod::wanted`).
///
/// Why: each routing point is any number of channels, at any rate. No flow is made or closed under the lock of the POD16.
/// The worker writes the output under that lock, so it never writes one that was taken out here.
fn make_output(id: &str, pod: &Shared) {
    /// One at a time: a new worker of the POD16 has a new clerk, and the old one can still be at work.
    static MAKING: Mutex<()> = Mutex::new(());
    let _one = lock(&MAKING);
    let ((channels, rate), before) = {
        let mut pod = lock(pod);
        let Some(wanted) = pod.wanted.filter(|_| !pod.has_wanted_output()) else { return };
        (wanted, pod.output.take())
    };
    if let Some(flow) = before {
        wbs_mxl::unregister_flow(&flow.flow_id);
        flow.close();
    }
    let mxl_engine = engine();
    let flow = Arc::new(MxlFlow::new(&mxl_engine.shared_memory_base_folder(), &mxl_engine.domain_id(), &out_flow_id(id), &shown_name(id), rate, channels, rate as usize * RING_SECONDS, 256, "rack"));
    wbs_mxl::register_flow(flow.clone());
    wbs_log::information("pods", &format!("{id}: writing {} ({channels} ch, {rate} Hz)", flow.flow_id));
    let mut pod = lock(pod);
    (pod.channels, pod.rate) = (channels, rate);
    pod.output = Some(flow);
}

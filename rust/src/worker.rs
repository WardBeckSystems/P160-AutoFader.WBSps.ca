// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The audio worker of a POD16: reads INPUT 1, INPUT 2 and the DUCKER, mixes them on the fade law, and writes the
//! output flow.
//!
//! Why a separate file: the audio thread is one job, apart from the API and the saved state. Used by: lib.rs
//! (`start`), api.rs (`post`), store.rs (`restore`).

use crate::law::{advance, gain, FADER_S, KEY_DB, KEY_HOLD_S, TIME_MIN};
use crate::{out_flow_id, shown_name, Shared};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use wbs_mxl::{engine, MxlFlow};
use wbs_rackio::{lock, peaks, Reader, MAX_BLOCK, MAX_CHANNELS, RING_S};

/// Starts the worker of a POD16, and stops its old worker first.
///
/// Why: each POD16 transmits (user, 2026-12-04: "each of these P160 modules shall generate an out"). With no inputs,
/// its flow is two channels of silence at 48 kHz, so that the router and the receivers can patch it.
pub(crate) fn run(id: &str, p: &Shared) {
    let old = {
        let mut g = lock(p);
        g.error.clear();
        g.stop.take()
    };
    if let Some(stop) = old {
        stop.store(true, Ordering::Release);
    }
    let stop = Arc::new(AtomicBool::new(false));
    lock(p).stop = Some(stop.clone());
    let (id, p) = (id.to_string(), p.clone());
    std::thread::Builder::new().name(format!("pod-{id}")).spawn(move || worker(&id, &p, &stop)).ok();
}

/// Closes the output flow and clears the meters. Why: `open_out` makes a new flow when the width or the rate changes.
fn close_out(p: &Shared) {
    let out = {
        let mut g = lock(p);
        g.channels = 0;
        g.out_peak.clear();
        g.in_peak = Default::default();
        g.out.take()
    };
    if let Some(f) = out {
        wbs_mxl::unregister_flow(&f.flow_id);
        f.close();
    }
}

/// One input: its flow id, its reader, and the ring position read to.
struct In {
    src: String,
    r: Option<Reader>,
    cursor: usize,
}

impl In {
    /// Gives the samples ready to read (max. MAX_BLOCK; an input that falls behind skips forward). A lost flow closes
    /// the reader.
    ///
    /// Why: the worker reads only what each input has.
    fn avail(&mut self) -> usize {
        let Some(r) = &self.r else { return 0 };
        let Some(head) = r.head() else {
            self.r = None;
            return 0;
        };
        let len = r.len().max(1);
        let mut a = (head + len - self.cursor) % len;
        if a > MAX_BLOCK {
            self.cursor = (head + len - MAX_BLOCK) % len;
            a = MAX_BLOCK;
        }
        a
    }
    /// Reads `n` samples of each channel and moves the cursor on. Why: the worker mixes these blocks.
    fn take(&mut self, n: usize) -> Vec<Vec<f32>> {
        let Some(r) = &self.r else { return Vec::new() };
        let len = r.len().max(1);
        let c = r.read(self.cursor, n);
        self.cursor = (self.cursor + n) % len;
        c
    }
}

/// The loop of one POD16 until `stop`: opens the inputs (again each second while one is missing), follows the
/// DUCKER, moves the faders one sample at a time, mixes, and writes the output.
///
/// Why: the POD16 is a fader between two MXL flows. The first live input is the clock; with no input, the worker
/// writes silence at the rate of the flow, so that the output is always there.
fn worker(id: &str, p: &Shared, stop: &AtomicBool) {
    let (srcs, key) = { let g = lock(p); (g.inputs.clone(), g.key.clone()) };
    // INPUT 1, INPUT 2, then the key of the DUCKER (read for its level, never mixed as a program).
    let mut ins: Vec<In> = srcs.iter().chain(std::iter::once(&key)).map(|s| In { src: s.clone(), r: None, cursor: 0 }).collect();
    let mut tries = std::time::Instant::now() - Duration::from_secs(10);
    let mut quiet = std::time::Instant::now();
    while !stop.load(Ordering::Acquire) {
        // Open each missing input again, each second.
        if ins.iter().any(|i| !i.src.is_empty() && i.r.is_none()) && tries.elapsed() >= Duration::from_secs(1) {
            tries = std::time::Instant::now();
            let mut why = Vec::new();
            for (k, i) in ins.iter_mut().enumerate() {
                if i.src.is_empty() || i.r.is_some() {
                    continue;
                }
                let name = if k == 2 { "DUCKER".to_string() } else { format!("INPUT {}", k + 1) };
                match Reader::open(&i.src) {
                    Some(r) if (1..=MAX_CHANNELS).contains(&r.channels()) => {
                        i.cursor = r.head().unwrap_or(0);
                        let mut g = lock(p);
                        if k == 2 { g.key_label = r.label(); } else { g.labels[k] = r.label(); }
                        drop(g);
                        i.r = Some(r);
                    }
                    Some(r) => why.push(format!("{name}: {} channels (1 … {MAX_CHANNELS})", r.channels())),
                    None => why.push(format!("{name}: {} not found", i.src)),
                }
            }
            open_out(id, p, &ins[..2]);
            lock(p).error = why.join("; ");
        }
        // The clock is the first live input. The other input gives what it has; the rest is silence. The key is
        // never the clock.
        let lead = ins[..2].iter().position(|i| i.r.is_some());
        let Some(lead) = lead else {
            // Nothing comes in: write silence at the rate of the flow, so that the output is always there.
            if lock(p).out.is_none() {
                open_silent(id, p);
            }
            let (out, ch, rate) = { let g = lock(p); (g.out.clone(), g.channels.max(1), g.rate.max(1)) };
            let n = (rate as f64 * quiet.elapsed().as_secs_f64()) as usize;
            if n > 0 {
                quiet = std::time::Instant::now();
                if let Some(f) = out {
                    wbs_mxl::write_planar(&f, &vec![vec![0.0f64; n.min(MAX_BLOCK)]; ch]);
                }
                let mut g = lock(p);
                g.out_peak = vec![0.0; ch];
                g.in_peak = Default::default();
            }
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        quiet = std::time::Instant::now();
        let n = ins[lead].avail();
        if n == 0 {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        let blocks: Vec<Vec<Vec<f32>>> = ins
            .iter_mut()
            .enumerate()
            .map(|(k, i)| if k == lead { i.take(n) } else { let a = i.avail().min(n); i.take(a) })
            .collect();
        let (out, ch) = {
            let mut g = lock(p);
            let ch = g.channels.max(1);
            let rate = g.rate.max(1) as f64;
            // The interrupt: a signal holds the program down for KEY_HOLD_S.
            if let Some(kb) = blocks.get(2) {
                if ins[2].r.is_some() {
                    if !kb.is_empty() {
                        peaks(kb, &mut g.key_peak);
                    }
                    let lim = 10f32.powf(KEY_DB / 20.0);
                    let hot = kb.iter().any(|c| c.iter().any(|v| v.abs() > lim));
                    g.key_hold = if hot { KEY_HOLD_S * rate } else { (g.key_hold - n as f64).max(0.0) };
                } else {
                    g.key_hold = 0.0;
                }
                g.keyed = g.key_hold > 0.0;
            }
            let t = if g.fader.is_some() || g.hands.is_some() { FADER_S } else { g.time_s.max(TIME_MIN) };
            let (target, step, mode) = (g.target(), 1.0 / (t * rate), g.mode);
            let mut mix = vec![vec![0.0f64; n]; ch];
            // The gain of the program under the interrupt: down in CUT, back up in the fade time.
            let (low, down, up) = (gain(mode, 0.5), 1.0 / (TIME_MIN * rate), 1.0 / (g.time_s.max(TIME_MIN) * rate));
            let key_on = g.keyed;
            for i in 0..n {
                let kt = if key_on { low } else { 1.0 };
                g.key_g = if g.key_g > kt { (g.key_g - down).max(kt) } else { (g.key_g + up).min(kt) };
                let kg = g.key_g;
                // The faders move one sample towards their targets.
                let mut a = g.a;
                advance(mode, &mut a, target, step);
                g.a = a;
                let (g1, g2) = (gain(mode, a[0]) * kg, gain(mode, a[1]) * kg);
                for (k, gain) in [(0usize, g1), (1, g2)] {
                    if gain == 0.0 {
                        continue;
                    }
                    for (c, data) in blocks[k].iter().enumerate().take(ch) {
                        if let Some(v) = data.get(i) {
                            mix[c][i] += gain * *v as f64;
                        }
                    }
                }
                // The interrupt is added on top, at unity.
                if key_on || kg < 1.0 {
                    if let Some(kb) = blocks.get(2) {
                        for (c, data) in kb.iter().enumerate().take(ch) {
                            if let Some(v) = data.get(i) {
                                mix[c][i] += *v as f64;
                            }
                        }
                    }
                }
            }
            for (k, b) in blocks.iter().enumerate().take(2) {
                if !b.is_empty() {
                    peaks(b, &mut g.in_peak[k]);
                }
            }
            let f: Vec<Vec<f32>> = mix.iter().map(|c| c.iter().map(|v| *v as f32).collect()).collect();
            peaks(&f, &mut g.out_peak);
            (g.out.clone(), mix)
        };
        if let Some(f) = out {
            wbs_mxl::write_planar(&f, &ch);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Opens the output of a POD16 that receives nothing: two channels at 48 kHz. Why: the output is always there.
fn open_silent(id: &str, p: &Shared) {
    let e = engine();
    let f = Arc::new(MxlFlow::new(&e.shm_base_dir(), &e.domain_id(), &out_flow_id(id), &shown_name(id), 48000, 2, 48000 * RING_S, 256, "rack"));
    wbs_mxl::register_flow(f.clone());
    let mut g = lock(p);
    g.channels = 2;
    g.rate = 48000;
    g.out = Some(f);
}

/// Opens the output of a POD16: as many channels as the wider input, at the rate of the first live input. It keeps
/// the flow when the width and the rate do not change.
///
/// Why: each routing point is N channels; a narrower input goes on the first channels of the output.
fn open_out(id: &str, p: &Shared, ins: &[In]) {
    let live: Vec<&Reader> = ins.iter().filter_map(|i| i.r.as_ref()).collect();
    let Some(first) = live.first() else { return };
    let ch = live.iter().map(|r| r.channels()).max().unwrap_or(2);
    let rate = first.rate();
    if live.iter().any(|r| r.rate() != rate) {
        lock(p).error = "INPUT 1 and INPUT 2 run at different rates".into();
    }
    {
        let g = lock(p);
        if g.out.as_ref().is_some_and(|f| f.channel_count == ch && f.sample_rate == rate) {
            return;
        }
    }
    close_out(p);
    let e = engine();
    let label = shown_name(id);
    let f = Arc::new(MxlFlow::new(&e.shm_base_dir(), &e.domain_id(), &out_flow_id(id), &label, rate, ch, rate as usize * RING_S, 256, "rack"));
    wbs_mxl::register_flow(f.clone());
    wbs_log::info("pods", &format!("{id}: writing {} ({ch} ch, {rate} Hz)", f.flow_id));
    let mut g = lock(p);
    g.channels = ch;
    g.rate = rate;
    g.out = Some(f);
}

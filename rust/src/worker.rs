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
use std::time::{Duration, Instant};
use wbs_mxl::{engine, MxlFlow};
use wbs_rackio::lead::Lead;
use wbs_rackio::pace::{loud, loud64, Pace, MIXER_REST};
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
    /// Lets all but the newest `n` frames go. Why: what waited in an input while it was not the clock is old audio.
    fn keep(&mut self, n: usize) {
        if let Some((h, len)) = self.r.as_ref().and_then(|r| r.head().map(|h| (h, r.len().max(1)))) {
            self.cursor = (h + len - n.min(len)) % len;
        }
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

/// Gives the frames to mix now (0: wait): an input that gives frames in real time is the clock, else the wall clock
/// (wbs_rackio lead.rs).
///
/// Why: the first open input was the clock. When it was fed by the POD16's own output, the mixer waited for itself for good
/// (Ward-Beck-Audio-Tap#52).
fn frames(ins: &mut [In], lead: &mut Lead, now: Instant) -> usize {
    let avail: Vec<Option<usize>> = ins.iter_mut().map(|i| if i.r.is_some() { Some(i.avail()) } else { None }).collect();
    let was = lead.at();
    let n = lead.frames(&avail, MAX_BLOCK, now);
    if let Some(i) = lead.at().filter(|_| lead.at() != was) {
        ins[i].keep(n);
    }
    n
}

/// The loop of one POD16 until `stop`: opens the inputs (again each second while one is missing), follows the
/// DUCKER, moves the faders one sample at a time, mixes, and writes the output.
///
/// Why: the POD16 is a fader between two MXL flows. An input that runs in real time is the clock (`frames`); with no
/// input, the worker writes silence at the rate of the flow, so that the output is always there.
fn worker(id: &str, p: &Shared, stop: &AtomicBool) {
    let (srcs, key) = { let g = lock(p); (g.inputs.clone(), g.key.clone()) };
    // INPUT 1, INPUT 2, then the key of the DUCKER (read for its level, never mixed as a program).
    let mut ins: Vec<In> = srcs.iter().chain(std::iter::once(&key)).map(|s| In { src: s.clone(), r: None, cursor: 0 }).collect();
    let mut tries = Instant::now() - Duration::from_secs(10);
    let mut quiet = Instant::now();
    let (mut lead, mut lead_rate) = (Lead::new(48000, Instant::now()), 48000);
    // The pace: 2 ms (5 ms on the wall clock) while sound comes in or goes out, 20 ms once all was silent for 4 s
    // (Ward-Beck-Audio-Tap#38). Why: four POD16s fed by silent announcer mics took 4 % of one core on an idle Tap.
    let mut pace = Pace::new(Instant::now(), Duration::from_millis(2), MIXER_REST);
    while !stop.load(Ordering::Acquire) {
        // Open each missing input again, each second.
        if ins.iter().any(|i| !i.src.is_empty() && i.r.is_none()) && tries.elapsed() >= Duration::from_secs(1) {
            tries = Instant::now();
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
        // The clock is an input that runs in real time, else the wall clock. The other input gives what it has; the
        // rest is silence. The key is never the clock.
        if ins[..2].iter().all(|i| i.r.is_none()) {
            // Nothing comes in: write silence at the rate of the flow, so that the output is always there.
            if lock(p).out.is_none() {
                open_silent(id, p);
            }
            let (out, ch, rate) = { let g = lock(p); (g.out.clone(), g.channels.max(1), g.rate.max(1)) };
            let n = (rate as f64 * quiet.elapsed().as_secs_f64()) as usize;
            if n > 0 {
                // The part of a frame that is left stays in the clock: else the output slips 50 ms each 15 s or so.
                quiet = if n < MAX_BLOCK { quiet + Duration::from_secs_f64(n as f64 / rate as f64) } else { Instant::now() };
                if let Some(f) = out {
                    wbs_mxl::write_planar(&f, &vec![vec![0.0f64; n.min(MAX_BLOCK)]; ch]);
                }
                let mut g = lock(p);
                g.out_peak = vec![0.0; ch];
                g.in_peak = Default::default();
            }
            // Silence only: a pass each 20 ms keeps the output there (an input is looked for each second above).
            std::thread::sleep(MIXER_REST);
            continue;
        }
        quiet = Instant::now();
        let rate = lock(p).rate.max(1);
        if rate != lead_rate {
            (lead, lead_rate) = (Lead::new(rate, Instant::now()), rate);
        }
        let n = frames(&mut ins[..2], &mut lead, Instant::now());
        if n == 0 {
            std::thread::sleep(if pace.resting(Instant::now()) { MIXER_REST } else { Duration::from_millis(5) });
            continue;
        }
        let blocks: Vec<Vec<Vec<f32>>> = ins
            .iter_mut()
            .map(|i| { let a = i.avail().min(n); i.take(a) })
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
        // Sound in (the key too) or out keeps the short pace; a fader that moves too (its ramp must run smoothly).
        let moving = { let g = lock(p); g.a != g.target() || g.key_g < 1.0 };
        let heard = blocks.iter().any(|b| loud(b)) || loud64(&ch) || moving;
        if let Some(f) = out {
            wbs_mxl::write_planar(&f, &ch);
        }
        // On the wall clock (no input runs) a pass each 5 ms is enough; at rest one each 20 ms.
        let wait = pace.after(heard, Instant::now());
        std::thread::sleep(if wait == MIXER_REST || lead.at().is_some() { wait } else { Duration::from_millis(5) });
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The first input is fed by the output of the mixer itself: the output runs on, in real time, with and
    /// without another input (Ward-Beck-Audio-Tap#52).
    #[test]
    fn an_input_fed_by_its_own_output_does_not_stop_the_mixer() {
        let dir = std::env::temp_dir().join(format!("wbs-p160-loop-{}", std::process::id()));
        let flow = |id: &str| {
            let f = Arc::new(MxlFlow::new(&dir.to_string_lossy(), "dom", id, id, 48000, 1, 480_000, 256, "rack"));
            f.set_clock_locked(false);
            f.birth();
            f
        };
        let (out, src) = (flow("out"), flow("src"));
        let mut ins: Vec<In> = [&out, &src].iter().map(|f| In { src: f.flow_id.clone(), r: Some(Reader::Own((*f).clone())), cursor: 0 }).collect();
        let t0 = Instant::now();
        let mut lead = Lead::new(48000, t0);
        let mut all = 0;
        // 5 s in steps of 5 ms; the other input comes after the first second.
        for k in 1..=1000u64 {
            if k > 200 {
                wbs_mxl::write_planar(&src, &[vec![0.5; 240]]);
            }
            let n = frames(&mut ins, &mut lead, t0 + Duration::from_millis(5 * k));
            for i in ins.iter_mut() {
                let a = i.avail().min(n);
                i.cursor = (i.cursor + a) % 480_000;
            }
            if n > 0 {
                wbs_mxl::write_planar(&out, &[vec![0.0; n]]);
            }
            all += n;
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(all.abs_diff(5 * 48000) < 12_000, "{all} frames in 5 s");
    }
}

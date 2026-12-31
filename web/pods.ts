/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The client of the POD16s of the P160 rack. The Ward-Beck Audio Tap runs them (crate wbs-pods, /api/pods): two MXL
 * (Media eXchange Layer) receivers, the transition, and one MXL transmitter (wbs-pod-<id>) with as many channels as the wider input.
 *
 * The client polls ten times a second while the tab shows. A change shows at once and goes to the TAP. The next poll
 * gives the state of the TAP.
 *
 * Why a separate file: the POD16 face, the FADER face and the view share one state. Used by: index.ts, POD16.ts,
 * FADER.ts, kit.ts.
 */

import { ShownTimer } from '../../src/modules/visible-loop';
import { tapBase } from '../../src/core/tap-base';

/** The address of the TAP. */
const DAEMON = tapBase();

/** The fade mode: LOG FADE, CROSS FADE or V-FADE. */
export type Mode = 'log' | 'cross' | 'v';
/**
 * The Tap's names, on the wire, of the times of each direction (XTM #446), each in seconds: the time of the input that
 * falls (0: the same as `time_s`), the delay after an INPUT key before the new input rises and before the old one falls,
 * and the forced release (0: never). An older Tap gives none of them: the face then dims OUT and REHEARSE.
 */
export type TimeField = 'time_out_s' | 'delay_in_s' | 'delay_out_s' | 'release_s';
/** The Tap's name, on the wire, of the seconds until the forced release goes back to the other input (null: none waits). */
export type ReleaseCount = 'release_left_s';
/** One POD16 as GET /api/pods gives it. Why: the faces draw from it. */
/** The field names are the Tap's, on the wire: `time_s` the fade time in seconds, `gain_db` the gain of each input in
 *  decibels, `*_dbfs` the peaks in decibels full scale. */
export interface Pod extends Partial<Record<TimeField, number>>, Partial<Record<ReleaseCount, number | null>> {
  id: string;
  in1: string; in2: string; in1_label: string; in2_label: string;
  mode: Mode; manual: boolean; select: 1 | 2; duck: boolean; fader: number | null; time_s: number;
  /** REHEARSE is held: the output is on its way to the other input, or there (XTM (Ward-Beck XTM console) #446; an older Tap does not say it). */
  rehearse?: boolean;
  /** The two faders of the side module while a hand has them (INPUT 1, INPUT 2), or null. */
  hands?: [number, number] | null;
  /** The DUCKER: the interrupt flow (heard on top of the program; the program goes down while it talks), its label, whether it is active now, and its levels. */
  duck_in: string; duck_in_label: string; keyed: boolean; duck_in_dbfs: number[];
  /** The fader of each input, 0 … 1. */
  faders: [number, number];
  gain_db: [number, number];
  fading: boolean;
  channels: number; rate: number;
  out_flow: string | null; out_label: string | null;
  in1_dbfs: number[]; in2_dbfs: number[]; out_dbfs: number[];
  error: string;
}

/** Gives a POD16 before the TAP knows it: as the firmware starts (MANUAL, LOG FADE, INPUT 1). Why: the faces draw before the first answer. */
export const fresh = (id: string): Pod => ({
  id, in1: '', in2: '', in1_label: '', in2_label: '', mode: 'log', manual: true, select: 1, duck: false, fader: null, hands: null, time_s: 1,
  duck_in: '', duck_in_label: '', keyed: false, duck_in_dbfs: [],
  faders: [1, 0], gain_db: [0, -120], fading: false, channels: 0, rate: 0, out_flow: null, out_label: null,
  in1_dbfs: [], in2_dbfs: [], out_dbfs: [], error: '',
});

/** Tells if the Tap of this POD16 knows the times of each direction and REHEARSE (an older Tap gives no `time_out_s`). Why: the face dims what the Tap cannot do. */
export const hasTimes = (pod: Pod): boolean => typeof pod.time_out_s === 'number';
/** Gives the time of the input that falls, in seconds: its own, or the FADE TIME while it is "same" (0). Why: the pointer of OUT follows IN until it is turned. */
export const timeOut = (pod: Pod): number => pod.time_out_s || pod.time_s;

/** Gives the output flow id of a POD16 (out_flow_id in the TAP). Why: a receiver pick must leave out the POD16's own output. */
export const podFlowId = (id: string) => `wbs-pod-${id.toLowerCase().replace('.', '-')}`;

/** The poller and sender of /api/pods. Why: one client keeps one state for all the faces. */
class Pods {
  pods: Record<string, Pod> = {};
  online = false;
  /** Counts the answers of the TAP. A view draws its lamps and meters again only when this changed. */
  stamp = 0;
  private listeners = new Set<() => void>();
  private shape = '';
  /** Polls while a watched view shows. Nothing polls while no view shows ("lazy off screen"). */
  private timer = new ShownTimer(100, () => void this.poll());
  private busy = false;

  /** Adds a listener for a change of shape, and gives the function that removes it. */
  onChange(listener: () => void): () => void { this.listeners.add(listener); return () => this.listeners.delete(listener); }
  /** Calls each listener. */
  private emit(): void { this.listeners.forEach((listener) => listener()); }

  /** Polls while `element` (a view of the POD16s) shows. More than one view can watch. */
  watch(element: Element): void { this.timer.watch(element); }

  /** Gets /api/pods once. With no answer, the state goes offline. */
  private async poll(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      const answer = await (await fetch(`${DAEMON}/api/pods`, { cache: 'no-store' })).json();
      this.pods = answer.pods ?? {};
      this.online = true;
      this.stamp++;
    } catch {
      if (this.online) { this.online = false; this.stamp++; this.pods = {}; this.shape = ''; this.emit(); }
      return;
    } finally {
      this.busy = false;
    }
    // Draw again when more than the meters changed. The positions of the faders move the caps and the lamps, not the faces.
    const shape = JSON.stringify(Object.values(this.pods).map((pod) => [pod.id, pod.in1, pod.in2, pod.in1_label, pod.in2_label, pod.duck_in, pod.duck_in_label, pod.mode, pod.manual, pod.select, pod.duck, pod.time_s, pod.time_out_s, pod.channels, pod.out_label, pod.error]));
    if (shape !== this.shape) { this.shape = shape; this.emit(); }
  }

  /** Gives the POD16 with `id`, or a fresh one. */
  of(id: string): Pod { return this.pods[id] ?? fresh(id); }

  /** Sends a change and shows it at once. Gives null, or the reason when it cannot send. Why: each key, knob and pick of the faces goes through here. */
  set(id: string, change: Partial<Record<'in1' | 'in2' | 'duck_in' | 'mode' | 'manual' | 'select' | 'duck' | 'fader' | 'fader1' | 'fader2' | 'time_s' | 'rehearse' | TimeField, unknown>>): string | null {
    if (!this.online) return 'no TAP';
    const pod = (this.pods[id] ??= fresh(id));
    Object.assign(pod, change);
    if ('select' in change || 'duck' in change) { pod.fader = null; pod.hands = null; }
    for (const [fader, key] of (['fader1', 'fader2'] as const).entries()) {
      const position = change[key];
      if (typeof position !== 'number') continue;
      const hands: [number, number] = pod.hands ? [...pod.hands] : [...pod.faders];
      hands[fader] = position;
      pod.hands = hands;
    }
    this.stamp++; // Show it at once.
    void fetch(`${DAEMON}/api/pods`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ id, ...change }) })
      .then(async (response) => { if (response.ok) { this.pods[id] = await response.json(); this.stamp++; } })
      .catch(() => {})
      .finally(() => { this.shape = ''; void this.poll(); });
    return null;
  }
}

/** The one client of the P160 rack. Why: all faces share it. */
export const pods = new Pods();

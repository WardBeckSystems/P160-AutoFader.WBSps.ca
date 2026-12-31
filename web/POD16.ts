/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The face of the POD16 AutoFader in the P160 rack (user, 2026-12-07: "this should be called AutoFader"; the stereo
 * audio fader of 1998|31, firmware POD16V101): MANUAL, LOG / CROSS / V, FADE TIME (IN and OUT), DUCK, INPUT 1 / 2.
 * REHEARSE and the count of the forced release are in the drawer of the bottom screw (XTM (Ward-Beck XTM console) #446).
 *
 * Why a separate file: each module face has its own file. Used by: index.ts.
 */

import { panelHtml, receiverScrew, receiverSlotOpen, type Panel, type PanelKnob } from '../../src/modules/insert-rack';
import { pods, hasTimes, timeOut, type Mode, type Pod } from './pods';
import { receiverPick } from './kit';
import { escapeMarkup } from '../../src/core/escape-markup';

/** The modes in the order of the keys. Why: the panel keys send their index. */
export const MODES: Mode[] = ['log', 'cross', 'v'];
/** Gives a fade time as the knobs say it: CUT, milliseconds below a second, else seconds. */
const timeText = (seconds: number) => (seconds <= 0.011 ? 'CUT' : seconds < 1 ? `${Math.round(seconds * 1000)} ms` : `${seconds.toFixed(2)} s`);
/** What the two time knobs share: CUT (10 milliseconds) … 10 seconds on a logarithmic travel (user, 2026-12-13: "should go all the way to 10 seconds"). */
const TIME_KNOB: Omit<PanelKnob, 'key' | 'label' | 'at'> = { kind: 'knob', diameter: 8, minimum: 0.01, maximum: 10, log: true, step: 0.01, unit: 's', small: true, scale: [[0.01, 'CUT'], [0.1, '.1'], [1, '1'], [10, '10']], fmt: timeText };
/** The FADE TIME knob IN: the time of the input that rises, and of both while OUT is "same". Why: index.ts turns it and shows its value. */
export const FADE_TIME: PanelKnob = { ...TIME_KNOB, key: 'time_s', label: 'FADE TIME', at: [10.6, 46.5] };
/** The FADE TIME knob OUT: the time of the input that falls. Its pointer follows IN until it is turned; Control + click makes it "same" again (XTM #446). */
export const FADE_OUT: PanelKnob = { ...FADE_TIME, key: 'time_out_s', label: 'FADE TIME OUT', at: [30, 46.5] };
/** The two time knobs by the field that each sets. Why: index.ts finds the knob under the hand by its key. */
export const TIME_KNOBS: Record<string, PanelKnob> = { time_s: FADE_TIME, time_out_s: FADE_OUT };
/** Gives the seconds that the knob of field `key` points at. */
export const knobSeconds = (pod: Pod, key: string): number => (key === 'time_out_s' ? timeOut(pod) : pod.time_s);
/** Gives the title of the knob of field `key`: its name and its time; OUT says when it is the same as IN. */
export const knobTitle = (pod: Pod, key: string): string => (key === 'time_out_s'
  ? (hasTimes(pod) ? `FADE TIME OUT ${pod.time_out_s ? timeText(pod.time_out_s) : `same as IN (${timeText(pod.time_s)})`}: the input that falls. Ctrl + click: same as IN` : 'FADE TIME OUT: this Audio Tap has one fade time (update the Tap)')
  : `FADE TIME${hasTimes(pod) ? ' IN' : ''} ${timeText(pod.time_s)}${hasTimes(pod) ? ': the input that rises' : ''}`);

/**
 * Makes one row: a key, its legend and its lamp (on = in).
 *
 * The face of the POD16 stands upright in a 3U module. The POD16 is a 1.6 inch high panel: its keys, lamps and
 * trim go left to right there, and top to bottom here. Why: the keys copy the keys of the POD16.
 */
const keyRow = (key: string, label: string, height: number, colour: 'red' | 'white' | 'black', lamp: string, value?: number, led: 'red' | 'amber' = 'red', diameter = 8): Panel['items'] => [
  { kind: 'push', key, label, at: [9, height], diameter: diameter, colour, value },
  { kind: 'text', at: [22, height], text: label, size: 2.3 },
  { kind: 'led', label, at: [34, height], colour: led, meter: lamp },
];
/**
 * The POD16 panel, top to bottom (user, 2026-12-13: "stack these on top, larger dots push everything down", "manual
 * should be TALK like a big button"): what INPUT 1 and INPUT 2 receive, one red screen each across the module; MANUAL,
 * one big key with its lamp; the transition keys; FADE TIME, IN and OUT; DUCK; the INPUT lamps and keys.
 */
const POD16_PANEL: Panel = {
  width: 40.64, top: 128, bottom: 4,
  items: [
    // INPUT 1 / 2: what each receives, on a red selector (user, 2026-12-06: "actually they should be red selectors"),
    // stacked at the top, the full width
    { kind: 'html', key: 'in1', at: [20.3, 121], width: 36 },
    { kind: 'html', key: 'in2', at: [20.3, 107.5], width: 36 },
    // MANUAL is a wink key, a switch (user, 2026-12-24: "this should be a switch like a wink")
    { kind: 'html', key: 'manual', at: [14, 91], width: 10 },
    { kind: 'text', at: [30, 91], text: 'MANUAL', size: 2.3 },
    { kind: 'text', at: [20.3, 81.5], text: 'TRANSITION', size: 2 },
    ...keyRow('mode', 'LOG', 75, 'black', 'log', 0, 'red', 7),
    ...keyRow('mode', 'CROSS', 67, 'black', 'cross', 1, 'red', 7),
    ...keyRow('mode', 'V', 59, 'black', 'v', 2, 'red', 7),
    // IN and OUT side by side where the one FADE TIME was, under that title
    FADE_TIME,
    FADE_OUT,
    { kind: 'text', at: [10.6, 38], text: 'IN', size: 2 },
    { kind: 'text', at: [30, 38], text: 'OUT', size: 2 },
    { kind: 'text', at: [20.3, 33.5], text: 'FADE TIME', size: 2.2 },
    ...keyRow('duck', 'DUCK', 25.5, 'white', 'duck', undefined, 'amber'),
    { kind: 'led', label: 'INPUT 1 up', at: [10, 18.5], colour: 'red', meter: 'in1' },
    { kind: 'led', label: 'INPUT 2 up', at: [30.6, 18.5], colour: 'red', meter: 'in2' },
    { kind: 'push', key: 'select', label: 'INPUT 1', at: [10, 9.5], diameter: 9, colour: 'red', value: 1 },
    { kind: 'push', key: 'select', label: 'INPUT 2', at: [30.6, 9.5], diameter: 9, colour: 'red', value: 2 },
  ],
};

/** Gives what the drawer says while a forced release counts: `BACK TO INPUT 1 IN 12 S`, else nothing. Why: index.ts paints it after each answer. */
export const releaseText = (pod: Pod): string => (typeof pod.release_left_s === 'number' ? `BACK TO INPUT ${pod.select === 2 ? 1 : 2} IN ${Math.ceil(pod.release_left_s)} S` : '');
/** Tells if REHEARSE can be held: the Tap answers and knows it, and MANUAL is on (the Tap refuses it with MANUAL off, as the INPUT keys). */
export const canRehearse = (pod: Pod): boolean => pods.online && hasTimes(pod) && pod.manual;
/** Gives the title of REHEARSE: what it does, or that this Audio Tap does not have it. */
const rehearseTitle = (pod: Pod): string => (hasTimes(pod) || !pods.online
  ? 'REHEARSE: hold it to hear the fade to the other input on the output, with its delays and times; let go to come back (MANUAL on)'
  : 'REHEARSE: this Audio Tap does not have it (update the Tap)');

/** Draws one POD16: a slot with its two receivers and its output below it. Why: index.ts draws five. */
export function pod16Html(id: string): string {
  const state = pods.of(id);
  const dim = pods.online ? '' : ' wbs-dim';
  const number = (id.split('.')[1] ?? '');
  const pick = (field: 'in1' | 'in2') => receiverPick(id, state, field);
  const values = { mode: MODES.indexOf(state.mode), select: state.select, duck: state.duck, time_s: state.time_s, time_out_s: timeOut(state) };
  // The receivers are hidden in the bottom screw of the module, as on the insert racks (src/modules/insert-rack.ts).
  // REHEARSE and the line of the forced release are in that drawer too. REHEARSE is a key that is held: while it is
  // down, the output really fades to the other input; let go, it comes back (index.ts sends both).
  const said = state.error || [state.in1_label, state.in2_label].filter(Boolean).join(' · ') || (pods.online ? 'receiving nothing' : 'needs the Ward-Beck Audio Tap');
  const manual = `<button type="button" class="mf-wink p160-manual${pods.online && state.manual ? ' lit' : ''}" data-ir-mod="${id}" data-ir-key="manual" aria-label="MANUAL" aria-pressed="${escapeMarkup(state.manual)}" title="MANUAL: the INPUT keys, DUCK and a fader's ghost act"${pods.online ? '' : ' disabled'}><span class="mf-lens"></span></button>`;
  const pod = `<div class="ir-slot p160-slot${receiverSlotOpen(id)}" data-rack-units="1">
    <div class="wbs-mod-grp ir-rx p160-rx" data-title="RECEIVERS">
      <div class="ir-tx${state.error ? ' ir-tx-err' : ''}" title="${escapeMarkup(state.error || (state.out_flow ? `transmits ${state.out_flow}` : ''))}">${escapeMarkup(state.error || state.out_label || '')}</div>
      <button type="button" class="wbs-key p160-rehearse${state.rehearse ? ' active' : ''}" data-pod-rehearse="${escapeMarkup(id)}" aria-pressed="${!!state.rehearse}" aria-label="${escapeMarkup(`${id} REHEARSE: hold`)}" title="${escapeMarkup(rehearseTitle(state))}"${canRehearse(state) ? '' : ' disabled'}>REHEARSE</button>
      <div class="ir-tx ir-tx-note p160-release" data-pod-release="${escapeMarkup(id)}" aria-live="polite">${escapeMarkup(releaseText(state))}</div>
    </div>${receiverScrew(id, said, !!state.error)}
    <section class="wbs-mod ir-mod p160-mod" data-pod="${id}" aria-label="${escapeMarkup(`AutoFader${number ? ` #${number}` : ''}`)}" title="AutoFader (the POD16 of 1998|31)">
      <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>POD16</span></div>
      <div class="wbs-mod-does">Stereo Fader</div>
      <div class="wbs-mod-grp ir-panel-grp${dim}">${panelHtml({ id }, POD16_PANEL, values, { in1: pick('in1'), in2: pick('in2'), manual })}</div>
    </section></div>`;
  return pod;
}

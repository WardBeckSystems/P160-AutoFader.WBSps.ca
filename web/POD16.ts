/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The face of the POD16 AutoFader in the P160 rack (user, 2026-12-07: "this should be called AutoFader"; the stereo
 * audio fader of 1998|31, firmware POD16V101): MANUAL, LOG / CROSS / V, FADE TIME, DUCK, INPUT 1 / 2.
 *
 * Why a separate file: each module face has its own file. Used by: index.ts.
 */

import { panelHtml, rxScrew, rxSlotOpen, type Panel, type PanelKnob } from '../../src/modules/insert-rack';
import { pods, type Mode } from './pods';
import { esc, rxPick } from './kit';

/** The modes in the order of the keys. Why: the panel keys send their index. */
export const MODES: Mode[] = ['log', 'cross', 'v'];
/** The FADE TIME knob: CUT (10 ms) … 10 s on a log travel (user, 2026-12-13: "should go all the way to 10 seconds"). Why: index.ts turns it and shows its value. */
export const FADE_TIME: PanelKnob = {
  kind: 'knob', key: 'time_s', label: 'FADE TIME', at: [20.3, 45.5], d: 11, min: 0.01, max: 10, log: true, step: 0.01, unit: 's',
  scale: [[0.01, 'CUT'], [0.1, '.1'], [1, '1'], [10, '10SEC']], fmt: (v) => (v <= 0.011 ? 'CUT' : v < 1 ? `${Math.round(v * 1000)} ms` : `${v.toFixed(2)} s`),
};

/**
 * Makes one row: a key, its legend and its lamp (on = in).
 *
 * The face of the POD16 stands upright in a 3U module. The POD16 is a 1.6 in high POD panel: its keys, lamps and
 * trim go left to right there, and top to bottom here. Why: the keys copy the keys of the POD16.
 */
const keyRow = (key: string, label: string, y: number, colour: 'red' | 'white' | 'black', lamp: string, value?: number, led: 'red' | 'amber' = 'red', d = 8): Panel['items'] => [
  { kind: 'push', key, label, at: [9, y], d, colour, value },
  { kind: 'text', at: [22, y], s: label, size: 2.3 },
  { kind: 'led', label, at: [34, y], colour: led, meter: lamp },
];
/**
 * The POD16 panel, top to bottom (user, 2026-12-13: "stack these on top, larger dots push everything down", "manual
 * should be TALK like a big button"): what INPUT 1 and INPUT 2 receive, one red screen each across the module; MANUAL,
 * one big key with its lamp; the transition keys; FADE TIME; DUCK; the INPUT lamps and keys.
 */
const POD16_PANEL: Panel = {
  w: 40.64, top: 128, bottom: 4,
  items: [
    // INPUT 1 / 2: what each receives, on a red selector (user, 2026-12-06: "actually they should be red selectors"),
    // stacked at the top, the full width
    { kind: 'html', key: 'in1', at: [20.3, 121], w: 36 },
    { kind: 'html', key: 'in2', at: [20.3, 107.5], w: 36 },
    { kind: 'push', key: 'manual', label: 'MANUAL', at: [14, 91], d: 13, colour: 'white' },
    { kind: 'led', label: 'MANUAL', at: [32, 94], colour: 'red', meter: 'manual' },
    { kind: 'text', at: [32, 87.5], s: 'MANUAL', size: 2.3 },
    { kind: 'text', at: [20.3, 81.5], s: 'TRANSITION', size: 2 },
    ...keyRow('mode', 'LOG', 75, 'black', 'log', 0, 'red', 7),
    ...keyRow('mode', 'CROSS', 67, 'black', 'cross', 1, 'red', 7),
    ...keyRow('mode', 'V', 59, 'black', 'v', 2, 'red', 7),
    FADE_TIME,
    { kind: 'text', at: [20.3, 33.5], s: 'FADE TIME', size: 2.2 },
    ...keyRow('duck', 'DUCK', 25.5, 'white', 'duck', undefined, 'amber'),
    { kind: 'led', label: 'INPUT 1 up', at: [10, 18.5], colour: 'red', meter: 'in1' },
    { kind: 'led', label: 'INPUT 2 up', at: [30.6, 18.5], colour: 'red', meter: 'in2' },
    { kind: 'push', key: 'select', label: 'INPUT 1', at: [10, 9.5], d: 9, colour: 'red', value: 1 },
    { kind: 'push', key: 'select', label: 'INPUT 2', at: [30.6, 9.5], d: 9, colour: 'red', value: 2 },
  ],
};

/** Draws one POD16: a slot with its two receivers and its output below it. Why: index.ts draws five. */
export function pod16Html(id: string): string {
  const p = pods.of(id);
  const dim = pods.online ? '' : ' wbs-dim';
  const n = (id.split('.')[1] ?? '');
  const pick = (k: 'in1' | 'in2') => rxPick(id, p, k);
  const s = { manual: p.manual, mode: MODES.indexOf(p.mode), select: p.select, duck: p.duck, time_s: p.time_s };
  // The receivers are hidden in the bottom screw of the module, as on the insert racks (src/modules/insert-rack.ts).
  const said = p.error || [p.in1_label, p.in2_label].filter(Boolean).join(' · ') || (pods.online ? 'receiving nothing' : 'needs the Ward-Beck Audio Tap');
  const pod = `<div class="ir-slot p160-slot${rxSlotOpen(id)}" data-rack-units="1">
    <div class="wbs-mod-grp ir-rx p160-rx" data-title="RECEIVERS">
      <div class="ir-tx${p.error ? ' ir-tx-err' : ''}" title="${esc(p.error || (p.out_flow ? `transmits ${p.out_flow}` : ''))}">${esc(p.error || p.out_label || '')}</div>
    </div>${rxScrew(id, said, !!p.error)}
    <section class="wbs-mod ir-mod p160-mod" data-pod="${id}" aria-label="${esc(`AutoFader${n ? ` #${n}` : ''}`)}" title="AutoFader (the POD16 of 1998|31)">
      <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>POD16</span></div>
      <div class="wbs-mod-does">Stereo Fader</div>
      <div class="wbs-mod-grp ir-panel-grp${dim}">${panelHtml({ id }, POD16_PANEL, s, { in1: pick('in1'), in2: pick('in2') })}</div>
    </section></div>`;
  return pod;
}

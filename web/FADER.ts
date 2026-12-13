/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The face of the FADER in the P160 rack, the side module of the POD16: two faders, INPUT 1 then INPUT 2, each off at
 * the bottom and unity at the top (user, 2026-12-13: "these need two faders... one then the other"). The DUCKER and
 * the bars are below it.
 *
 * Why a separate file: each module face has its own file. Used by: index.ts.
 */

import { rxScrew, rxSlotOpen } from '../../src/modules/insert-rack';
import { maskingTape, tapeStore } from '../../src/modules/masking-tape';
import { PG_CAP } from '../../src/modules/pg-fader';
import { pods, type Pod } from './pods';
import { esc, rxPick } from './kit';

/** The channel names of the common layouts. Why: the bars show a name for each channel. */
const LAYOUTS: Record<number, string[]> = { 2: ['L', 'R'], 6: ['L', 'R', 'C', 'LFE', 'Ls', 'Rs'], 8: ['L', 'R', 'C', 'LFE', 'Ls', 'Rs', 'Lrs', 'Rrs'] };
/** Gives the name of channel `c` of `n` channels, or its number. */
const chName = (c: number, n: number) => LAYOUTS[n]?.[c] ?? `${c + 1}`;

/** Gives the position of the cap of fader `k` (0: INPUT 1, 1: INPUT 2): the hand, or the fader of that input in the POD16. Why: the caps follow the fade. */
export const capOf = (p: Pod, k: 0 | 1) => p.hands?.[k] ?? p.faders[k];

/**
 * The scale of a fader: a tick at each tenth on the two sides of the slot, longer at the ends and at the middle. The
 * slot and the cap are those of the M470F (src/modules/pg-fader.ts). Its input number is below it.
 * Why: user, 2026-12-07: "these faders should be the same".
 */
const FADER_TICKS = `<span class="p160-ticks" aria-hidden="true">${Array.from({ length: 11 }, (_, i) => `<i style="--at:${i / 10}"${i % 5 ? '' : ' class="p160-tick-long"'}></i>`).join('')}</span>`;

/**
 * The scribble strips, by POD16, kept in this browser. With no name, a strip shows the number of the POD16. A click
 * writes, colours or draws on it (index.ts, src/modules/masking-tape.ts of the XTM).
 * Why: user, 2026-12-06: "POD 16 needs a yellow name at the bottom like a scribble strip"; 2026-12-07: "randomly torn
 * piece of MASKING TAPE".
 */
export const tapes = tapeStore('xtm.p160');
/** Gives the text of a strip with no name: the number of the POD16. */
export const tapeDefault = (id: string) => id.split('.')[1] ?? '1';

/** Draws the fader of one POD16: a slot with the DUCKER and the bars below it. Why: index.ts draws one next to each POD16. */
export function faderHtml(id: string): string {
  const p = pods.of(id);
  const live = pods.online && !!(p.in1 || p.in2);
  const dim = pods.online ? '' : ' wbs-dim';
  const n = (id.split('.')[1] ?? '');
  const pick = (k: 'duck_in') => rxPick(id, p, k);
  const chans = p.channels || 2;
  const bars = (io: string) => `<div class="ir-mon-row" data-io="${io}">${Array.from({ length: chans }, (_, c) => `<i title="${esc(chName(c, chans))}"></i>`).join('')}</div>`;
  const fader = `<div class="ir-slot p160-slot${rxSlotOpen(`${id}.duck`)}" data-rack-units="1">${rxScrew(`${id}.duck`, `DUCKER ${p.duck_in_label || 'nothing'}`)}
    <div class="wbs-mod-grp ir-rx p160-rx p160-duck-rx${p.keyed ? ' p160-keyed' : ''}" data-pod-key="${id}">${pick('duck_in')}<div class="ir-mon p160-mon${live ? '' : ' wbs-dim'}" data-pod-mon="${id}" title="INPUT 1, INPUT 2, OUTPUT: a bar per channel">${bars('in1')}${bars('in2')}${bars('out')}</div></div>
    <section class="wbs-mod ir-mod p160-mod p160-fader-mod" data-pod-fader="${id}" aria-label="${esc(`POD16${n ? ` #${n}` : ''} fader`)}">
      <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>POD16</span></div>
      <div class="wbs-mod-does">Fader</div>
      <div class="wbs-mod-grp p160-fader-grp${dim}">
        ${([0, 1] as const).map((k) => `<div class="p160-fader-col"><div class="pgf p160-pg" style="--pos:${capOf(p, k).toFixed(3)}">${FADER_TICKS}<i class="pgf-slot" aria-hidden="true"></i>${PG_CAP}
          <input type="range" class="pgf-range" data-pod-fader-in="${id}" data-pod-fader-k="${k}" min="0" max="1" step="0.001" value="${capOf(p, k).toFixed(3)}" aria-label="${esc(`${id} fader ${k + 1}: INPUT ${k + 1}, off at the bottom, unity at the top`)}" title="INPUT ${k + 1}: off at the bottom, unity at the top (double-click: back to the POD16's keys)"${pods.online ? '' : ' disabled'}></div><b class="p160-fader-no" aria-hidden="true">${k + 1}</b></div>`).join('')}
      </div>
      ${maskingTape(tapes, id, tapeDefault(id), { cls: 'p160-tape' })}
    </section></div>`;
  return fader;
}

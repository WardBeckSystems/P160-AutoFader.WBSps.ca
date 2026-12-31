/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The face of the FADER in the P160 rack, the side module of the POD16: two faders, INPUT 1 then INPUT 2, each off at
 * the bottom and unity at the −15 mark (user, 2026-12-13: "these need two faders... one then the other"). The DUCKER and
 * the bars are below it.
 *
 * Why a separate file: each module face has its own file. Used by: index.ts.
 */

import { receiverScrew, receiverSlotOpen } from '../../src/modules/insert-rack';
import { maskingTape, tapeStore } from '../../src/modules/masking-tape';
import { PG_CAP, PG_UNITY } from '../../src/modules/pg-fader';
import { pods, type Pod } from './pods';
import { receiverPick } from './kit';
import { escapeMarkup } from '../../src/core/escape-markup';

/** The channel names of the common layouts. Why: the bars show a name for each channel. */
const LAYOUTS: Record<number, string[]> = { 2: ['L', 'R'], 6: ['L', 'R', 'C', 'LFE', 'Ls', 'Rs'], 8: ['L', 'R', 'C', 'LFE', 'Ls', 'Rs', 'Lrs', 'Rrs'] };
/** Gives the name of channel `channel` of `count` channels, or its number. */
const channelName = (channel: number, count: number) => LAYOUTS[count]?.[channel] ?? `${channel + 1}`;

/** Gives the position of the cap of fader `fader` (0: INPUT 1, 1: INPUT 2): the hand, or the fader of that input in the POD16. Why: the caps follow the fade. */
const faderOf = (pod: Pod, fader: 0 | 1) => pod.hands?.[fader] ?? pod.faders[fader];
/** The top of a fader as the TAP has it: 1 is unity, then 15 decibels at 48.1 decibels for 1 (rust/src/law.rs FADER_TOP). */
const FADER_TOP = 1 + 15 / 48.1;
/** Gives the place of the cap (0 … 1) for a fader of the TAP (0 off, 1 unity … FADER_TOP). Why: unity is the −15 mark of
 *  the P&G fader (user, 2026-12-16: "across all things 0 is the top and -15 is unity and the starting point"). */
const positionOf = (fader: number) => (fader <= 1 ? fader * PG_UNITY : PG_UNITY + ((fader - 1) / (FADER_TOP - 1)) * (1 - PG_UNITY));
/** Gives the fader of the TAP for the place of the cap: the reverse of `positionOf`. Why: a drag sends it. */
export const faderAt = (position: number) => +(position <= PG_UNITY ? position / PG_UNITY : 1 + ((position - PG_UNITY) / (1 - PG_UNITY)) * (FADER_TOP - 1)).toFixed(4);
/** Gives the place of the cap of fader `fader`. */
export const capOf = (pod: Pod, fader: 0 | 1) => positionOf(faderOf(pod, fader));

/**
 * The scale of a fader: a tick at each tenth on the two sides of the slot, longer at the ends and at unity. The
 * slot and the cap are those of the M470F (src/modules/pg-fader.ts). Its input number is below it.
 * Why: user, 2026-12-07: "these faders should be the same".
 */
const FADER_TICKS = `<span class="p160-ticks" aria-hidden="true">${[0, 0.1, 0.2, 0.3, 0.4, 0.5, PG_UNITY, 0.7, 0.8, 0.9, 1].map((at) => `<i style="--at:${at}"${at === 0 || at === 1 || at === PG_UNITY ? ' class="p160-tick-long"' : ''}></i>`).join('')}</span>`;

/**
 * The scribble strips, by POD16, kept in this browser. With no name, a strip shows the number of the POD16. A click
 * writes, colours or draws on it (index.ts, src/modules/masking-tape.ts of the XTM (Ward-Beck XTM console)).
 * Why: user, 2026-12-06, of the POD (Ward-Beck POD panel) 16: "POD 16 needs a yellow name at the bottom like a
 * scribble strip"; 2026-12-07: "randomly torn piece of MASKING TAPE".
 */
export const tapes = tapeStore('xtm.p160');
/** Gives the text of a strip with no name: the number of the POD16. */
export const tapeDefault = (id: string) => id.split('.')[1] ?? '1';

/** Draws the fader of one POD16: a slot with the DUCKER and the bars below it. Why: index.ts draws one next to each POD16. */
export function faderHtml(id: string): string {
  const pod = pods.of(id);
  const live = pods.online && !!(pod.in1 || pod.in2);
  const dim = pods.online ? '' : ' wbs-dim';
  const number = (id.split('.')[1] ?? '');
  const pick = (field: 'duck_in') => receiverPick(id, pod, field);
  const channels = pod.channels || 2;
  const bars = (io: string) => `<div class="ir-mon-row" data-io="${io}">${Array.from({ length: channels }, (_, channel) => `<i title="${escapeMarkup(channelName(channel, channels))}"></i>`).join('')}</div>`;
  const fader = `<div class="ir-slot p160-slot${receiverSlotOpen(`${id}.duck`)}" data-rack-units="1">${receiverScrew(`${id}.duck`, `DUCKER ${pod.duck_in_label || 'nothing'}`)}
    <div class="wbs-mod-grp ir-rx p160-rx p160-duck-rx${pod.keyed ? ' p160-keyed' : ''}" data-pod-key="${id}">${pick('duck_in')}<div class="ir-mon p160-mon${live ? '' : ' wbs-dim'}" data-pod-mon="${id}" title="INPUT 1, INPUT 2, OUTPUT: a bar per channel">${bars('in1')}${bars('in2')}${bars('out')}</div></div>
    <section class="wbs-mod ir-mod p160-mod p160-fader-mod" data-pod-fader="${id}" aria-label="${escapeMarkup(`POD16${number ? ` #${number}` : ''} fader`)}">
      <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>POD16</span></div>
      <div class="wbs-mod-does">Fader</div>
      <div class="wbs-mod-grp p160-fader-grp${dim}">
        ${([0, 1] as const).map((fader) => `<div class="p160-fader-col"><div class="pgf p160-pg" style="--pos:${capOf(pod, fader).toFixed(3)}">${FADER_TICKS}<i class="pgf-slot" aria-hidden="true"></i>${PG_CAP}<div class="pgf p160-ghost" aria-hidden="true" hidden>${PG_CAP}</div>
          <input type="range" class="pgf-range" data-detents="${positionOf(1).toFixed(3)}" data-pod-fader-in="${id}" data-pod-fader-k="${fader}" min="0" max="1" step="0.001" value="${capOf(pod, fader).toFixed(3)}" aria-label="${escapeMarkup(`${id} fader ${fader + 1}: INPUT ${fader + 1}, off at the bottom, unity at the −15 mark, 15 dB more at the top`)}" title="INPUT ${fader + 1}: off at the bottom, unity at the −15 mark (Ctrl + click: unity; double-click: back to the POD16's keys)"${pods.online ? '' : ' disabled'}></div><b class="p160-fader-no" aria-hidden="true">${fader + 1}</b></div>`).join('')}
      </div>
      ${maskingTape(tapes, id, tapeDefault(id), { className: 'p160-tape' })}
    </section></div>`;
  return fader;
}

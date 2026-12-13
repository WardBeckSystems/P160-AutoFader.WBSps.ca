/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The shared parts of the P160 rack: HTML escape, and the receiver pick that both modules hide below their bottom
 * screw.
 *
 * Why a separate file: POD16.ts and FADER.ts both draw receiver picks. Used by: POD16.ts, FADER.ts.
 */

import { racks } from '../../src/audio/engine/racks';
import { flowOptions } from '../../src/modules/flow-options';
import { pods, podFlowId, type Pod } from './pods';

/** Escapes text for HTML. */
export const esc = (v: unknown): string =>
  String(v ?? '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]!));

/** Draws the pick of one receiver: INPUT 1 and INPUT 2 (on the POD16) or DUCKER (on its fader). It lists each flow but the output of the POD16. Why: a POD16 must not take its own output. */
export const rxPick = (id: string, p: Pod, k: 'in1' | 'in2' | 'duck_in'): string => {
  const own = podFlowId(id);
  const cur = p[k], lbl = k === 'in1' ? p.in1_label : k === 'in2' ? p.in2_label : p.duck_in_label;
  const name = k === 'in1' ? 'INPUT 1' : k === 'in2' ? 'INPUT 2' : 'DUCKER';
  // The options of the flows are made once and shared by all picks. A closed pick holds only the picked flow (XTM#65).
  const { attr, opts } = flowOptions('p160', () => false, cur, { title: (x) => `${x.domain} · ${x.channels} ch · ${x.rate / 1000} kHz` }, own);
  const lost = cur && !racks.flows.some((x) => x.id === cur) ? `<option value="${esc(cur)}" selected>${esc(lbl || cur)}</option>` : '';
  return `<select class="ir-rx-pick"${attr} data-pod-rx="${id}" data-pod-in="${k}"${k === 'duck_in' ? '' : ' data-dm-cols="8" data-dm-rows="2"'} aria-label="${esc(`${id} ${name} receives`)}"${k === 'duck_in' ? ' title="DUCKER: an interrupt, heard over the program; while it talks the program goes half way down (back up in the FADE TIME)"' : ''}${pods.online ? '' : ' disabled title="Start the Ward-Beck Audio Tap: it runs the POD16s"'}><option value="">${pods.online ? `${name} —` : 'no TAP'}</option>${lost}${opts}</select>`;
};

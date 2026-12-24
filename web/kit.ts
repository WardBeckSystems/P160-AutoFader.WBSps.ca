/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The shared parts of the P160 rack: HTML (HyperText Markup Language) escape, and the receiver pick that both modules hide below their bottom
 * screw.
 *
 * Why a separate file: POD16.ts and FADER.ts both draw receiver picks. Used by: POD16.ts, FADER.ts.
 */

import { racks } from '../../src/audio/engine/racks';
import { flowOptions } from '../../src/modules/flow-options';
import { pods, podFlowId, type Pod } from './pods';

/** Escapes text for HTML. */
export const escapeHtml = (value: unknown): string =>
  String(value ?? '').replace(/[&<>"]/g, (character) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[character]!));

/** Draws the pick of one receiver: INPUT 1 and INPUT 2 (on the POD16) or DUCKER (on its fader). It lists each flow but the output of the POD16. Why: a POD16 must not take its own output. */
export const receiverPick = (id: string, pod: Pod, field: 'in1' | 'in2' | 'duck_in'): string => {
  const own = podFlowId(id);
  const current = pod[field], label = field === 'in1' ? pod.in1_label : field === 'in2' ? pod.in2_label : pod.duck_in_label;
  const name = field === 'in1' ? 'INPUT 1' : field === 'in2' ? 'INPUT 2' : 'DUCKER';
  // The options of the flows are made once and shared by all picks. A closed pick holds only the picked flow (the
  // XTM (Ward-Beck XTM console) issue #65).
  const { attribute: attributes, options: options } = flowOptions('p160', () => false, current, { title: (flow) => `${flow.domain} · ${flow.channels} ch · ${flow.rate / 1000} kHz` }, own);
  const lost = current && !racks.flows.some((flow) => flow.id === current) ? `<option value="${escapeHtml(current)}" selected>${escapeHtml(label || current)}</option>` : '';
  return `<select class="ir-rx-pick"${attributes} data-pod-rx="${id}" data-pod-in="${field}"${field === 'duck_in' ? '' : ' data-dm-cols="8" data-dm-rows="2"'} aria-label="${escapeHtml(`${id} ${name} receives`)}"${field === 'duck_in' ? ' title="DUCKER: an interrupt, heard over the program; while it talks the program goes half way down (back up in the FADE TIME)"' : ''}${pods.online ? '' : ' disabled title="Start the Ward-Beck Audio Tap: it runs the POD16s"'}><option value="">${pods.online ? `${name} —` : 'no TAP'}</option>${lost}${options}</select>`;
};

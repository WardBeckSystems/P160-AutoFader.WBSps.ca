/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The P160 rack: five Ward-Beck POD16 stereo audio faders (1998|31, firmware POD16V101), each with its fader next to
 * it. Ten modules, one rack.
 *
 *   POD16   MANUAL: the INPUT keys select (off: locked out). LOG FADE, CROSS FADE, V-FADE: the law of the
 *           transition. FADE TIME: CUT … 10SEC. DUCK: a half-way fade (user: "a Duck like a half way fade"): the
 *           other input up and the input on air half way down. INPUT 1 / INPUT 2: fade to that input. The lamps are
 *           as on the POD16: on = in. Below it: the two receivers (any MXL flow, 1 … 64 channels) and its output.
 *   FADER   Two faders, INPUT 1 then INPUT 2 (user, 2026-12-13: "these need two faders... one then the other"), off
 *           at the bottom, unity at the −15 mark, 15 dB more at the top, on the law of the POD16. The caps follow the fade of the POD16. A hand
 *           on either takes both. An INPUT key or DUCK gives them back.
 *
 * Each module has its own file (POD16.ts, FADER.ts). The parts that they share are in kit.ts. pods.ts is the client
 * of the TAP. The TAP does the audio (crate wbs-pods → /api/pods, flows wbs-pod-pod16 …). Without the TAP, the
 * modules are dim.
 *
 * Why: the user asked for it (user, 2026-12-04: "a new Rack Called P160 … POD16 … a stereo fader … the buttons and …
 * the time and the inputs and the cross fade button"; "a side module that is just a fader").
 *
 * Used by: src/app.ts (P160View, the AUTOFADER tab).
 */

import { patchRack } from '../../src/modules/rack-patch';
import { installKnobDefs, toT, fromT, rxScrewClick } from '../../src/modules/insert-rack';
import { knobDragT, wheelT } from '../../src/modules/knob-drag';
import { racks } from '../../src/audio/engine/racks';
import { shownFrames, putVar, drawWhenShown } from '../../src/modules/visible-loop';
import { registerApiHover, type ApiTarget } from '../../src/app/api-hover';
import { pods } from './pods';
import { MODES, FADE_TIME, pod16Html } from './POD16';
import { installPgDefs } from '../../src/modules/pg-fader';
import { capOf, faderAt, faderHtml, tapes } from './FADER';
import { editTape, tapeBusy } from '../../src/modules/masking-tape';

/** The ids of the five POD16s: POD16, POD16.2 … POD16.5. Why: the rack draws a POD16 and its fader for each. */
export const P160_IDS = [1, 2, 3, 4, 5].map((n) => (n === 1 ? 'POD16' : `POD16.${n}`));

/** Gives the height of a bar for a level in dBFS (−60 … 0 dBFS → 0 … 100 %). */
const barH = (db: number) => `${Math.max(0, Math.min(100, ((db + 60) / 60) * 100)).toFixed(0)}%`;

/** Draws one POD16 and its fader: two modules, each a slot with its receivers below it. */
const pairHtml = (id: string): string => pod16Html(id) + faderHtml(id);

/** The AUTOFADER (P160) view: draws the rack, handles the keys, knobs, faders and tapes, and paints the lamps and bars. Why: src/app.ts builds each footer view through one class with `build()`. */
export class P160View {
  private dragging = false;
  private held = new Set<string>();
  /** The answer count and the rack element of the last paint. Why: paint only when one of them changed. */
  private stamp = -1;
  private drawn: Element | null = null;
  constructor(private el: HTMLElement) {}

  /** Draws the rack and adds the listeners and the frame loop. Why: the view is lazy: it polls and draws only while it shows. */
  build(): this {
    installKnobDefs();
    const seen = this.el; // Lazy: poll and draw only while it shows.
    pods.onChange(() => this.render());
    pods.watch(seen);
    racks.onChange(drawWhenShown(seen, () => this.render())); // The flows that the receivers offer.
    racks.watch(seen);
    this.render();
    this.el.addEventListener('click', (e) => this.click(e));
    registerApiHover((el) => this.apiOf(el));
    this.el.addEventListener('change', (e) => {
      const t = (e.target as HTMLElement).closest<HTMLSelectElement>('select[data-pod-rx]');
      if (t) pods.set(t.dataset.podRx!, { [t.dataset.podIn!]: t.value });
    });
    this.el.addEventListener('input', (e) => {
      const t = (e.target as HTMLElement).closest<HTMLInputElement>('input[data-pod-fader-in]');
      if (!t) return;
      const id = t.dataset.podFaderIn!;
      this.held.add(id);
      t.closest<HTMLElement>('.pgf')?.style.setProperty('--pos', t.value);
      pods.set(id, { [t.dataset.podFaderK === '1' ? 'fader2' : 'fader1']: faderAt(+t.value) });
    });
    const letGo = (e: Event) => { const t = (e.target as HTMLElement).closest<HTMLInputElement>('input[data-pod-fader-in]'); if (t) this.held.delete(t.dataset.podFaderIn!); };
    this.el.addEventListener('pointerup', letGo);
    this.el.addEventListener('change', letGo);
    this.el.addEventListener('dblclick', (e) => {
      const t = (e.target as HTMLElement).closest<HTMLInputElement>('input[data-pod-fader-in]');
      // CTRL + click: this fader to unity (src/modules/ctrl-reset.ts). Double-click: back to the keys.
      if (t && (e as MouseEvent & { unity?: boolean }).unity) { pods.set(t.dataset.podFaderIn!, { [t.dataset.podFaderK === '1' ? 'fader2' : 'fader1']: 1 }); return; }
      if (t) { const id = t.dataset.podFaderIn!; pods.set(id, { select: pods.of(id).select }); }
    });
    this.el.addEventListener('pointerdown', (e) => this.drag(e));
    this.el.addEventListener('wheel', (e) => this.wheel(e), { passive: false });
    // Lazy: a frame loop only while it shows. It paints only when the TAP gave a new answer, or the rack was drawn again.
    shownFrames(seen, () => {
      if (pods.stamp === this.stamp && this.el.firstElementChild === this.drawn) return;
      this.stamp = pods.stamp;
      this.drawn = this.el.firstElementChild;
      this.paint();
    });
    return this;
  }

  /** Draws the rack again, but not while a tape, a knob or a fader is in use. */
  private render(): void {
    if (tapeBusy(this.el)) return;
    if (this.dragging || this.held.size) return; // The knob or fader in the hand keeps its element.
    installPgDefs();
    // Only the modules that changed are drawn again (src/modules/rack-patch.ts).
    patchRack(this.el, `<div class="wbs-bay ir-bay p160-bay">${P160_IDS.map(pairHtml).join('')}</div>`);
  }

  /** Gives the API call of a POD16 control, for the card that a resting pointer opens (src/app/api-hover.ts). */
  private apiOf(el: Element): ApiTarget | null {
    if (!this.el.contains(el)) return null;
    const h = el as HTMLElement;
    const id = h.dataset?.irMod ?? h.dataset?.podRx ?? h.dataset?.podFaderIn;
    if (!id || !id.startsWith('POD16')) return null;
    const p = pods.of(id);
    const n = id.split('.')[1];
    const module = `AutoFader${n ? ` #${n}` : ''}`;
    const does = 'Two MXL receivers into one transmitter (wbs-pod-…): LOG / CROSS / V-FADE, CUT … 10 s, DUCK, a DUCKER interrupt';
    const at = (key: string, value: unknown, shown: string, range: string, control: string): ApiTarget =>
      ({ module, does, control, value: shown, range, method: 'POST', path: '/api/pods', body: { id, [key]: value }, read: `/api/pods → pods["${id}"].${key}` });
    if (el.matches('select[data-pod-rx]')) {
      const k = h.dataset.podIn as 'in1' | 'in2' | 'duck_in';
      const name = k === 'in1' ? 'INPUT 1' : k === 'in2' ? 'INPUT 2' : 'DUCKER (interrupt)';
      const lbl = k === 'in1' ? p.in1_label : k === 'in2' ? p.in2_label : p.duck_in_label;
      return at(k, (el as HTMLSelectElement).value || '<flow id>', lbl || p[k] || 'nothing', 'any MXL flow: GET /api/racks/flows', name);
    }
    if (el.matches('input[data-pod-fader-in]')) {
      const k = h.dataset.podFaderK === '1' ? 1 : 0;
      return at(`fader${k + 1}`, +(+(el as HTMLInputElement).value).toFixed(3), p.hands ? p.hands[k].toFixed(3) : 'the POD16 has it', '0 (off) … 1 (unity) … 1.312 (+15 dB); null: back to the keys', `FADER ${k + 1}`);
    }
    const key = h.dataset.irKey;
    if (key === 'time_s') return at('time_s', +p.time_s.toFixed(3), FADE_TIME.fmt!(p.time_s), '0.01 … 10 s (log)', 'FADE TIME');
    if (key === 'manual') return at('manual', !p.manual, String(p.manual), 'true | false', 'MANUAL');
    if (key === 'mode') { const m = MODES[+(h.dataset.irVal ?? 0)]; return at('mode', m, p.mode, 'log | cross | v', `${m.toUpperCase()} FADE`); }
    if (key === 'duck') return at('duck', !p.duck, String(p.duck), 'true | false (MANUAL on)', 'DUCK');
    if (key === 'select') return at('select', +(h.dataset.irVal ?? 1), `INPUT ${p.select}`, '1 | 2 (MANUAL on)', `INPUT ${h.dataset.irVal ?? 1}`);
    return null;
  }

  /** Handles a click on a key: MANUAL, a mode, DUCK or an INPUT key (DUCK and INPUT only with MANUAL on). */
  private click(e: Event): void {
    if (rxScrewClick(e)) return;
    if (this.tape(e)) return;
    const t = (e.target as HTMLElement).closest<HTMLElement>('button[data-ir-mod]');
    if (!t) return;
    const id = t.dataset.irMod!, key = t.dataset.irKey!, p = pods.of(id);
    if (key === 'manual') pods.set(id, { manual: !p.manual });
    else if (key === 'mode') pods.set(id, { mode: MODES[+t.dataset.irVal!] });
    else if (key === 'duck') { if (p.manual) pods.set(id, { duck: !p.duck }); }
    else if (key === 'select') { if (p.manual) pods.set(id, { select: +t.dataset.irVal! }); }
    this.render();
  }

  /** Handles a click on the tape of a fader: opens it to write, colour or draw on it (src/modules/masking-tape.ts). */
  private tape(e: Event): boolean {
    const t = (e.target as HTMLElement).closest<HTMLElement>('.p160-tape[data-mtape]');
    if (!t) return false;
    e.preventDefault();
    e.stopPropagation();
    editTape(t, tapes, () => this.render(), 16);
    return true;
  }

  /** Turns the FADE TIME knob to place `t` (0 … 1), sends it and turns the knob at once. */
  private turn(knob: HTMLElement, t: number): void {
    const id = knob.dataset.irMod!;
    const v = fromT(FADE_TIME, Math.max(0, Math.min(1, t)));
    if (v === pods.of(id).time_s || pods.set(id, { time_s: v })) return;
    knob.querySelectorAll('.ir-rot').forEach((g) => g.setAttribute('transform', `rotate(${(-150 + 300 * toT(FADE_TIME, v)).toFixed(1)})`));
    knob.title = `FADE TIME ${FADE_TIME.fmt!(v)}`;
  }

  /** Turns FADE TIME by the drag law (src/modules/knob-drag.ts): up / down, 200 px for the full travel. */
  private drag(e: PointerEvent): void {
    const knob = (e.target as HTMLElement).closest<HTMLElement>('.ir-knob[data-ir-mod]');
    if (!knob || !pods.online) return;
    this.dragging = true;
    knobDragT(e, knob, FADE_TIME, toT(FADE_TIME, pods.of(knob.dataset.irMod!).time_s), (t) => this.turn(knob, t), () => { this.dragging = false; this.render(); });
  }

  /** Turns FADE TIME by the wheel: 1 % a notch. */
  private wheel(e: WheelEvent): void {
    const knob = (e.target as HTMLElement).closest<HTMLElement>('.ir-knob[data-ir-mod]');
    if (!knob || !pods.online) return;
    e.preventDefault();
    const d = wheelT(e, FADE_TIME);
    if (d) this.turn(knob, toT(FADE_TIME, pods.of(knob.dataset.irMod!).time_s) + d);
  }

  /** Paints the lamps, the caps of the faders (they follow the fade) and the bars. Why: the frame loop calls it after each new answer. */
  private paint(): void {
    this.el.querySelectorAll<HTMLElement>('[data-pod]').forEach((m) => {
      const p = pods.of(m.dataset.pod!);
      const on: Record<string, boolean> = {
        manual: p.manual, log: p.mode === 'log', cross: p.mode === 'cross', v: p.mode === 'v', duck: p.duck,
        in1: pods.online && p.faders[0] > 0.001, in2: pods.online && p.faders[1] > 0.001,
      };
      m.querySelectorAll<HTMLElement>('[data-ir-lamp]').forEach((l) => l.classList.toggle('lit', pods.online && !!on[l.dataset.irLamp!]));
      m.querySelectorAll<HTMLButtonElement>('button[data-ir-key="select"], button[data-ir-key="duck"]').forEach((b) => b.classList.toggle('p160-locked', !p.manual));
    });
    this.el.querySelectorAll<HTMLElement>('[data-pod-fader]').forEach((m) => {
      const id = m.dataset.podFader!;
      if (this.held.has(id)) return;
      m.querySelectorAll<HTMLInputElement>('input[data-pod-fader-k]').forEach((r) => {
        const c = capOf(pods.of(id), r.dataset.podFaderK === '1' ? 1 : 0).toFixed(3);
        const pg = r.closest<HTMLElement>('.pgf');
        if (pg && pg.style.getPropertyValue('--pos') !== c) { pg.style.setProperty('--pos', c); r.value = c; }
      });
    });
    // The DUCKER glows while its interrupt lowers the program.
    this.el.querySelectorAll<HTMLElement>('[data-pod-key]').forEach((k) => k.classList.toggle('p160-keyed', pods.online && pods.of(k.dataset.podKey!).keyed));
    this.el.querySelectorAll<HTMLElement>('[data-pod-mon]').forEach((mon) => {
      const p = pods.of(mon.dataset.podMon!);
      mon.querySelectorAll<HTMLElement>('.ir-mon-row').forEach((row) => {
        const dbs = row.dataset.io === 'in1' ? p.in1_dbfs : row.dataset.io === 'in2' ? p.in2_dbfs : p.out_dbfs;
        row.querySelectorAll<HTMLElement>('i').forEach((b, c) => {
          const db = dbs?.[c] ?? -120;
          putVar(b, '--h', barH(db));
          b.classList.toggle('hot', db > -12 && db <= -3);
          b.classList.toggle('over', db > -3);
        });
      });
    });
  }
}

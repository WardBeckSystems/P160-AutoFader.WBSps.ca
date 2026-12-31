/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The P160 rack: five Ward-Beck POD16 stereo audio faders (1998|31, firmware POD16V101), each with its fader next to
 * it. Ten modules, one rack.
 *
 *   POD16   MANUAL: the INPUT keys select (off: locked out). LOG FADE, CROSS FADE, V-FADE: the law of the
 *           transition. FADE TIME: CUT … 10SEC. DUCK: a half-way fade (user: "a Duck like a half way fade"): the
 *           other input up and the input on air half way down. INPUT 1 / INPUT 2: fade to that input. The lamps are
 *           as on the POD16: on = in. Below it: the two receivers (any MXL (Media eXchange Layer) flow, 1 … 64
 *           channels) and its output.
 *   FADER   Two faders, INPUT 1 then INPUT 2 (user, 2026-12-13: "these need two faders... one then the other"), off
 *           at the bottom, unity at the −15 mark, 15 decibels more at the top, on the law of the POD16. The caps
 *           follow the fade of the POD16. A hand on either takes both. An INPUT key or DUCK gives them back.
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
import { installKnobDefs, toT, fromT, receiverScrewClick } from '../../src/modules/insert-rack';
import { knobDragTravel, wheelTravel } from '../../src/modules/knob-drag';
import { racks } from '../../src/audio/engine/racks';
import { shownFrames, putVariable, drawWhenShown } from '../../src/modules/visible-loop';
import { registerApiHover, type ApiTarget } from '../../src/app/api-hover';
import { pods } from './pods';
import { MODES, FADE_TIME, pod16Html } from './POD16';
import { installPgDefinitions } from '../../src/modules/pg-fader';
import { capOf, faderAt, faderHtml, tapes } from './FADER';
import { editTape, tapeBusy } from '../../src/modules/masking-tape';

/** The name of one fader of the rack: its POD16 and its input. */
const keyOf = (range: HTMLInputElement): string => `${range.dataset.podFaderIn}:${range.dataset.podFaderK}`;

/** The ids of the five POD16s: POD16, POD16.2 … POD16.5. Why: the rack draws a POD16 and its fader for each. */
export const P160_IDS = [1, 2, 3, 4, 5].map((number) => (number === 1 ? 'POD16' : `POD16.${number}`));

/** Gives the height of a bar for a level in decibels full scale (−60 … 0 → 0 … 100 %). */
const barHeight = (decibels: number) => `${Math.max(0, Math.min(100, ((decibels + 60) / 60) * 100)).toFixed(0)}%`;

/** Draws one POD16 and its fader: two modules, each a slot with its receivers below it. */
const pairHtml = (id: string): string => pod16Html(id) + faderHtml(id);

/** The AUTOFADER (P160) view: draws the rack, handles the keys, knobs, faders and tapes, and paints the lamps and bars. Why: src/app.ts builds each footer view through one class with `build()`. */
export class P160View {
  private dragging = false;
  private held = new Set<string>();
  /** Where the hand put the ghost of each fader (MANUAL), and the timer that moves the fader there. */
  private ghosts = new Map<string, number>();
  private glides = new Map<string, number>();
  /** The answer count and the rack element of the last paint. Why: paint only when one of them changed. */
  private stamp = -1;
  private drawn: Element | null = null;
  constructor(private element: HTMLElement) {}

  /** Draws the rack and adds the listeners and the frame loop. Why: the view is lazy: it polls and draws only while it shows. */
  build(): this {
    installKnobDefs();
    const seen = this.element; // Lazy: poll and draw only while it shows.
    pods.onChange(() => this.render());
    pods.watch(seen);
    racks.onChange(drawWhenShown(seen, () => this.render())); // The flows that the receivers offer.
    racks.watch(seen);
    this.render();
    this.element.addEventListener('click', (event) => this.click(event));
    registerApiHover((element) => this.apiOf(element));
    this.element.addEventListener('change', (event) => {
      const pick = (event.target as HTMLElement).closest<HTMLSelectElement>('select[data-pod-rx]');
      if (pick) pods.set(pick.dataset.podRx!, { [pick.dataset.podIn!]: pick.value });
    });
    this.element.addEventListener('input', (event) => {
      const range = (event.target as HTMLElement).closest<HTMLInputElement>('input[data-pod-fader-in]');
      if (!range) return;
      const id = range.dataset.podFaderIn!;
      this.held.add(id);
      // MANUAL: the hand moves a ghost; the fader goes there when it is dropped (user, 2026-12-24: "in manual mode the
      // user should be moving a translucent ghost fader")
      if (pods.of(id).manual && pods.online) { this.stop(range); this.ghosts.set(keyOf(range), +range.value); this.showGhost(range); return; }
      range.closest<HTMLElement>('.pgf')?.style.setProperty('--pos', range.value);
      pods.set(id, { [range.dataset.podFaderK === '1' ? 'fader2' : 'fader1']: faderAt(+range.value) });
    });
    this.element.addEventListener('change', (event) => {
      const range = (event.target as HTMLElement).closest<HTMLInputElement>('input[data-pod-fader-in]');
      const target = range && this.ghosts.get(keyOf(range));
      if (range && typeof target === 'number' && !this.glides.has(keyOf(range))) this.glide(range, faderAt(target));
    });
    const letGo = (event: Event) => { const range = (event.target as HTMLElement).closest<HTMLInputElement>('input[data-pod-fader-in]'); if (range) this.held.delete(range.dataset.podFaderIn!); };
    this.element.addEventListener('pointerup', letGo);
    this.element.addEventListener('change', letGo);
    this.element.addEventListener('dblclick', (event) => {
      const range = (event.target as HTMLElement).closest<HTMLInputElement>('input[data-pod-fader-in]');
      // Control + click: this fader to unity (src/modules/ctrl-reset.ts). Double-click: back to the keys.
      if (range) this.stop(range);
      if (range && (event as MouseEvent & { unity?: boolean }).unity) { pods.set(range.dataset.podFaderIn!, { [range.dataset.podFaderK === '1' ? 'fader2' : 'fader1']: 1 }); return; }
      if (range) { const id = range.dataset.podFaderIn!; pods.set(id, { select: pods.of(id).select }); }
    });
    this.element.addEventListener('pointerdown', (event) => this.drag(event));
    this.element.addEventListener('wheel', (event) => this.wheel(event), { passive: false });
    // Lazy: a frame loop only while it shows. It paints only when the TAP gave a new answer, or the rack was drawn again.
    shownFrames(seen, () => {
      if (pods.stamp === this.stamp && this.element.firstElementChild === this.drawn) return;
      this.stamp = pods.stamp;
      this.drawn = this.element.firstElementChild;
      this.paint();
    });
    return this;
  }

  /** Draws the ghost of a fader at the place kept for it, or hides it. */
  private showGhost(range: HTMLInputElement): void {
    const ghost = range.closest('.pgf')?.querySelector<HTMLElement>('.p160-ghost');
    if (!ghost) return;
    const place = this.ghosts.get(keyOf(range));
    ghost.hidden = place === undefined;
    if (place !== undefined) ghost.style.setProperty('--pos', String(place));
  }

  /** Ends the move of a fader to its ghost, and takes the ghost away. */
  private stop(range: HTMLInputElement): void {
    clearInterval(this.glides.get(keyOf(range)));
    this.glides.delete(keyOf(range));
    this.ghosts.delete(keyOf(range));
    this.showGhost(range);
  }

  /** Ends the moves of the two faders of POD16 `id`. Why: an INPUT key or DUCK takes the faders back. */
  private stopPod(id: string): void {
    this.element.querySelectorAll<HTMLInputElement>(`input[data-pod-fader-in="${id}"]`).forEach((range) => this.stop(range));
  }

  /**
   * Moves a fader to `target` (a fader of the TAP) in the FADE TIME, then takes the ghost away. The travel is even in
   * the units of the fader, so the gain follows the law of the transition (LOG: even decibels; CROSS: even voltage).
   * CUT goes at once.
   */
  private glide(range: HTMLInputElement, target: number): void {
    const id = range.dataset.podFaderIn!, name = range.dataset.podFaderK === '1' ? 'fader2' : 'fader1', fader = name === 'fader2' ? 1 : 0;
    const pod = pods.of(id), from = pod.hands?.[fader] ?? pod.faders[fader];
    const seconds = pod.time_s <= 0.011 ? 0 : pod.time_s, started = performance.now();
    const step = (): void => {
      const done = seconds ? Math.min(1, (performance.now() - started) / (seconds * 1000)) : 1;
      pods.set(id, { [name]: +(from + (target - from) * done).toFixed(4) });
      if (done === 1) this.stop(range);
    };
    this.glides.set(keyOf(range), window.setInterval(step, 50));
    step();
  }

  /** Draws the rack again, but not while a tape, a knob or a fader is in use. */
  private render(): void {
    if (tapeBusy(this.element)) return;
    if (this.dragging || this.held.size) return; // The knob or fader in the hand keeps its element.
    installPgDefinitions();
    // Only the modules that changed are drawn again (src/modules/rack-patch.ts).
    patchRack(this.element, `<div class="wbs-bay ir-bay p160-bay">${P160_IDS.map(pairHtml).join('')}</div>`);
  }

  /** Gives the API (Application Programming Interface) call of a POD16 control, for the card that a resting pointer opens (src/app/api-hover.ts). */
  private apiOf(element: Element): ApiTarget | null {
    if (!this.element.contains(element)) return null;
    const html = element as HTMLElement;
    const id = html.dataset?.irMod ?? html.dataset?.podRx ?? html.dataset?.podFaderIn;
    if (!id || !id.startsWith('POD16')) return null;
    const pod = pods.of(id);
    const number = id.split('.')[1];
    const module = `AutoFader${number ? ` #${number}` : ''}`;
    const does = 'Two MXL receivers into one transmitter (wbs-pod-…): LOG / CROSS / V-FADE, CUT … 10 s, DUCK, a DUCKER interrupt';
    const at = (key: string, value: unknown, shown: string, range: string, control: string): ApiTarget =>
      ({ module, does, control, value: shown, range, method: 'POST', path: '/api/pods', body: { id, [key]: value }, read: `/api/pods → pods["${id}"].${key}` });
    if (element.matches('select[data-pod-rx]')) {
      const field = html.dataset.podIn as 'in1' | 'in2' | 'duck_in';
      const name = field === 'in1' ? 'INPUT 1' : field === 'in2' ? 'INPUT 2' : 'DUCKER (interrupt)';
      const label = field === 'in1' ? pod.in1_label : field === 'in2' ? pod.in2_label : pod.duck_in_label;
      return at(field, (element as HTMLSelectElement).value || '<flow id>', label || pod[field] || 'nothing', 'any MXL flow: GET /api/racks/flows', name);
    }
    if (element.matches('input[data-pod-fader-in]')) {
      const fader = html.dataset.podFaderK === '1' ? 1 : 0;
      return at(`fader${fader + 1}`, +(+(element as HTMLInputElement).value).toFixed(3), pod.hands ? pod.hands[fader].toFixed(3) : 'the POD16 has it', '0 (off) … 1 (unity) … 1.312 (+15 dB); null: back to the keys', `FADER ${fader + 1}`);
    }
    const key = html.dataset.irKey;
    if (key === 'time_s') return at('time_s', +pod.time_s.toFixed(3), FADE_TIME.fmt!(pod.time_s), '0.01 … 10 s (log)', 'FADE TIME');
    if (key === 'manual') return at('manual', !pod.manual, String(pod.manual), 'true | false', 'MANUAL');
    if (key === 'mode') { const mode = MODES[+(html.dataset.irVal ?? 0)]; return at('mode', mode, pod.mode, 'log | cross | v', `${mode.toUpperCase()} FADE`); }
    if (key === 'duck') return at('duck', !pod.duck, String(pod.duck), 'true | false (MANUAL on)', 'DUCK');
    if (key === 'select') return at('select', +(html.dataset.irVal ?? 1), `INPUT ${pod.select}`, '1 | 2 (MANUAL on)', `INPUT ${html.dataset.irVal ?? 1}`);
    return null;
  }

  /** Handles a click on a key: MANUAL, a mode, DUCK or an INPUT key (DUCK and INPUT only with MANUAL on). */
  private click(event: Event): void {
    if (receiverScrewClick(event)) return;
    if (this.tape(event)) return;
    const button = (event.target as HTMLElement).closest<HTMLElement>('button[data-ir-mod]');
    if (!button) return;
    const id = button.dataset.irMod!, key = button.dataset.irKey!, pod = pods.of(id);
    if (key === 'manual') pods.set(id, { manual: !pod.manual });
    else if (key === 'mode') pods.set(id, { mode: MODES[+button.dataset.irVal!] });
    else if (key === 'duck') { if (pod.manual) { this.stopPod(id); pods.set(id, { duck: !pod.duck }); } }
    else if (key === 'select') { if (pod.manual) { this.stopPod(id); pods.set(id, { select: +button.dataset.irVal! }); } }
    this.render();
  }

  /** Handles a click on the tape of a fader: opens it to write, colour or draw on it (src/modules/masking-tape.ts). */
  private tape(event: Event): boolean {
    const tape = (event.target as HTMLElement).closest<HTMLElement>('.p160-tape[data-mtape]');
    if (!tape) return false;
    event.preventDefault();
    event.stopPropagation();
    editTape(tape, tapes, () => this.render(), 16);
    return true;
  }

  /** Turns the FADE TIME knob to place `place` (0 … 1), sends it and turns the knob at once. */
  private turn(knob: HTMLElement, place: number): void {
    const id = knob.dataset.irMod!;
    const seconds = fromT(FADE_TIME, Math.max(0, Math.min(1, place)));
    if (seconds === pods.of(id).time_s || pods.set(id, { time_s: seconds })) return;
    knob.querySelectorAll('.ir-rot').forEach((group) => group.setAttribute('transform', `rotate(${(-150 + 300 * toT(FADE_TIME, seconds)).toFixed(1)})`));
    knob.title = `FADE TIME ${FADE_TIME.fmt!(seconds)}`;
  }

  /** Turns FADE TIME by the drag law (src/modules/knob-drag.ts): up / down, 200 pixels for the full travel. */
  private drag(event: PointerEvent): void {
    const knob = (event.target as HTMLElement).closest<HTMLElement>('.ir-knob[data-ir-mod]');
    if (!knob || !pods.online) return;
    this.dragging = true;
    knobDragTravel(event, knob, FADE_TIME, toT(FADE_TIME, pods.of(knob.dataset.irMod!).time_s), (place) => this.turn(knob, place), () => { this.dragging = false; this.render(); });
  }

  /** Turns FADE TIME by the wheel: 1 % a notch. */
  private wheel(event: WheelEvent): void {
    const knob = (event.target as HTMLElement).closest<HTMLElement>('.ir-knob[data-ir-mod]');
    if (!knob || !pods.online) return;
    event.preventDefault();
    const change = wheelTravel(event, FADE_TIME);
    if (change) this.turn(knob, toT(FADE_TIME, pods.of(knob.dataset.irMod!).time_s) + change);
  }

  /** Paints the lamps, the caps of the faders (they follow the fade) and the bars. Why: the frame loop calls it after each new answer. */
  private paint(): void {
    this.element.querySelectorAll<HTMLElement>('[data-pod]').forEach((module) => {
      const pod = pods.of(module.dataset.pod!);
      const on: Record<string, boolean> = {
        manual: pod.manual, log: pod.mode === 'log', cross: pod.mode === 'cross', v: pod.mode === 'v', duck: pod.duck,
        in1: pods.online && pod.faders[0] > 0.001, in2: pods.online && pod.faders[1] > 0.001,
      };
      module.querySelectorAll<HTMLElement>('[data-ir-lamp]').forEach((lamp) => lamp.classList.toggle('lit', pods.online && !!on[lamp.dataset.irLamp!]));
      module.querySelectorAll<HTMLElement>('.p160-manual').forEach((key) => { key.classList.toggle('lit', pods.online && pod.manual); key.setAttribute('aria-pressed', String(pod.manual)); });
      module.querySelectorAll<HTMLButtonElement>('button[data-ir-key="select"], button[data-ir-key="duck"]').forEach((button) => button.classList.toggle('p160-locked', !pod.manual));
    });
    this.element.querySelectorAll<HTMLElement>('[data-pod-fader]').forEach((module) => {
      const id = module.dataset.podFader!;
      module.querySelectorAll<HTMLInputElement>('input[data-pod-fader-k]').forEach((range) => this.showGhost(range));
      if (this.held.has(id)) return;
      module.querySelectorAll<HTMLInputElement>('input[data-pod-fader-k]').forEach((range) => {
        const cap = capOf(pods.of(id), range.dataset.podFaderK === '1' ? 1 : 0).toFixed(3);
        const fader = range.closest<HTMLElement>('.pgf');
        if (fader && fader.style.getPropertyValue('--pos') !== cap) { fader.style.setProperty('--pos', cap); range.value = cap; }
      });
    });
    // The DUCKER glows while its interrupt lowers the program.
    this.element.querySelectorAll<HTMLElement>('[data-pod-key]').forEach((ducker) => ducker.classList.toggle('p160-keyed', pods.online && pods.of(ducker.dataset.podKey!).keyed));
    this.element.querySelectorAll<HTMLElement>('[data-pod-mon]').forEach((monitor) => {
      const pod = pods.of(monitor.dataset.podMon!);
      monitor.querySelectorAll<HTMLElement>('.ir-mon-row').forEach((row) => {
        const levels = row.dataset.io === 'in1' ? pod.in1_dbfs : row.dataset.io === 'in2' ? pod.in2_dbfs : pod.out_dbfs;
        row.querySelectorAll<HTMLElement>('i').forEach((bar, channel) => {
          const decibels = levels?.[channel] ?? -120;
          putVariable(bar, '--h', barHeight(decibels));
          bar.classList.toggle('hot', decibels > -12 && decibels <= -3);
          bar.classList.toggle('over', decibels > -3);
        });
      });
    });
  }
}

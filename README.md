# P160.WBSps.ca: the AUTOFADER (P160) bucket

The P160 bucket of the Ward-Beck XTM: five POD16 stereo audio faders (shown as **AutoFader**), each with its fader
next to it. Ten modules, one bucket.

- The XTM shows it under **MIXERS → AUTOFADER**.
- The [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) does the audio (crate
  `wbs-pods`, `/api/pods`).
- The user asked for it (user, 2026-12-04: "a new Rack Called P160 … POD16 … a stereo fader … the buttons and … the
  time and the inputs and the cross fade button"; 2026-12-07: "this should be called AutoFader").

The POD16 (Ward-Beck Systems, 1998|31, firmware POD16V101) is a unity-gain two-by-one stereo fader. Here it has two
MXL receivers (INPUT 1, INPUT 2: any flow, 1 … 64 channels), the transition, and one MXL transmitter
(`wbs-pod-pod16` …) with as many channels as the wider input. Each POD16 transmits, also with no input (two channels
of silence at 48 kHz).

At the start, an empty input of POD16 … POD16.4 gets two M7886 announcers (POD16: 1 + 2, POD16.2: 3 + 4 …;
`wbs-coms-mic<n>`). An input that the user picked stays as picked.

## Controls

POD16:

| Control | What it does |
|---|---|
| MANUAL | On: the INPUT keys select. Off: they are locked out (the POD16 then follows its tallies). |
| LOG · CROSS · V | The transition: linear dB cross fade, linear voltage cross fade, linear dB V-fade. |
| FADE TIME | CUT (10 ms) … 10SEC. |
| DUCK | A half-way fade: the other input up, the input on air half way down its law (LOG / V −24 dB, CROSS −6 dB). Push again to go back. |
| INPUT 1 · INPUT 2 | Fade to that input. The lamp above each is on while that input is up. |
| INPUT 1 / INPUT 2 selectors | Red selectors: the flow that each input receives. |

FADER (the side module):

| Control | What it does |
|---|---|
| Faders 1 · 2 | Two faders, INPUT 1 then INPUT 2: off at the bottom, unity at the −15 mark, 15 dB in hand above it, on the law of the POD16. The caps follow the fade. A hand on either takes both (a full throw in max. 10 ms): bring one down, then the other up. An INPUT key, DUCK or a double-click gives them back. |
| DUCKER | A third receiver: an interrupt, heard on top of the program. While it has signal (peaks over −40 dBFS, held 0.5 s), the program on air goes half way down its law: down in CUT, back up in the FADE TIME. The DUCKER glows. |
| Bars | One bar for each channel: INPUT 1, INPUT 2, OUTPUT. |
| Masking tape | A name for the POD16 (this browser keeps it). Click it to write, colour or draw on it. |

Rest the pointer on a control to see the module, the value, the range and the `/api/pods` call that sets it. Without
the Tap, the modules are dim. The bucket polls and draws only while it shows.

## API

```
GET  /api/pods   {pods: {<id>: {id, in1, in2, in1_label, in2_label, mode, manual, select, duck, duck_in, duck_in_label,
                  keyed, duck_in_dbfs, fader, hands, time_s, faders, fading, gain_db, channels, rate, out_flow, out_label,
                  in1_dbfs, in2_dbfs, out_dbfs, error}}, time_range, modes, max_channels}
POST /api/pods   {id, in1?, in2?, duck_in?, mode?: "log"|"cross"|"v", manual?, select?: 1|2, duck?: bool,
                  fader?: 0…1|null, fader1?: 0…1.312|null, fader2?: 0…1.312|null, time_s?}
```

The ids are POD16, POD16.2 … POD16.99. The Tap keeps them in `pods.json` next to its log. The registry parameters
(IS-07, IS-12, the API card, LOGIC) are `pods/<n>/mode`, `manual`, `input`, `input/1`, `input/2`, `duck`, `time`,
`fader`, `fader1`, `fader2`, `in1`, `in2` and `duck_in`.

A fader value of 1 is unity, and 1.312 is the top (+15 dB).

## Reuse it

- **In another program:** use the crate `wbs-pods`. Its fade laws (`gain`, `targets`, `advance`) are plain functions, with
  no flows, files or threads. The top of [rust/src/lib.rs](rust/src/lib.rs) has an example that runs as a test. The crate
  builds in the workspace of the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap).
- **From a control system:** use the API above, or the same settings as parameters.
- **On the next bucket:** pick `wbs-pod-pod16`, `wbs-pod-pod16-2` … on any input selector.

## Files

| File | Job |
|---|---|
| `web/index.ts` | The rack (`P160View`): draws the five pairs, handles the keys, knob, faders and tapes, paints the lamps and bars |
| `web/POD16.ts` | The POD16 face |
| `web/FADER.ts` | The FADER face: the fader, the DUCKER, the bars and the tape |
| `web/kit.ts` | The parts that both faces share: HTML escape, the receiver pick |
| `web/pods.ts` | The client of `/api/pods` (10 polls a second while the rack shows) |
| `web/p160.css` | The look of the fader |
| `rust/src/lib.rs` | The crate root: the state of each POD16, the ids, `start`, `shown_name` |
| `rust/src/law.rs` | The fade laws: the modes, the gain of a position, the targets, one step of a fade |
| `rust/src/worker.rs` | The audio thread of each POD16: reads, fades, ducks, writes the output flow |
| `rust/src/api.rs` | GET and POST /api/pods, and the devices list |
| `rust/src/store.rs` | `pods.json`: save and restore |
| `rust/src/plugin.rs` | Plugs the rack into the Tap: routes, devices, signal path, parameters |
| `rust/build.rs` | Writes the endpoint catalogue of the plugin |
| `module.json` | The card of each face: what it does, its engine and its steps. The board behind the model number and the checks read it |
| `test/module-test.json` | The view, the models, the crate and the API keys that `tools/module-test.mjs` checks |

The panel parts come from the XTM's `src/modules/insert-rack.ts`. The fader slot and cap come from
`src/modules/pg-fader.ts`.

The repo has two clones: the XTM mounts it as `P160.WBSps.ca/` (for `web/`), and the Audio Tap mounts it as
`modules/P160.WBSps.ca/` and builds `rust/` in its workspace (the `plugin/` contract of the Tap).

Test procedure and link check: [TEST.md](TEST.md).

## Licence

Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).

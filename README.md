# P160-AutoFader.WBSps.ca: the AUTOFADER (P160) bucket

<!-- made:blocks -->
## Block diagrams

Solid lines: audio or data. Dotted lines: side chain or control. What each block does: [BLOCKS.md](BLOCKS.md).

### POD16 AutoFader and its fader module

```mermaid
flowchart LR
    POD16__inputs(["INPUT 1 / 2"])
    POD16__duck_input(["DUCKER INPUT"])
    POD16__detector>"KEY DETECTOR"]
    POD16__keys[["INPUT / DUCK KEYS"]]
    POD16__hands[["FADERS 1 / 2"]]
    POD16__release[["FORCED RELEASE"]]
    POD16__rehearse[["REHEARSE"]]
    POD16__transition["FADE TIME"]
    POD16__law["LOG / CROSS / V"]
    POD16__duck_gain["DUCK GAIN"]
    POD16__gains[/"FADE GAINS"\]
    POD16__sum(("SUM"))
    POD16__meters>"METERS"]
    POD16__output(["POD OUT"])
    POD16__inputs --> POD16__gains
    POD16__gains --> POD16__sum
    POD16__sum --> POD16__output
    POD16__duck_input --> POD16__sum
    POD16__duck_input --> POD16__detector
    POD16__detector -.-> POD16__duck_gain
    POD16__duck_gain -.-> POD16__gains
    POD16__keys -.-> POD16__transition
    POD16__hands -.-> POD16__transition
    POD16__release -.-> POD16__transition
    POD16__rehearse -.-> POD16__transition
    POD16__transition -.-> POD16__law
    POD16__law -.-> POD16__gains
    POD16__inputs --> POD16__meters
    POD16__sum --> POD16__meters
    POD16__duck_input --> POD16__meters
```

<!-- /made:blocks -->

<!-- made:top -->
| Module | What it does | Live module | Archive document | Core code |
|---|---|---|---|---|
| **POD16 AutoFader** | FADES BETWEEN TWO INPUTS | [#p160](https://xtm.wbsps.ca/#p160) | [POD16](https://github.com/WardBeckSystems/POD16.Stereo-Audio-Fader) | [wbs-pods](https://github.com/WardBeckSystems/P160-AutoFader.WBSps.ca/tree/main/rust/src) |
| **POD16 AutoFader Faders** | FADES THE TWO INPUTS BY HAND | [#p160](https://xtm.wbsps.ca/#p160) | [POD16](https://github.com/WardBeckSystems/POD16.Stereo-Audio-Fader) | [wbs-pods](https://github.com/WardBeckSystems/P160-AutoFader.WBSps.ca/tree/main/rust/src) |
<!-- /made:top -->

The P160 bucket of the Ward-Beck XTM: five POD16 stereo audio faders (shown as **AutoFader**), each with its fader
next to it. Ten modules, one bucket.

- The XTM shows it under **MIXERS → AUTOFADER**.
- The [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) does the audio (crate
  `wbs-pods`, `/api/pods`).
- The user asked for it (user, 2026-12-04: "a new Rack Called P160 … POD16 … a stereo fader … the buttons and … the
  time and the inputs and the cross fade button"; 2026-12-07: "this should be called AutoFader").

The POD16 (Ward-Beck Systems, 1998|31, firmware POD16V101) is a unity-gain two-by-one stereo fader. Here it has two
MXL (Media eXchange Layer) receivers (INPUT 1, INPUT 2: any flow, 1 … 64 channels), the transition, and one MXL transmitter
(`wbs-pod-pod16` …) with as many channels as the wider input. Each POD16 transmits, also with no input (two channels
of silence at 48 kHz).

At the start, an empty input of POD16 … POD16.4 gets two M7886 announcers (POD16: 1 + 2, POD16.2: 3 + 4 …;
`wbs-coms-mic<n>`). An input that the user picked stays as picked.

## Manual

<!-- made:manual -->
The same manual is in the console: put the pointer on the module and press **?**.

### POD16 AutoFader

#### What it is for

The AutoFader changes from one source to another for you, with the same fade each time. Use it for a change between two studios, or to bring a voice over music.

#### How it works

The two inputs go through two gains to one output. A push on an INPUT key moves the gains in the FADE TIME, along the curve that LOG, CROSS or V sets. The new input comes up in the time IN, and the old one goes down in the time OUT. The output is the flow AutoFader of this module, as wide as the widest input. The two inputs must have the same sample rate. The Audio Tap makes the fade. The bucket has five AutoFaders, each with a fader module.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **INPUT 1 screen** | Selects the flow of input 1. |
| 2 | **INPUT 2 screen** | Selects the flow of input 2. |
| 3 | **MANUAL** | Lets the INPUT keys and DUCK work. When it is out, those keys are locked. It starts in. |
| 4 | **LOG, CROSS, V** | Select the shape of the fade. LOG is a cross fade in even dB steps, and CROSS is one in even voltage steps. V takes the first source out before the second comes in. LOG is the start. |
| 5 | **FADE TIME IN** | Sets the time of the input that comes up, from CUT (10 ms) to 10 s. It starts at 1 s. While OUT is the same, it sets both times. |
| 6 | **FADE TIME OUT** | Sets the time of the input that goes down. Its pointer follows IN until you turn it. Control + click makes it the same as IN again. |
| 7 | **DUCK** | Brings the other input fully up over the input on the air, which goes down part of the way. This is 24 dB in LOG and V, and 6 dB in CROSS. Push it again to go back. |
| 8 | **INPUT lamps** | Light while that input is up. |
| 9 | **INPUT 1 and INPUT 2 keys** | Start the fade to that input. INPUT 1 is on at the start. |
| 10 | **Output name** | In the drawer under the bottom screw. Shows the name of the output flow, or an error. |
| 11 | **REHEARSE** | In the drawer under the bottom screw. Lets you hear a fade before you use it. While you hold it, the output fades to the other input. Let go, and the output comes back in half a second or less. The INPUT keys, DUCK and the faders do not change. MANUAL must be in. |
| 12 | **BACK TO INPUT line** | In the drawer under the bottom screw. Counts the seconds until the forced release goes back to the other input. It is empty when no release waits. |
| 13 | **DELAY IN, DELAY OUT and RELEASE** | On the board of the module (hold the model number POD16). DELAY IN is the wait before the new input comes up, and DELAY OUT the wait before the old one goes down. RELEASE is the forced release. After that many seconds on the new input, the AutoFader goes back to the other one. Each is 0 at the start, which is off. |

#### How to change from studio 1 to studio 2

1. Pick studio 1 at the INPUT 1 screen and studio 2 at the INPUT 2 screen.
2. Push LOG.
3. Turn FADE TIME to 2 s.
4. Push the red INPUT 2 key when the change must start.

**Result:** The sound goes over to studio 2 in 2 s, and the INPUT 2 lamp is lit.

#### How to talk over music

1. Pick the music at input 1 and the voice at input 2.
2. Push INPUT 1: the music plays.
3. Push DUCK and talk.
4. Push DUCK again at the end.

**Result:** The music goes down under the voice and comes back after it.

#### How to bring a voice in fast and take the music out slowly

1. Pick the music at the INPUT 1 screen and the microphone at the INPUT 2 screen.
2. Push CROSS.
3. Turn FADE TIME IN to 0.5 s.
4. Turn FADE TIME OUT to 3 s.
5. Push the red INPUT 2 key.

**Result:** The voice is up in half a second, and the music takes three seconds to go.

#### How to hear a fade before the show

1. Set LOG, CROSS or V and the two fade times.
2. Push the bottom screw.
3. Hold REHEARSE and listen to the output.
4. Let go of REHEARSE.
5. Push the screw again.

**Result:** You heard the fade to the other input, and the output is back where it was.

#### How to come back to the programme after a fixed time

1. Hold the model number POD16 until the board opens.
2. Set RELEASE to 10.
3. Push the red INPUT 2 key.
4. Push the bottom screw and read the BACK TO INPUT line.

**Result:** Ten seconds after INPUT 2 is fully up, the AutoFader fades back to INPUT 1 by itself.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The INPUT keys do nothing. | MANUAL is out, and the keys are locked. | Push MANUAL until it is in. |
| The output has an error, or one input is silent. | The two inputs have different sample rates. | Pick two flows with the same rate. |
| The change makes a hole in the sound. | V is selected: the first source goes out before the second comes in. | Push LOG or CROSS. |
| There is silence between the two sources. | DELAY IN is longer than DELAY OUT and the time OUT together. | Make DELAY IN shorter on the board of the module. |
| The AutoFader goes back to the other input by itself. | RELEASE is set, so each change comes back after that time. | Set RELEASE to 0 on the board. To stay this one time, push the same INPUT key again. |
| FADE TIME OUT and REHEARSE are dim. | The Audio Tap is an older one with one fade time. REHEARSE is also locked while MANUAL is out. | Update the Audio Tap, and push MANUAL in. |

#### Good to know

- Some inputs that nobody set start with a flow of the COMS announcers. Pick your own flow in their place.
- REHEARSE is heard on the real output. Do not hold it while the output is on the air.
- If the page closes while you hold REHEARSE, the Audio Tap lets go 5 seconds after the fade arrived.
- A fade that starts part of the way takes that part of its time.

### POD16 AutoFader Faders

#### What it is for

This module has the two faders of the AutoFader beside it. Use it when you want to do the change by hand, or to stop between the two sources. It also holds the ducker.

#### How it works

Fader 1 is the gain of INPUT 1, and fader 2 is the gain of INPUT 2. With MANUAL in, your hand moves a ghost of the fader. When you let go, the fader goes to that place in the FADE TIME. With MANUAL out, the fader follows your hand. An INPUT key, DUCK or a double-click gives the two faders back to the AutoFader. A hand on a fader also ends a delay, a forced release and REHEARSE.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **Fader 1** | Sets the gain of INPUT 1, from off at the bottom to 15 dB of gain at the top. Unity gain is at the −15 mark, the long line. |
| 2 | **Fader 2** | Does the same for INPUT 2. |
| 3 | **Tape** | Holds the name of the pair. Click it to write. |
| 4 | **DUCKER** | In the drawer under the bottom screw. Selects a flow that interrupts the programme. While it is over −40 dBFS, the programme goes down half way. It comes back in the FADE TIME. |
| 5 | **Level bars** | In the drawer under the bottom screw. Show INPUT 1, INPUT 2 and OUTPUT. They are amber over −12 dBFS and red over −3 dBFS. |

#### How to mix the two sources by hand

1. Push MANUAL on the AutoFader until it is out.
2. Control + click fader 1 for unity.
3. Raise fader 2 to the level that you want.
4. Push MANUAL in again when the mix is correct.

**Result:** The two sources play together at the levels of the two faders.

#### How to let an announcement interrupt the programme

1. Push the bottom screw.
2. Pick the flow of the announcement at DUCKER.
3. Talk into it and look at the OUTPUT bar.
4. Push the screw again.

**Result:** The programme goes down while the announcement talks, and comes back half a second after it.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The fader does not follow the hand at once. | MANUAL is in: the fader glides in the FADE TIME after you let go. | Push MANUAL out for direct control, or turn FADE TIME to CUT. |
| The faders move back when you push an INPUT key. | The key gives the faders back to the AutoFader. | Do not use the INPUT keys while you mix by hand. |
| The programme is always low. | The DUCKER flow has noise over −40 dBFS. | Take the flow out of the DUCKER list, or make it quieter. |
<!-- /made:manual -->

## Front

<!-- made:front -->
<img src="docs/front.png" alt="The front of the POD16 AutoFader" height="420">
<img src="docs/front-pod16-fader.png" alt="The front of the POD16 AutoFader Faders" height="420">
<!-- /made:front -->

## In its bucket

<!-- made:bucket -->
<img src="docs/bucket.png" alt="The whole bucket: P160 in the XTM" width="100%">
<!-- /made:bucket -->

## Its board

<!-- made:board -->
Hold the model number POD16 for 0.6 s: the board opens.

<img src="docs/pcb.png" alt="The board: IN, GUIDE, CIRCUIT, SETTINGS, OUT" width="100%">
<!-- /made:board -->

## How to use

<!-- made:use -->
Open the XTM at [#p160](https://xtm.wbsps.ca/#p160). The [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) must run on the same computer.

The steps of each job are in the [Manual](#manual).
<!-- /made:use -->

## Controls

POD16:

| Control | What it does |
|---|---|
| MANUAL | On: the INPUT keys select. Off: they are locked out (the POD16 then follows its tallies). |
| LOG · CROSS · V | The transition: linear dB cross fade, linear voltage cross fade, linear dB V-fade. |
| FADE TIME · IN | CUT (10 ms) … 10SEC: the time of the input that rises, and of both inputs while OUT is "same". |
| FADE TIME · OUT | The time of the input that falls. Its pointer follows IN until you turn it. Control + click: "same" again. In V, the fall takes half of OUT, then the rise half of IN. |
| REHEARSE | In the drawer of the bottom screw. Hold it: the output really fades to the other input, with the delays and the times. Let go: it comes back in max. 0.5 s. The INPUT key that is on, DUCK and the faders stay as they are. The Tap lets go by itself 5 s after the fade came there. MANUAL off locks it. |
| `BACK TO INPUT 1 IN 12 S` | In the drawer, while a forced release counts. |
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

The module's board (hold the model number POD16) lists each parameter with its value. Three times are set only there
(or by a protocol): DELAY IN and DELAY OUT (0 … 10 s: the wait after an INPUT key before the new input rises and before
the old one falls) and RELEASE (0 … 3600 s, 0 = never: a take goes back to the other input this long after the new
input is fully up). Each starts at 0, so a POD16 fades as before until you set one. A delay in that is longer than the
delay out plus the time out gives silence between the two inputs.

Rest the pointer on a control to see the module, the value, the range and the `/api/pods` call that sets it. Without
the Tap, the modules are dim. The bucket polls and draws only while it shows.

## Ins and outs

<!-- made:io -->
| Module |  | Flow | Channels | Rate |
|---|---|---|---|---|
| POD16 | in | `wbs-coms-mic1`, `wbs-coms-mic2`, `wbs-coms-mic3`, `wbs-coms-mic4`, `wbs-coms-mic5`, `wbs-coms-mic6`, `wbs-coms-mic7`, `wbs-coms-mic8` | 1, 2 | 48000 Hz |
| POD16 | out | `wbs-pod-pod16`, `wbs-pod-pod16-<n>` | 1, 2 | 48000 Hz |

Control by a protocol: each line of [Parameters](#parameters) has the same path in NMOS IS-12, NMOS IS-07 (a tally), Ember+ and SMPTE ST 2138. By RPC, `pods/1/time` is `GetPods1Time` and `SetPods1Time`; by OSC, the address `/pods/1/time`.
<!-- /made:io -->

## API

<!-- made:api -->
The Tap answers on `http://localhost:8467`. The answers below are from a Tap with no settings, cut where "…" stands. Send a body with `curl -s localhost:8467/<route> -d '<body>'`.

**`GET /api/pods`**: each POD16: inputs, mode, time, the position of the fade, peaks

```json
{
  "pods": {
    "POD16": {
      "id": "POD16",
      "in1": "wbs-coms-mic1",
      "in2": "wbs-coms-mic2",
      "in1_label": "M7886 Announcer 1 Mic",
      "in2_label": "M7886 Announcer 2 Mic",
      "…": "28 more keys"
    },
    "POD16.2": {
      "id": "POD16.2",
      "in1": "wbs-coms-mic3",
      "in2": "wbs-coms-mic4",
      "in1_label": "M7886 Announcer 3 Mic",
      "in2_label": "M7886 Announcer 4 Mic",
      "…": "28 more keys"
    },
    "POD16.3": {
      "id": "POD16.3",
      "in1": "wbs-coms-mic5",
      "in2": "wbs-coms-mic6",
      "in1_label": "M7886 Announcer 5 Mic",
      "in2_label": "M7886 Announcer 6 Mic",
      "…": "28 more keys"
    },
    "POD16.4": {
      "id": "POD16.4",
      "in1": "wbs-coms-mic7",
      "in2": "wbs-coms-mic8",
      "in1_label": "M7886 Announcer 7 Mic",
      "in2_label": "M7886 Announcer 8 Mic",
      "…": "28 more keys"
    },
    "POD16.5": { "id": "POD16.5", "in1": "", "in2": "", "in1_label": "", "in2_label": "", "…": "28 more keys" }
  },
  "time_range": [0.01, 10],
  "modes": ["log", "cross", "v"],
  "max_channels": 64
}
```

**`POST /api/pods`**

```jsonc
{"id":"POD16","select":1}
   → {
     "id": "POD16",
     "in1": "wbs-coms-mic1",
     "in2": "wbs-coms-mic2",
     "in1_label": "M7886 Announcer 1 Mic",
     "in2_label": "M7886 Announcer 2 Mic",
     "mode": "log",
     "manual": true,
     "select": 1,
     "…": "25 more keys"
   }
{"id":"POD16","manual":true}
   → {
     "id": "POD16",
     "in1": "wbs-coms-mic1",
     "in2": "wbs-coms-mic2",
     "in1_label": "M7886 Announcer 1 Mic",
     "in2_label": "M7886 Announcer 2 Mic",
     "mode": "log",
     "manual": true,
     "select": 1,
     "…": "25 more keys"
   }
```
<!-- /made:api -->

```
GET  /api/pods   {pods: {<id>: {id, in1, in2, in1_label, in2_label, mode, manual, select, duck, duck_in, duck_in_label,
                  keyed, duck_in_dbfs, fader, hands, time_s, time_out_s, delay_in_s, delay_out_s, release_s,
                  release_left_s, rehearse, faders, fading, gain_db, channels, rate, out_flow, out_label,
                  in1_dbfs, in2_dbfs, out_dbfs, error}}, time_range, modes, max_channels}
POST /api/pods   {id, in1?, in2?, duck_in?, mode?: "log"|"cross"|"v", manual?, select?: 1|2, duck?: bool,
                  fader?: 0…1|null, fader1?: 0…1.312|null, fader2?: 0…1.312|null, time_s?, time_out_s?,
                  delay_in_s?, delay_out_s?, release_s?, rehearse?: bool}
```

The ids are POD16, POD16.2 … POD16.99. The Tap keeps them in `pods.json` next to its log. The registry parameters
(IS-07, IS-12, the API card, LOGIC) are `pods/<n>/mode`, `manual`, `input`, `input/1`, `input/2`, `duck`, `time`,
`time_out`, `delay_in`, `delay_out`, `release`, `rehearse`, `fader`, `fader1`, `fader2`, `in1`, `in2` and `duck_in`.

A fader value of 1 is unity, and 1.312 is the top (+15 dB). `time_s` is 0.01 … 10 seconds. When MANUAL is off, the
Tap refuses `select`, `duck` and `rehearse: true`. A POD16 cannot take its own output.

The times of each direction (each starts at 0, and a `pods.json` without them fades as before):

| Field | Range | Meaning |
|---|---|---|
| `time_s` | 0.01 … 10 s | IN: the input that rises. Also the way back of the DUCKER |
| `time_out_s` | 0, 0.01 … 10 s | OUT: the input that falls. 0 = the same as IN |
| `delay_in_s`, `delay_out_s` | 0 … 10 s | The wait after an INPUT key, before each direction. DUCK and a hand never wait |
| `release_s` | 0 … 3600 s | Forced release: back to the other input, this long after the new one is fully up. 0 = never |
| `release_left_s` | read only | The seconds until the release goes back, or `null` |
| `rehearse` | `true`, then `false` | Held: the output fades to the other input. Let go: back in max. 0.5 s. Not saved, in no snapshot and not in the change log |

- An INPUT key that changes the input starts a take: the delays count from it. The same key again does not start them again.
- A hand (`fader`, `fader1`, `fader2`), DUCK or an INPUT key ends the delays, the release and the rehearsal.
- The release runs once, with the delays and the times of a take. It waits only when `release_s` was set at the press.
  While it waits, a push of the same INPUT key stays there, and `pods.json` holds the input it goes back to.
- `rehearse` never let go (a closed page): the Tap lets go 5 seconds after the fade came to the other input.
- A fade from part of the way takes that part of the time.

```sh
curl -s localhost:8467/api/pods -d '{"id":"POD16","time_s":2,"mode":"cross"}'
curl -s localhost:8467/api/pods -d '{"id":"POD16","select":2}'
curl -s localhost:8467/api/pods -d '{"id":"POD16","time_s":0.5,"time_out_s":3,"delay_in_s":0.5,"release_s":10}'
curl -s localhost:8467/api/pods -d '{"id":"POD16","rehearse":true}'    # then "rehearse":false
```

## Parameters

<!-- made:params -->
| Path | Label | Kind | Range | Unit | Step |  |
|---|---|---|---|---|---|---|
| `pods/<n>/mode`, n = 1 … 5 | POD16 · MODE | enum | log, cross, v | – | – | get, set |
| `pods/<n>/manual`, n = 1 … 5 | POD16 · MANUAL | bool | true, false | – | – | get, set |
| `pods/<n>/input`, n = 1 … 5 | POD16 · INPUT | number | 1 … 2 | – | 1 | get |
| `pods/<n>/input/<m>`, n = 1 … 5; m = 1, 2 | POD16 · INPUT 1 | action | – | – | – | fire |
| `pods/<n>/duck`, n = 1 … 5 | POD16 · DUCK | bool | true, false | – | – | get, set |
| `pods/<n>/time`, n = 1 … 5 | POD16 · FADE TIME | number | 0.01 … 10 | s | 0.01 | get, set |
| `pods/<n>/time_out`, n = 1 … 5 | POD16 · FADE TIME OUT (0: as FADE TIME) | number | 0 … 10 | s | 0.01 | get, set |
| `pods/<n>/delay_in`, n = 1 … 5 | POD16 · DELAY IN | number | 0 … 10 | s | 0.01 | get, set |
| `pods/<n>/delay_out`, n = 1 … 5 | POD16 · DELAY OUT | number | 0 … 10 | s | 0.01 | get, set |
| `pods/<n>/release`, n = 1 … 5 | POD16 · RELEASE (0: never) | number | 0 … 3600 | s | 0.1 | get, set |
| `pods/<n>/rehearse`, n = 1 … 5 | POD16 · REHEARSE | bool | true, false | – | – | get, set |
| `pods/<n>/fader`, n = 1 … 5 | POD16 · FADER | number | 0 … 1 | – | 0.01 | get, set |
| `pods/<n>/fader<m>`, n = 1 … 5; m = 1, 2 | POD16 · FADER 1 | number | 0 … 1.311850311850312 | – | 0.01 | get, set |
| `pods/<n>/in<m>`, n = 1 … 5; m = 1, 2 | POD16 · INPUT 1 SOURCE | text | – | – | – | get, set |
| `pods/<n>/duck_in`, n = 1 … 5 | POD16 · DUCKER SOURCE | text | – | – | – | get, set |

All of them, with their values now: `GET /api/params`.
<!-- /made:params -->

## Hooks and handles

<!-- made:hooks -->
### DSP and engine

Crate [`wbs-pods`](https://github.com/WardBeckSystems/P160-AutoFader.WBSps.ca/tree/main/rust/src)

| Public item | What it does |
|---|---|
| `fn status() -> Value` | Gives the state for GET /api/pods: each POD16, the range of the fade time, the modes and the channel limit. |
| `fn devices() -> Vec<wbs_plugin::Device>` | Gives the devices of the bucket (GET /api/plugins): the POD16s of the P160, then each other POD16 made over the API. |
| `fn post(request: &Map<String, Value>) -> Result<Value, String>` | Does one POST /api/pods and answers with that POD16. |
| `const SHORTEST_TIME: f64 = 0.01` | The shortest fade time (CUT, 10 milliseconds), seconds. |
| `const LONGEST_TIME: f64 = 10.0` | The longest fade time, seconds. |
| `enum Mode` | The fade mode of a POD16, as its front panel keys set it. |
| `const HEADROOM_DECIBELS: f64 = 15.0` | The gain at the top of a side fader, decibels: the −15 mark of its scale is unity. |
| `const FADER_TOP: f64 = 1.0 + HEADROOM_DECIBELS / DECIBEL_RANGE` | The top of the travel of a side fader: 1 is unity, and past it the decibel law goes on up to `HEADROOM_DECIBELS`. |
| `fn gain(mode: Mode, position: f64) -> f64` | Gives the gain of a fader position on the law of the mode (CROSS: linear voltage; LOG and V: linear decibels). |
| `fn targets(select: u8, duck: bool) -> [f64; 2]` | Gives the target of each input fader: the selected input up, the other off. |
| `fn fader_targets(mode: Mode, side: f64) -> [f64; 2]` | Gives the targets of the two faders for the side fader at `side`. |
| `const KEY_DECIBELS: f32 = -40.0` | The level of the DUCKER input that counts as signal: a peak over KEY_DECIBELS on one of its channels, decibels full scale. |
| `const KEY_HOLD_SECONDS: f64 = 0.5` | The time that the program stays down after the last peak of the interrupt, seconds. |
| `fn advance(mode: Mode, faders: &mut [f64; 2], target: [f64; 2], step: f64)` | Moves the two faders one sample towards their targets. |
| `fn advance_apart(mode: Mode, faders: &mut [f64; 2], target: [f64; 2], rising_step: f64, falling_step: f64)` | Moves the two faders one sample towards their targets, with a step of its own for each direction: a fader that goes up moves by `rising_step` (the time IN) … |
| `fn plug()` | Plugs the POD16s into the host, and starts them 3 seconds later. |
| `const LONGEST_DELAY: f64 = 10.0` | The longest delay before a direction of a take starts, seconds. |
| `const LONGEST_RELEASE: f64 = 3600.0` | The longest forced release, seconds (one hour). |
| `const REHEARSAL_RETURN_SECONDS: f64 = 0.5` | The longest way back after REHEARSE is let go, seconds. |
| `const REHEARSAL_LIMIT_SECONDS: f64 = 5.0` | REHEARSE lets go by itself this long after its fade came to the other input, seconds. |
| `fn out_flow_id(id: &str) -> String` | Gives the output flow id of a POD16 (POD16.3 → `wbs-pod-pod16-3`). |
| `const P160: [&str; 5] = ["POD16", "POD16.2", "POD16.3", "POD16.4", "POD …` | The POD16s of the P160 (the XTM's P160 tab: POD16, POD16.2 … POD16.5). |
| `fn start()` | Brings back the saved POD16s and starts each POD16 of the P160. |
| `fn shown_name(id: &str) -> String` | Gives the name of a POD16 on the screen and on its flow: POD16 → "AutoFader", POD16.5 → "AutoFader 5". |

### Face

| Export | File | What it is |
|---|---|---|
| `const faderAt` | [web/FADER.ts](web/FADER.ts) | Gives the fader of the TAP for the place of the cap: the reverse of `positionOf`. |
| `const capOf` | [web/FADER.ts](web/FADER.ts) | Gives the place of the cap of fader `fader`. |
| `const tapes` | [web/FADER.ts](web/FADER.ts) | The scribble strips, by POD16, kept in this browser. |
| `const tapeDefault` | [web/FADER.ts](web/FADER.ts) | Gives the text of a strip with no name: the number of the POD16. |
| `faderHtml(id)` | [web/FADER.ts](web/FADER.ts) | Draws the fader of one POD16: a slot with the DUCKER and the bars below it. |
| `const MODES` | [web/POD16.ts](web/POD16.ts) | The modes in the order of the keys. |
| `const FADE_TIME` | [web/POD16.ts](web/POD16.ts) | The FADE TIME knob IN: the time of the input that rises, and of both while OUT is "same". |
| `const FADE_OUT` | [web/POD16.ts](web/POD16.ts) | The FADE TIME knob OUT: the time of the input that falls. |
| `const TIME_KNOBS` | [web/POD16.ts](web/POD16.ts) | The two time knobs by the field that each sets. |
| `const knobSeconds` | [web/POD16.ts](web/POD16.ts) | Gives the seconds that the knob of field `key` points at. |
| `const knobTitle` | [web/POD16.ts](web/POD16.ts) | Gives the title of the knob of field `key`: its name and its time; OUT says when it is the same as IN. |
| `const releaseText` | [web/POD16.ts](web/POD16.ts) | Gives what the drawer says while a forced release counts: `BACK TO INPUT 1 IN 12 S`, else nothing. |
| `const canRehearse` | [web/POD16.ts](web/POD16.ts) | Tells if REHEARSE can be held: the Tap answers and knows it, and MANUAL is on (the Tap refuses it with MANUAL off, as the INPUT keys). |
| `pod16Html(id)` | [web/POD16.ts](web/POD16.ts) | Draws one POD16: a slot with its two receivers and its output below it. |
| `const P160_IDS` | [web/index.ts](web/index.ts) | The ids of the five POD16s: POD16, POD16.2 … POD16.5. |
| `class P160View` | [web/index.ts](web/index.ts) | The AUTOFADER (P160) view: draws the bucket, handles the keys, knobs, faders and tapes, and paints the lamps and bars. |
| `const receiverPick` | [web/kit.ts](web/kit.ts) | Draws the pick of one receiver: INPUT 1 and INPUT 2 (on the POD16) or DUCKER (on its fader). |
| `const fresh` | [web/pods.ts](web/pods.ts) | Gives a POD16 before the TAP knows it: as the firmware starts (MANUAL, LOG FADE, INPUT 1). |
| `const hasTimes` | [web/pods.ts](web/pods.ts) | Tells if the Tap of this POD16 knows the times of each direction and REHEARSE (an older Tap gives no `time_out_s`). |
| `const timeOut` | [web/pods.ts](web/pods.ts) | Gives the time of the input that falls, in seconds: its own, or the FADE TIME while it is "same" (0). |
| `const podFlowId` | [web/pods.ts](web/pods.ts) | Gives the output flow id of a POD16 (out_flow_id in the TAP). |
| `const pods` | [web/pods.ts](web/pods.ts) | The one client of the P160 bucket. |

`data-*` handles (the code looks for them): `data-io`, `data-ir-key`, `data-ir-lamp`, `data-ir-mod`, `data-ir-val`, `data-mtape`, `data-pod`, `data-pod-fader`, `data-pod-fader-in`, `data-pod-fader-k`, `data-pod-in`, `data-pod-key`, `data-pod-mon`, `data-pod-rehearse`, `data-pod-release`, `data-pod-rx`.

`data-*` marks (the face writes them; the XTM's shell or CSS reads them): `data-detents`, `data-dm-cols`, `data-dm-rows`, `data-rack-units`, `data-title`.
<!-- /made:hooks -->

## Build with it

<!-- made:build -->
In `Cargo.toml`:

```toml
[dependencies]
wbs-pods = { git = "https://github.com/WardBeckSystems/P160-AutoFader.WBSps.ca" }
```

The example [rust/examples/use_it.rs](rust/examples/use_it.rs):

```rust
//! A fade of 2 seconds from input 1 to input 2 with the law of the M460, without a flow or a thread.

use wbs_pods::{advance, gain, targets, Mode};

fn main() {
    let (rate, seconds) = (48_000.0, 2.0);
    let mut faders = targets(1, false); // input 1 up, input 2 off
    for _ in 0..(rate * seconds / 2.0) as usize {
        advance(Mode::Cross, &mut faders, targets(2, false), 1.0 / (rate * seconds)); // one sample
    }
    println!("half way: input 1 x {:.2}, input 2 x {:.2}", gain(Mode::Cross, faders[0]), gain(Mode::Cross, faders[1]));
}
```

Build and test:

```sh
cargo test --manifest-path rust/Cargo.toml
cargo run --manifest-path rust/Cargo.toml --example use_it

# the face, in the XTM
git clone --recurse-submodules https://github.com/WardBeckSystems/XTM.WBSps.ca && cd XTM.WBSps.ca
npm install && npx vite
```
<!-- /made:build -->

## Reuse it

<!-- made:reuse -->
- **As a Tap plugin**: `wbs-pods` plugs into the Audio Tap. Put it in the dependencies of `host/`; the host finds its `plug()`. Leave it out, and the Tap runs without it.
- **As a face**: the XTM mounts this repo as `P160.WBSps.ca/`. The face imports the parts that it shares (the module shell, the dot screens) from the `src/` of the XTM, so it runs inside the XTM or a page with that folder. The XTM uses it so (`src/app.ts`):

  ```ts
  mountLazy(radioFadersStageElement, () => import('../P160.WBSps.ca/web'), (loaded, element) => new loaded.P160View(element).build());
  ```
- **Licence**: Apache 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)). Keep the notices. Ward-Beck Systems is a trademark; the licence does not cover the name.
<!-- /made:reuse -->

- **In another program:** use the crate `wbs-pods`. Its fade laws (`gain`, `targets`, `advance`) are plain functions, with
  no flows, files or threads. The top of [rust/src/lib.rs](rust/src/lib.rs) has an example that runs as a test. The crate
  builds in the workspace of the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap).
- **From a control system:** use the API above, or the same settings as parameters.
- **On the next bucket:** pick `wbs-pod-pod16`, `wbs-pod-pod16-2` … on any input selector.

## Test

<!-- made:test -->
The tests and the procedure by hand: [TEST.md](TEST.md). From the XTM's folder:

```sh
node tools/module-test.mjs P160.WBSps.ca
```
<!-- /made:test -->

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

## MIDI 2.0

The MIDI (Musical Instrument Digital Interface) 2.0 profile is a draft: [midi/README.md](midi/README.md) and
[midi/profile.json](midi/profile.json). `tools/midi2_profiles.py` writes these files. Do not edit them by hand.
The profile is for the Tap plugin `pods`. It lists the `pods/N/…` parameters.

## Install and deploy

- **Audio Tap:** this repository is the submodule `modules/P160.WBSps.ca` of the
  [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap). The crate is `wbs-pods`. In the Tap's
  folder, run `git submodule update --init modules/P160.WBSps.ca`. Then run `cargo build --release`.
- **Run from source (Linux):** run `bash linux/run.sh` in the Tap's folder.
- **Install the Tap:** obey the "Quick Start" steps in the Tap's README.
- **XTM (Ward-Beck XTM console):** this repository is the submodule `P160.WBSps.ca`. Run `npm run build` in the XTM. The
  XTM maintainer publishes the site with `./deploy.sh`.

## Test this repository alone

A clone of this repository is enough: the shared crates come from git. On Linux, first install `libasound2-dev libudev-dev pkg-config`.

```sh
cargo test --locked --manifest-path rust/Cargo.toml
```

## Licence

Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).

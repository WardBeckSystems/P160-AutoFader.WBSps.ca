# Block diagrams: P160.WBSps.ca

Written from `blocks.json` by `tools/block_diagrams.py`; do not edit by hand. Solid lines: audio or data. Dotted lines: side chain or control.

## POD16 AutoFader and its fader module

Read from: [rust/src/worker.rs](rust/src/worker.rs), [rust/src/law.rs](rust/src/law.rs), [rust/src/timing.rs](rust/src/timing.rs), [rust/src/lib.rs](rust/src/lib.rs), [rust/src/api.rs](rust/src/api.rs)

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

| Block | Role | What it does | Parameters |
|---|---|---|---|
| INPUT 1 / 2 | input | Two flows; no rate conversion, different rates are reported | `pods/N/in1` `pods/N/in2` |
| DUCKER INPUT | input | A third flow that keys the ducker | `pods/N/duck_in` |
| KEY DETECTOR | detector | Any sample above -40 dBFS keys; hold 0.5 s | – |
| INPUT / DUCK KEYS | control | Hand keys act in MANUAL: picked input full and the other off; DUCK puts the picked one at half travel and the other full | `pods/N/input` `pods/N/input/N` `pods/N/duck` `pods/N/manual` |
| FADERS 1 / 2 | control | One side fader 0 to 1, or two faders 0 to 1.31 (unity at 1, up to +15 dB) | `pods/N/fader` `pods/N/fader1` `pods/N/fader2` |
| FORCED RELEASE | control | After a take, goes back to the other input when the release time is over (0: never); a key, DUCK or a hand ends the wait | `pods/N/release` |
| REHEARSE | control | While held, the fade goes to the other input; let go, it comes back in at most 0.5 s; the keys and the hands stay as they are | `pods/N/rehearse` |
| FADE TIME | processor | Moves the fader positions linearly: the one that rises over FADE TIME, the one that falls over the time OUT (0.01 to 10 s; 10 ms under a hand), each after its delay; in V one falls before the other rises | `pods/N/time` `pods/N/time_out` `pods/N/delay_in` `pods/N/delay_out` |
| LOG / CROSS / V | processor | LOG and V: 48.1 dB over the travel, off at the bottom; CROSS: gain equals the position | `pods/N/mode` |
| DUCK GAIN | dynamics | Both inputs go down to the half-travel gain in 10 ms and come back over FADE TIME | – |
| FADE GAINS | gain | Each input times its law gain and the duck gain | – |
| SUM | mixer | Input 1 + input 2, plus the ducker input at unity while it keys or the gain recovers | – |
| METERS | meter | Peaks of input 1, input 2, ducker and output | – |
| POD OUT | output | One flow, as wide as the wider input | – |

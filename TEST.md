# Test: AUTOFADER (P160)

Five POD16 stereo faders (shown as AutoFader), each with its FADER next to it.

## Automated test

From a clone of this repository alone: `node test/run.mjs` (it fetches the shell that
[module-interface.json](module-interface.json) names and writes `test/results/`; the guide is "Test a module" in the XTM's
[docs/SDK.md](https://github.com/WardBeckSystems/XTM.WBSps.ca/blob/main/docs/SDK.md#test-a-module)).

Run this command in the XTM ([XTM.WBSps.ca](https://github.com/WardBeckSystems/XTM.WBSps.ca), where this repo is a
submodule):

```sh
node tools/module-test.mjs P160.WBSps.ca
```

The command uses [test/module-test.json](test/module-test.json). It checks these items:

| Check | What it checks |
|---|---|
| Links | Each link in the Markdown and HTML of this repo goes to a file that git tracks, and each `#anchor` goes to a heading. |
| `cargo test -p wbs-pods` (in the checkout of the Audio Tap) | The ids and the flow ids. The three laws (start, end, middle). The side fader. DUCK is a half-way fade. A step for each direction: equal steps give the fade of before. Each time alone (OUT, DELAY IN, DELAY OUT), a key during a delay, an old `pods.json`. The forced release: one way back, ended by a key, DUCK and a hand, the saved input. REHEARSE: there and back, the keys and the hands as before, the 5 s limit, MANUAL off. The devices list (the five POD16s, the first also at `/api/pods#1`). Each registry parameter reads a value, and each set body parses. The recorded blocks. |
| The XTM, headless, on MIXERS → AUTOFADER | Min. 10 modules. POD16 and AutoFader show. Each POD16 has its IN and OUT knobs, REHEARSE and the line of the release. No part is outside its module. No script error. |
| `GET /api/pods` (only when the Tap answers on :8467) | Status 200, JSON with the keys `pods`, `modes` and `time_range` |

Exit 0: each check passed or was skipped. On a failure, the reason is below the summary table. The screenshot is in
the scratch folder.

## Test by hand

Start the Audio Tap (`http://localhost:8467`) and open the XTM.

1. Open MIXERS → AUTOFADER. On a POD16, pick the flows of INPUT 1 and INPUT 2.
2. With MANUAL on, push INPUT 2. Make sure that the fade runs in the FADE TIME, that the lamp above INPUT 2 comes on
   and that the FADER cap moves up. Set MANUAL off. Make sure that the INPUT keys are locked out.
3. Set LOG, CROSS and V, and set FADE TIME from CUT to 10SEC. Make sure that each fade follows that law and time.
4. Push DUCK. Make sure that the input on air goes half way down. Push it again. Make sure that it comes back.
5. Drag the FADER. Make sure that the fade follows your hand. Double-click it (or push an INPUT key). Make sure that
   the POD16 takes the fade back.
6. Send signal to the DUCKER. Make sure that the program goes down while it has signal, and that the DUCKER glows.
7. Music on INPUT 1, a microphone on INPUT 2. Turn OUT to 3 s and IN to 0.5 s, then push INPUT 2. Make sure that the
   microphone is up in half a second and that the music takes 3 seconds to go. Control + click OUT. Make sure that its
   pointer goes back to the place of IN, and that the next fade has one time.
8. Push the bottom screw of a POD16 and hold REHEARSE. Make sure that the output fades to the other input, that the
   INPUT lamps of the keys do not change, and that it comes back within half a second when you let go. Hold it again
   and close the tab. Make sure that the output comes back by itself about 5 seconds after the fade arrived. Set MANUAL
   off. Make sure that REHEARSE is locked.
9. Hold the model number POD16: the board opens. Make sure that the first AutoFader lists its settings too. Set RELEASE
   to 10 and push INPUT 2. Make sure that the drawer counts `BACK TO INPUT 1 IN … S` and that the fade goes back after
   10 seconds, once. Do it again and push INPUT 2 during the count. Make sure that it stays on INPUT 2. Set RELEASE to 0.
10. On the board, set DELAY IN to 1 and push an INPUT key. Make sure that the old input falls at once and that the new
    one waits a second. Set it back to 0.
11. With an older Audio Tap (no `time_out_s` in the answer of `/api/pods`): make sure that OUT and REHEARSE are dim and that
    FADE TIME works.

Last test by hand: not recorded.

## Links

[.github/workflows/links.yml](.github/workflows/links.yml) checks each Markdown link on each push, each pull request
and each week (two at a time; a 429 counts as a pass). To check outside links too, add `--external` to the command
above.

## Test this repository alone

A clone of this repository is enough: the shared crates come from git. On Linux, first install `libasound2-dev libudev-dev pkg-config`.

```sh
cargo test --locked --manifest-path rust/Cargo.toml
```

# MIDI 2.0 profile: P160.WBSps.ca

Draft, under the development manufacturer identifier 7D. Written by `midi2_profiles.py` of the site building tools; do not edit by hand.

## Profile messages (universal System Exclusive sub-ID 2)

| Sub-ID | Message |
|---|---|
| `20` | Profile Inquiry |
| `21` | Reply to Profile Inquiry |
| `22` | Set Profile On |
| `23` | Set Profile Off |
| `24` | Profile Enabled Report |
| `25` | Profile Disabled Report |

## pods (bucket CONSOLE, 3)

Profile `7D 00 00 03 01`. Resources: ResourceList, DeviceInfo, X-State, X-ParameterList, X-Blocks.

Blocks and connections: [BLOCKS.md](../BLOCKS.md).

The order is that of every control protocol of the Tap: the inputs, then the named parameters, then bare numbered controls.

### Inputs (source connected, signal state, level)

| Parameter | Kind |
|---|---|
| `inputs/pods/podN-read-N/source` | text |
| `inputs/pods/podN-read-N/state` | enum |
| `inputs/pods/podN-read-N/level_db` | number |
| `inputs/pods/podN_N-read-N/source` | text |
| `inputs/pods/podN_N-read-N/state` | enum |
| `inputs/pods/podN_N-read-N/level_db` | number |

### Parameters

| Parameter | Kind |
|---|---|
| `pods/N/delay_in` | number |
| `pods/N/delay_out` | number |
| `pods/N/duck` | bool |
| `pods/N/duck_in` | text |
| `pods/N/fader` | number |
| `pods/N/fader1` | number |
| `pods/N/fader2` | number |
| `pods/N/in1` | text |
| `pods/N/in2` | text |
| `pods/N/input` | number |
| `pods/N/input/N` | action |
| `pods/N/manual` | bool |
| `pods/N/mode` | enum |
| `pods/N/rehearse` | bool |
| `pods/N/release` | number |
| `pods/N/time` | number |
| `pods/N/time_out` | number |

An input reads `null` when nothing is connected, `connected` when the Tap does not measure it, `silent` or `active` when it does. A level is given only while the state is `active`.

---
title: Plugins
---

The effects are teleplug plugins (docs/TELEPLUG.md): they have no interface of their own, the
screen is built by teletrack from the parameters the plugin declares. The
factory set is Filter, Delay, Reverb, Chorus, Flanger, Dark Reverb, Plate Reverb, Spring Reverb, Tremolo, DJ EQ, Phaser, Comb Filter, Spatializer and Compressor (native). Chorus, Flanger
and the three named reverbs copy those of the Octatrack:
the MIX of the two is constant-power (the level does not drop halfway, as it does with a linear mix) and the
chorus preserves the stereo of what comes in; the **Flanger** has `DEL` (delay), `DEP` (depth), `SPD` (speed), `FB` (feedback; negative gives the
hollow flanger), `WID` (shifts the phase of the right channel's sweep) and `MIX`; the **Chorus** (from 2 to 10 taps) has the
same six and, like the OT's setup, `TAPS` (how many taps) and `FBLP` (low-pass on the feedback).

- **Dark Reverb**: wide, stereo and with long tails. `TIME` (0.3 to 30 s), `SHVG` (how long the highs last: at maximum,
  as long as the lows; lower down they die away sooner), `SHVF` (where those highs begin), `HP` and `LP` (they filter what comes in),
  `MIX`, `SEND` and, from the setup, `PRE` (delay before the reverb) and `MONO` (from stereo to mono).
- **Plate Reverb** (the Gatebox, approximated): a dense plate with a gate. `TIME`, `DAMP` (soft walls: the higher it is, the
  sooner it dies away), `GATE` (how long it waits before cutting the tail when the input falls below `GVOL`; at `INF` it does not
  cut), `HP` and `LP` (they filter the reverb), `MIX`, `SEND`, `GVOL` and `MONO`.
- **Tremolo**, vintage: `RATE` (0.5 to 15 Hz), `DEP` (how far the volume drops), `WAVE` (`SINE` and `TRI` like the
  valve ones, `SQR` choppy and `OPTO`, the optical one of the Fenders: it rises fast, falls slowly and "breathes"), `SYNC` (one cycle per
  `1/1` … `1/16T` of the tempo, always in time; at `FREE` it goes by `RATE`), `WID` (shifts the phase of the right channel; at 100%
  it goes from side to side), `WARM` (soft saturation and dulled highs, like a valve) and `MIX` (the dry signal with the tremolo; it starts
  at 100). With `DEP` and `WARM` at 0 it changes nothing.
- **Phaser**: from 2 to 10 stages (`NUM`), like the Octatrack's: `CNTR` centre of the sweep, `DEP`, `SPD`, `FB`, `WID`
  and `MIX`.
- **Comb Filter**: a tuned comb filter: `PTCH` the note at which it resonates, `TUNE` ±2 semitones, `LP` dampens the
  resonance, `FB` (negative: an octave down) and `MIX`.
- **Spatializer**: widens the stereo image (or invents one for a mono sample) without harming the mono sum: `INP`,
  `DPTH`, `WDTH`, `HP`, `LP`, `SEND`; `PHSE` inverts the phase of what is added and `M/S` lets you weight centre (`MG`) and
  sides (`SG`).
- **Compressor**: `ATK` (0.5–100 ms), `REL` (50 ms–5 s), `THRS`, `RAT` (1:1 to 1:255), `GAIN`, `MIX`, and `RMS` (what
  it looks at: peaks or energy). With `THRS` at 0 dB it does nothing.
- **DJ EQ**: the equalizer of the mixer channels, for any chain. `LOW`, `MID` and `HIGH` go from 0% (`KILL`: the
  band disappears) to 100% (+6 dB), with 50% (`FLAT`) doing nothing; `XLO` (80 to 800 Hz) and `XHI` (1 to 8 kHz) shift the
  crossovers. With the three bands at 50% it changes nothing.
- **Spring Reverb** (approximated): two springs per side. `TIME`, `HP`, `LP`, `MIX`, `SEND`, `TYPE` (1 almost transparent, 3 very
  springy) and `BAL`.

**The `SEND` switch** (next to `MIX` on the four reverbs and on the Delay) is the Octatrack's `MIXF` = SEND: `MIX`
becomes the send of a mixing console. The dry signal passes in full, `MIX` says how much **goes into** the effect and what comes out of it goes
in full, so when `MIX` is closed the tail (or the echoes) that was already sounding carries on until it dies away on its own, instead of
being cut. It is useful for sending a single hit to the reverb with a lock or a scene. Without the switch, `MIX` is the usual thing:
the level of what comes out of the effect. Not to be confused with the `WET` of the Delay and the Reverb, which removes the dry signal (for return
channels).

A teletrack effect has up to nine controls, so the `BAL` of the Dark and the Plate is not there (to use one of those
reverbs on a return channel, `MIX` at 100 without `SEND` leaves only the reverb). An LFO can move the first eight. Like all the
factory ones, they start with `MIX` at 0: they change nothing until it is raised. Community ones are
`.wasm` files in `~/.telesintesis/plugins/`, which run in a sandbox: a
plugin that hangs or fails is left in bypass and the audio carries on.

```sh
cargo build -p tele-bitcrush --release --target wasm32-unknown-unknown
cargo run --release -p teleplug-wasm --bin teleplug -- install \
    target/wasm32-unknown-unknown/release/tele_bitcrush.wasm
cargo run --release -p teleplug-wasm --bin teleplug -- list
```

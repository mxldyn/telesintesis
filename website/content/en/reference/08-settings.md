---
title: Settings
---

The **CONFIG** button in the top bar, or `⌘;` (also `⌘,`) from any screen (it closes whatever
is open on top), opens the general settings. They do not belong to the
project: they apply to all of them and are saved in `~/.telesintesis/config.toml`. Each change is
applied on the spot (the audio cuts out for an instant when changing interface or
sample rate) and is saved automatically. The version that is running is at the bottom right.

- **Audio output** and **audio input**: the interface for each one (the input can
  be `<none>`).
- **Sample rate**: those the output interface accepts (44.1 · 48 · 88.2 ·
  96 · 176.4 · 192 kHz).
- **Buffer size**: frames per block requested from the interface (`AUTO` = whatever it
  has; 128 · 256 · 512 · 1024 · 2048). Next to it, the one in use and how long it lasts. A larger one
  withstands more load, with more latency. If there are dropouts, the console writes one line per second
  with how many there were, the highest load of the audio thread and the buffer: with a high load, the
  computation does not finish in time; with a low load, a larger buffer is the better choice. The expensive part of
  starting a CPLX voice (positioning and priming the stretcher: several milliseconds if it starts far
  from the beginning of the sample) is done in advance, little by little and with the time left over from each
  block, for the next trig of each track and for its first trig in the coming pattern (the
  requested one, the next one in the chain or the same one with RETRIG): that way they do not all pile up in the block
  in which the pattern returns to step 1 or changes. A CPLX voice that starts unprepared anyway (by
  hand, over MIDI, with an immediate change) spreads that work over the following blocks and
  comes in a few milliseconds late, instead of cutting out everyone's audio. The thread that sends the MIDI runs in real time, like the
  audio one, and the heavy background jobs (stretching samples, reading them) run in the background.
- **Cue**: the pair of physical outputs it leaves through and its level (0–127, 100 =
  unity; click, drag or wheel on the bar).
- **COLOR PALETTE**: the colours of the whole interface. There are nine, each with its swatch:
  graphite (the factory one), petrol, midnight, forest, wine, paper and mist (the two light ones),
  high contrast and monochrome (greys only: there, things are told apart by how bright they are). Above the swatches you read the name of the one in use, or of the one that has the
  focus. Each colour means the same in all of them; this manual names them as they look in graphite
  (what is lit, sky blue; MIDI, violet; loops, coral). The patch bay cables, the colours given to
  patterns and the lights of the APC40 do not change.
- **MIDI CLOCK OUT** (right-hand column): the output ports the composer's MIDI
  clock goes to (24 ppq with start/stop); several can be ticked. A ticked port that
  is not connected stays in the list, so that it can be removed.
- **MIDI CLOCK IN**: the input port through which an outside clock arrives (or `<none>`).
- **TRANSPORT CLOCK**: `INT`, the composer sets its own tempo; `EXT`, it follows the clock from
  MIDI CLOCK IN (the same as the `EXT` button in the bar); `LINK`, it goes with the
  **Ableton Link** session of the local network: all the programs that have it switched on (another
  computer with telesintesis, Live…) share tempo, bar and play/stop, without choosing ports
  or addresses. Whoever presses play starts on the others' next four-beat bar
  (right away if alone); a tempo changed by one changes for all, and whoever joins takes
  the session's. Next to it, it says how many others there are, and the button in the bar changes to read `LNK`
  (lit when someone else is there; a click turns it off). MIDI CLOCK OUT keeps going out.
  Link is GPL v2 (or later).
- **METRONOME OUTPUT**: `CUE`, the click comes out of the cue output (at the cue
  level: only the player hears it, if the cue goes to a different pair from the master); `MAIN`, it comes out
  of the master's pair of outputs, added to the mix after the master fader (its
  volume does not move it and it does not appear on its meters).
- **METRONOME LEVEL**: 0–127, 100 = unity (click, drag or wheel on the bar). It is
  switched on and off with the `CLICK` button in the top bar.
- **VST PLUGINS**: where VST 2 and VST 3 plugins are looked for. `SYSTEM FOLDERS` switches on or off the
  folders where the system installs them (`/Library/Audio/Plug-Ins/VST` and `VST3`, and the same ones
  for the user); `CUSTOM FOLDER` switches on or off a folder of your own, which is chosen with `BROWSE…`
  (the system dialog; only with `CUSTOM FOLDER` switched on). `RESCAN` goes through those folders
  and builds the list of plugins: each bundle is loaded in a separate process, so a broken one or one that
  hangs does not take the program down with it (after 25 s without an answer it is set aside). Below
  it shows how many effects and instruments it found and how many did not load. The list is saved in
  `~/.telesintesis/vst-plugins.toml`: there is no need to scan on every start, only when installing
  or removing plugins. See [VST](/reference/vst).

MIDI ports are opened when something uses them, also while the program is running: a
device plugged in after starting appears in the lists when CONFIG or a machine's MIDI
menu is opened.

`↑` `↓` `←` `→` move the focus, `Enter` chooses, `Tab` moves to the next part and `Esc`
closes. If the saved interface is not connected at startup, the system output is
used (at whatever sample rate it has) and no input; what was saved is not overwritten, so
when it is plugged in again it is used once more.

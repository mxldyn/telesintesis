---
title: Keys
---

**Global**

| Key | Action |
|---|---|
| `space` (or a click on the PLAY / STOP button in the bar) | play / stop |
| `-` `=` / `_` `+` | tempo ±1 / ±10 |
| click on the BPM (in the window) | opens the tempo in large. The wheel over the number moves it: slowly, in steps of 0.1; when rolling, in steps of 0.5 and 1 BPM (it lands on whole numbers); on changing direction or with `⌘` / `Ctrl`, in steps of 0.1 again. A double click on the number (or typing) selects it so you can write it, with one decimal (`111.1`): `Enter` applies, `Esc` cancels. A click outside closes it |
| `nudge −` `nudge +` (in that small window) | while held down, the transport runs up to 3 % slower or faster (with `⌘` / `Ctrl`, 1 %) without changing the tempo; it does not kick in abruptly: it speeds up quickly at first and settles within half a second, and on release it comes back the same way: for lining up by hand what is playing with something outside that is not connected over MIDI (a turntable). While it lasts, the BPM in the bar and the one in the small window show how fast it is running (at 120, `123.6` or `116.4`); on release it returns to its tempo, shifted by however much it was pushed. When following an outside clock (`EXT`) or `LINK` it does nothing |
| `CLICK` (in the window's bar, to the left of PLAY / STOP) | turns the **metronome** on and off: with the transport running, a short click sounds on every quarter note, higher and louder on the first of each bar (of four beats, like the `1.1` in the bar). When on, the button pulses with every quarter note. Where it comes out (CUE or MAIN) and its level are chosen in CONFIG; it is saved for all projects |
| `MIDI IN│OUT` (in the window's bar) | indicators: `IN` lights up for a moment with every message that comes in through the external MIDI ports and `OUT` with every one that goes out to them. Clock and active sensing do not count (they arrive non-stop) |
| `EXT` (next to `MIDI IN│OUT`) | the transport follows the MIDI clock that comes in through the **MIDI CLOCK IN** port (in CONFIG): play, stop, continue, song position and tempo come from outside, and the space bar and the tempo here do nothing. When on, a dot pulses with the incoming clock. With no port chosen, it opens CONFIG at that part. Another click turns it off: the transport carries on from where it was, at its own tempo |
| `1.1` (next to `EXT`) | bar and beat the transport is at (dim when stopped) |
| `CPU` (on the right) | how much of the time of each audio block goes into computing it (the peak, which falls slowly). From 80 % it turns red: around there the dropouts begin. See **Buffer size** in the settings |
| `F1` `F2` `F3` (or `` ` ``) | machine / mixer / routing view; `F1` again = next machine |
| `Shift-Tab` (in the composer, in the window) | opens the **patch bay** (and goes back); in the window `F3` goes there too |
| `\|` | next machine (after the last one, the first): in the machine view it opens it; on the main screen it moves the focus to its thumbnail |
| `Ctrl-S` / `Ctrl-Q` | save / quit |

**teletrack**

| Key | Action |
|---|---|
| `1`–`8` | choose a track; `n` toggles audio (T1–T8) / MIDI (M1–M8) |
| `q`…`i`, `a`…`k` | trigs for steps 1–8 and 9–16 |
| `Q`…`K` (Shift) | focus the step to **p-lock** it (changes go to the step) |
| `Tab` / `Shift-Tab` | parameter page (SRC AMP FX · NOTE ARP CC CHAN) |
| `←` `→` · `↑` `↓` · `PgUp` `PgDn` | choose a parameter · ±1 · ±8 |
| `⌫` / `Del` | delete the parameter's lock / all the step's locks |
| `Enter` (in FX) | next plugin for the chosen effect (Filter → Delay → Reverb → Chorus → Flanger → Dark Reverb → Plate Reverb → Spring Reverb → Tremolo → DJ EQ → Phaser → Comb Filter → Spatializer → Compressor → …) |
| `Shift-←` / `Shift-→` (in FX) | previous / next effect in the chain |
| `m` | mute the track (a muted audio track keeps playing underneath: when unmuted it carries on from where it was) |
| `p` + step | change pattern (at the end of the current one if it is playing) |
| `o` + `1`–`4` | the pattern's part |
| `l` + step | pattern length (1–16) |
| `c` / `v` | copy / paste pattern |
| `z` / `x` + step | choose scene A / B |
| `Z` / `X` | edit scene A / B (changes go to the scene) |
| `,` `.` / `<` `>` | crossfader ∓8 / all the way to A or B (with the wheel: slowly in steps of 1, and faster the faster it turns, up to 6 per turn; with `⌘`, in steps of 8) |
| `Esc` | leave p-lock / scene mode |

**MIDI button** (in teletrack's title bar): a menu with the machine's ports and
its clock. **MIDI IN** marks the ports it receives from and **MIDI OUT** the ones it sends to
(several at once; it is the same as the `F3` routing, and it is saved in the project). **CLOCK SOURCE**
chooses where it takes its time from: `INT` is its own tempo (the **TEMPO** row appears: `−` `+`,
the wheel, or `←` `→`; with `⌘` / `Shift`, in steps of 0.1), and it starts and stops with the composer;
`EXT · COMPOSER` follows the composer (the usual behaviour); `EXT · <port>` follows the clock that comes in
through that port. On switching to `INT` while playing, it carries on from where it was. When it is not following the composer, the bar says so next to the
button (`INT 128.0 BPM`, `EXT Digitakt`). `↑` `↓` and `Enter` choose too; `Esc` or a click
outside closes it.

**teletrack in the window** (the table above is the terminal's). `Tab` goes to the PATTERNS view and, from there, goes back; `Shift+Tab` cycles through the zones: waveform → knobs → sequencer.
**The ROLL has two modes** (`E DRAW` / `SELECT` in its bar, or `e`). In **DRAW** a click places or removes a note. In
**SELECT**, dragging from an empty spot draws a box that selects the notes it touches (`Shift` adds them to the ones
already selected, and `Shift`+click adds or removes one); dragging a selected one moves them all, in time and in pitch, each with its
p-locks. On release, one that lands on an occupied step replaces the one that was there (there is one trig per step); at the edges of the
track's length the whole group stops. `Del` or `⌫` deletes the selected ones and `Esc` deselects them. On audio tracks it is
the same with slices.
In both modes the **row of what is sounding** lights up: the note being played live (with the track's `THRU`
on) or the one the sequence plays, and on audio tracks the slice. If it falls outside the view, a line on that edge points it out.
**`<< ROT` and `ROT >>`** (in STEP and ROLL, or `Shift+⌥+←→`) rotate the trigs of the chosen track by one step, with their p-locks,
in a circle within its length: what goes out one edge comes in the other.
**`Enter` fires RETRIG** (like the button); what `Enter` used to do in each zone (trig, slice, effect plugin, arpeggio
step) has moved to `Shift+Enter`.
Below the steps, each track has a **level slider** for mixing without leaving that view: it moves the track's `VOL`
(the one on the AMP page) and, on MIDI tracks, the velocity (`VEL`). You drag it sideways (a click alone does not make
the level jump; the full width is the full travel) or move it one at a time with the wheel, which works over the whole
track box and not only over the slider. The track whose level you touch becomes the chosen one and, with the AMP page in
view, the cursor goes to its `VOL`: the knob moves together with the slider. The line below shows the value. With the
slider touched (a click on it), `⌫` returns it to its initial value (100).

The light in the corner of each track mutes it (lit, sky blue on audio tracks and violet on MIDI ones = playing; off = muted); **`⌘`+click solos it**: all the others go silent. `⌘`+click on
another one adds it to the group (without removing the first), which is how you build groups of soloed tracks, and on one that is already in it removes it.
The light stays yellow on the tracks in the group and off on the ones the solo silences; when the last one is removed, the
mutes that were there come back (the solo is not saved with the project). In solo mode, a plain click on any of those lights leaves
solo and unmutes everything.
With a track button just touched, **`⌫`** (or `Del`) **resets that track**: it asks below and, with `Enter`, leaves it
as it comes from the factory in the current pattern and part: no sample (audio tracks), no trigs, with the initial parameters,
effects, arpeggio and drawn LFO, and no locks in the scenes. `⌘Z` undoes it. On an audio track with no
sample, a click on the empty waveform opens the sample browser.
`←` `→` change track (the audio ones and then the MIDI ones) in any zone; with `⌥` they do the zone's own thing (another knob, another
step, another slice), and with `Shift` the usual.

The **title bar** shows the pattern (`A01 - NAME`) and controls it. That caption is a button: a click opens
the **pattern sheet**, with everything that belongs to it in rows of switch buttons: the name (a field to type in: click, `r` or
`Enter` on its row), the part (`1` `2` `3` `4`), the length (`AUTO` `16` `32` `64` `128` and, next to them, `-` and `+` one
step at a time; with `⌘`, 16 at a time), the speed (with per-track scale each track has its own: the switch sets it on
all of them, and shows none if they differ), the scale (per track / per pattern), when it changes
and **RETRIG QUANT**: how long `RETRIG` waits before restarting the pattern, with the same marks
as the slices' QUANT (`FREE` = on the next tick, `PLEN` = when the pattern ends, `1` … `256` = the next
mark of that many steps; `-` `+`, `←` `→` or the wheel). The change to the queued pattern happens at the **end** of the pattern, on the next **bar**, on
the next **beat** (it stays in time), **now** (on the spot, in the middle of a beat if need be) or with **JUMP**: on the next beat and without going back to step 1; the sequencer carries on from where it was, and only if the new pattern does not reach that step (it is shorter) does it start from the beginning. With the other rules the incoming pattern always starts from step 1 (the "starts from" row is gone: an older project that changed on the beat keeping its position opens with JUMP). With the keyboard, `↑` `↓` choose the row and `←` `→` its value
(`Shift`: the length 16 at a time); the wheel over a row does the same, and the PATTERNS keys work (`1`–`4`,
`9` `0`, `t`, `c`, `s`). `Esc`, `Enter` or a click outside closes it. `<< PREV ({)` and `NEXT (}) >>` go to the
previous and the next pattern (also with the sheet open) without leaving the bank: on the first and on the last they
stay put. `TAB PATTERNS` (or the `Tab` key) opens the view with all the banks (a double click, or `Enter`, goes to any of them).
Next come **the 16 patterns of the bank that is playing**: a click chooses one (empty ones read dim, the one that is
queued blinks) and a double click on the current one is `RETRIG`, like the one on the thumbnail or the `Enter` key: it
restarts the pattern that is playing (according to its RETRIG QUANT), and its button blinks while it waits for the mark. If the window is
narrow and they do not fit, they are not drawn. While playing, the change is queued according to the pattern's
rule, and each further `}` queues the one after. On moving to a pattern in **another bank**, the audio tracks that were playing are cut off (parts belong to the bank); within the same bank, whatever was sounding plays out. The one-shot buttons (`RETRIG`, previous, next, `D ×2`, `CLEAR`, and the ones
on the thumbnail) light up for an instant when pressed; `RETRIG` blinks while it waits for its mark, and previous or
next while there is a pattern queued in its direction. A slice played by hand that is waiting for its QUANT blinks with a
stripe at the top of the waveform. Each pattern's part is chosen in PATTERNS.

The **SCENES** panel (next to the p-locks) works as on the Octatrack: at the top, the 16 scene numbers (the
one that says `A` or `B` is the one at that end); below, the crossfader between two large buttons, **A** on the
left and **B** on the right, with its scene above it. To send a scene to one end, press A or B and then
its number; the button stays pressed, so you can keep changing that end's scene with other numbers
(`Esc` or the same button releases it). A number without a button only chooses the scene to view and edit its
p-locks (`S PLOCK` makes the knobs write into it). On the left, the shape of the crossfade. With the panel
touched, **`⌘C`** copies the chosen track's p-locks in that scene and **`⌘V`** pastes them over those of the chosen
track in the chosen scene (the ones it had are lost; `⌘Z` undoes it): this is how you move them from one track to another, by choosing
the other track before pasting, or from one scene to another. Those of an audio track cannot be pasted onto a MIDI one, nor the other way round. The terminal
keys (`z` `x` + step, `Z` `X`, `,` `.` `<` `>`) and CC 1 keep working.

| Zone | Keys |
|---|---|
| all | `1`…`9` `0` play: on an audio track they fire its slices 1 to 10 (like a click on the slice); on a MIDI track they are a keyboard, from C3 (`1`) to E4 (`0`) on the white keys, and the note sounds while the key is held · `Caps Lock` (or the `⇪ KEYS` switch in the bar) turns on keyboard mode (on macOS it follows the key's light, on all machines): on an audio track, the `q` … `p` row continues with slices 11 to 20; on a MIDI track, `q` `w` `r` `t` `y` `i` `o` are the sharps (C#3, D#3, F#3, G#3, A#3, C#4, D#4) instead of their shortcuts · `{` `}` previous / next pattern · `Tab` patterns (and back) · `L` samples (browser) · `n` track · `m` mute · `k` PLOCK: take the step to p-lock it · `v` STEP / ROLL / ALL · `PgUp` `PgDn` knob page |
| waveform | `⌥←` `⌥→` slice · `↑` `↓` zoom · `Shift ←→` start · `Shift ↑↓` end · `g` grid menu (2…64) · `o` the slice's loop point · `b` sample tempo · `a` split · `Del` remove · `Shift+Enter` the track fires that slice · `⌘`+click (Ctrl+click outside macOS) adds a slice there · `Shift`+dragging an edge moves it (the shared edge of two adjoining slices moves both) and leaves it on the nearest zero crossing, so that it does not click; an edge is highlighted on hover only with `Shift` held · a click inside a slice plays it (and, with a step taken (`k`), that step now fires it); a click on the slice currently sounding stops it (with a LEN of several slices, what counts is the slice the voice is passing through, not the one that was fired), and on another one moves to that one without cutting · `Shift`+dragging from inside moves it whole, without sounding · inside a slice, `Shift` and scrolling sideways (two fingers on the trackpad) slides it whole, and up or down changes its length by moving the start and the end at once, in opposite directions, with the centre fixed (up makes it bigger, down makes it smaller, with macOS natural scrolling); 4 pixels at a time, with `⌘` 1 at a time. macOS sends a mouse wheel with `Shift` sideways: it slides the slice · wheel zoom (where the cursor is; near the start or the end of the sample, if the view is stuck to that edge, it stays stuck) |
| sequencer | `⌥←` `⌥→` step · `←` `→` `↑` `↓` track (row, in ROLL) · in ROLL, `⌘`+click (Ctrl+click outside macOS) plays that row without touching the sequence: on a MIDI track the note goes out to its destination while the button is held (with the trig's velocity, if the click is on a placed note) and dragging passes through the other rows; on an audio track it fires the slice · `Shift+Enter` trig · `[` `]` page · `Shift ←→` / `Shift ↑↓` length ±1 / ±16 · dragging the track's end marker also changes the length · `t` scale per track / per pattern · `D` duplicate · `⌥`+click on a step fires it as it is, with all its p-locks and without changing it (on a MIDI track the note sounds while the button is held) · `⌘C` copies the step under the cursor (its trig with the condition, the microtiming and all its p-locks) and `⌘V` pastes it over the step under the cursor, on that track or on another of the same kind; to copy a whole **page** you have to select it first (a click on it in the page bar, or `[` `]`: it gets an outline) and `⌘V` pastes it into the page in view (`⌘V` pastes the last thing that was copied: a step, a page, an effect from the FX chain or a scene's p-locks) · `f` follow · `r` ROLL zoom · `e` ROLL in DRAW / SELECT · `Shift+⌥+←→` rotate the track's trigs · p-locks: a click on one in the step's list (or `(` / `)`) selects it, `↑` `↓` (or the wheel) change its value right there (`Shift` ×8), `⌫` or `Del` deletes it and `Esc` deselects it; a click on a row of "P-LOCKS IN" takes you to that step |
| PATTERNS | arrows · `Enter` play / queue · `Shift-Enter` add to the chain · `⌫` drop the last one · `Shift-⌫` clear the chain · `x` chain on / off · `1`–`4` part · `c` when it changes · `{` `}` previous / next pattern · `s` how the next one starts · `r` name · `⌘C` `⌘V` copy / paste · `Shift-Del` clear · `b` another bank · `i` / `e` import / export an Octatrack project |
| browser | typing searches: the list is narrowed to the names that contain what was typed (several words, in any order, ignoring case); `⌫` removes a letter and `Esc` clears the search (another `Esc` closes) · `↑` `↓` · `→` open · `←` back · `Tab` places · `Space` listen through CUE · `Enter` load into the track |

In PATTERNS the grid takes up the full width (each pattern shows its name and, if it has anything in it, its part: `p1`…`p4`).
A click on a pattern (or `f`) opens a drawer with that same sheet, on the side that does not cover it; `save` or `Esc`
close it (changes are applied as they are made) and a double click still picks the pattern to play. In the drawer,
below the sheet, is the chain with its switch: `ON` plays the list in order (each pattern for its number of repeats) and starts over; `OFF` keeps it but
only a single pattern plays. If a pattern that is in the chain is picked by hand, the chain carries on from it.

**Bank names.** Besides its letter, a bank can carry a name of up to 8 letters:
`Shift`+`R` (the bank of the pattern under the cursor) or two clicks on its letter, to the left of the
row, lets you type it; `Enter` or a click elsewhere sets it, `Esc` leaves it as it was and
an empty name goes back to just the letter. It is shown below the letter: when any bank has a name, that
column gets wider and the pads become slightly narrower. It is saved with the project
(`[teletrack.bank_names]`, by letter). Patterns are still referred to by letter and number.

**Several patterns at once.** `Shift`+click selects the range from the last one touched and `⌘`+click adds or removes one,
always within a single bank (a click in another bank starts over with that one). The sheet is titled with the selected ones
(`PATTERNS B01-B10`, `PATTERNS B01,B04,B06-10`) and whatever is changed in it, or with its keys, goes to all of them: fixed
values are the same for all, and length steps are applied to each one from its own value; the name belongs only to the pattern under the cursor.
`CHAIN SELECTION` (or `Shift-Enter`) builds the chain from them, one repeat each, turns it on and starts it from
the first (if it is playing, it comes in as the next pattern); afterwards they are left unselected, with their number in the chain.
A plain click, the arrows or `Esc` leave just one. `CLEAR CHAIN` (or `Shift-⌫`) empties it in one go; `⌫` removes the last one.

Parts (samples, effects, knobs and scenes) belong to each bank: four per bank, and each pattern uses one. That is why
**copying and pasting a pattern** also carries its part. Within the same bank the copy keeps using the same part as the
original (they share it). In another bank, the part is copied to that bank: if an identical one already exists that one is used, and otherwise it goes to
a slot that no other pattern uses (preferably the same number). If all four parts of the destination bank
are in use by other patterns, none is overwritten: the pattern is pasted without its part and a message says so.

On copying and pasting, the pattern's cell says so for a moment: `copied`, `pasted` in green, `no part` in yellow or `no room` in red.

**From one teletrack to another** it is the same: `⌘C` in PATTERNS of one and `⌘V` in PATTERNS of the other. Besides the part, the
thumbnail's knobs travel, and so do the samples it uses (with their slices, tempo and QUANT; those the other already has are not
repeated, and keep the slices they had there) and its VSTs, as separate plugins. If the samples do not fit in the pool nothing is pasted, and a message says so.
It also brings a pattern from another project: copy it, open the other one and paste. What was copied is lost when the program closes.

**Opening a project**: the OPEN button or `⌘O` / `Ctrl-O`. It is a folder browser that starts in the current project's folder
and shows the projects in each one (`↑` `↓`, `Enter` or a click goes in, `⌫` or `←` goes up). It opens in the last folder that was looked at, and `Tab`, `R` or the
RECENT button show the most recently opened or saved projects (they are remembered in `~/.telesintesis/recent.toml`). The project is loaded with the program running (the transport stops). The MIDI ports
of its external machines are opened on the spot; the audio inputs of the external machines are the ones from startup: if the project brings different ones, a restart is needed to apply them.

In the window, shortcuts use **⌘** on macOS and **Ctrl** elsewhere: `⌘C` / `⌘V` copy and paste, `⌘S` saves and
`⌘Q` (or closing the window) quits; there, Ctrl-C no longer closes the program. In the terminal you still quit with Ctrl-C or Ctrl-Q.

On MIDI tracks the keyboard takes up the whole panel (it grows with the window), has the name of each of the track's notes
written on its key (`C4`, `C#4`) and is played with the mouse: the key sounds for as long as it is held down (you can
slide to other keys) and the last one stays as the track's note, or the step's if one is held with `k`. It sounds like a
trig: with the other notes of the chord and, if it is on, with its arpeggio (also with the transport stopped). With
a scale set (`KEY`), the keys that do not belong to it are shown dimmed.

MIDI tracks have six pages, laid out like the Octatrack's:

- **NOTE**: `NOTE`, `VEL` and `LEN` (in ticks as on the OT and shown in steps: 6 ticks = one sixteenth-note step, whatever the track's speed; at maximum, `∞`, the note lasts until the next trig), and up to three more
  notes to build a chord, `NOT2` `NOT3` `NOT4`: they are distances from NOTE in semitones (−64 to +63, `OFF` = silent), so
  moving NOTE makes the whole chord follow it. `TRAN` transposes everything the track sends and `LEG` is legato: the
  note that was sounding is released after the new one is attacked (a monophonic synth ties them) instead of before.
- **ARP**: the arpeggiator. The `ARP` switch turns it on; `MODE` is the order in which it runs through the chord (`TRUE` as the
  notes were entered, `UP`, `DOWN`, `CYCL` up and down, `SHFL` random without repeating until all have been played, `RND` random);
  `SPD`, every how many ticks a note comes out (6 = sixteenth notes, 12 = eighth notes; the note value is shown next to it); `RNGE`, how many
  octaves it covers (each pass goes up one and on reaching the top it starts over); `NLEN`, how long each note lasts, in the
  same unit as `LEN`; `LEN`, how many steps its sequence has (1 to 16). The arpeggio lasts as long as the trig's note (`LEN` on the
  NOTE page). `KEY` and `SCALE` bring the notes into a scale: the root (`OFF` = none) and the type, the twelve from
  octamax (`MAJ MIN DOR PHR LYD MIX LOC BLU PHD MEL OCT HIR`, with its same table). As on the OT, the scale and the
  transposition apply to all the notes of the track, whether or not the arpeggiator is on.
  Below the knobs is the **arpeggio sequence**: one column per step with how far that step shifts the note, in
  semitones. It is drawn with the mouse (a click, or a stroke dragging sideways; the wheel moves one semitone at a time and reaches
  ±24, more than what is shown) and the box below each step, which shows its value, turns it off or on: off is
  a rest. `<< ROT` and `ROT >>` rotate it and `CLEAR` sets it to zero. `Shift+Tab` enters it with the keyboard: `⌥←` `⌥→` the
  step, `↑` `↓` the semitone (`Shift` = octave), `Shift+Enter` turns it off or on, `Shift ←→` rotates, `⌫` sets the step to zero and
  `Shift ⌫` clears everything. While playing, it shows which step it is on. The sequence belongs to the part, like the knobs.
- **CC**: two controllers (`CC1#` `CC2#`) and their values.
- **CHAN**: where everything goes. `CHAN` is the channel (`OFF` = the track sends nothing), and `BANK`, `PROG` and `SBNK` are the bank
  (CC 0), the program and the sub-bank (CC 32), from 0 to 127 as on the OT; `OFF` sends nothing. They are sent when they are changed,
  every time a pattern with a different part comes in, on pressing play (before the first note), and when
  a MIDI output of the machine is connected (at startup, on opening the project or on ticking MIDI OUT); the bank is always sent with the program
  right behind it, which is what makes it take effect. With a step held (`k`) they can also be p-locked.

**The MIDI output switch** (next to the `MIDI` button, in the machine's top bar and in the bottom row of
its thumbnail; it is the same one) shuts off all of the machine's MIDI at once: when off (red border) **no** message goes out
(no notes from the sequence or played by hand, no controllers, no banks, no programs) and the MIDI tracks are shown silenced,
without touching each one's mute. Closing it cuts the notes that were sounding; opening it sends the
banks, programs and controllers again, before the first note. It is saved with the project: one saved with the switch
closed sends nothing when opened, not even the initial programs. MIDI clock does not go through here: it belongs to the
composer (it is turned off in CONFIG).

The SRC page of audio tracks also has:

- **RATE**: speed, from −64 to +64 (+64 normal, 0 stopped, negative backwards). It is tracked while the voice is sounding:
  knob, scenes and crossfader change it live.
- **PTCH** is also tracked while the voice is sounding (except in `CPLX` mode, where it applies from the next trig).
- **MODE**: what RATE does. `PTCH` is like a tape (speed and pitch together). The other four are timestretch:
  the sample follows the project tempo (according to its own tempo), RATE changes the speed without touching the pitch and PTCH
  changes the pitch without touching the duration.
  - `CPLX`: spectral, for full loops with drums and harmony. It is computed separately (see below). It keeps the
    tempo exact (a long loop does not drift off the grid); in exchange, depending on the tempo ratio, the sample may sound
    up to 3.4 cents flat.
  - `BEAT`: by hits, for drums and percussion. Each hit sounds as it is, in its new place; the hits are the
    slice starts of the sample, if it has any, and otherwise the ones that are detected.
  - `TONE`: aligned granular, for vocals, basses and lines with a clear pitch.
  - `TEXT`: texture granular, for pads, ambiences and noise; it holds up under heavy stretching and freezing (RATE 0).
  BEAT, TONE and TEXT run in real time: they sound right from the first hit and follow RATE live, also
  backwards.
- **LEN**: how much plays, measured in slices. `1` (the initial value, the knob at centre) is the whole slice: it reaches its
  end and finishes. To the right it adds the slices that follow (`2`, `3`, … up to `64`): they play straight through, from the
  start of the first to the end of the last. Backwards (REV or negative RATE) the chosen slice is where it starts, from
  its end, and LEN adds the ones **before** it, which is the direction it travels. To the left it shortens it, in 64ths of the slice (`1/2`, `1/4`, `3/64`…;
  `0` plays nothing). A sample without slices (or a track without SLIC) counts as a single slice: LEN only shortens it.
- **DIR** (FWD / REV / PING, back and forth) and **LOOP**, with three positions:
  - `AUTO` (the initial one): only a slice that has its **loop point** defined loops (see below). The voice
    plays from the start of the slice, reaches the end and repeats from the loop point, until the envelope or
    the next trig cuts it. A slice without a loop point plays once and finishes. With LEN greater than 1,
    all the slices it counts are played, whether or not the ones along the way have a loop point, and the voice keeps looping only
    in the **last one it reaches**, if that one has a loop point; if it does not, it ends there. Backwards (REV or negative
    RATE) it starts from the end and the last one it reaches is the first of the stretch; with PING it goes back and forth inside
    the loop.
  - `ON`: always loops. From the loop point of the last slice, if it has one; if not, the whole stretch (what
    LOOP used to do: older projects sound the same).
  - `OFF`: never, whether or not the slices have a loop point.

  With LEN less than 1 the voice does not reach the end of the slice, so its loop point does not count (with `ON` it repeats
  the piece). The waveform shows all of this: the stretch that is going to play, and, lighter, the piece where it keeps
  looping.

**The loop point of each slice.** Each slice may (or may not) have a loop point, anywhere inside
it; the loop always runs from that point to the end of the slice. It is shown on the waveform as a dotted line with an
`L` and a band up to the end of the slice. To set it:

- **`O LOOP`** in the waveform bar (`o`): a menu with the loop point of the selected slice, as a fraction of the
  slice: `START` (the whole slice), `1/8`, `1/4`, `1/3`, `3/8`, `1/2`, `5/8`, `2/3`, `3/4`, `7/8`, `15/16`, and
  `OFF` to remove it. They are exact points: `1/2` repeats exactly the second half. With `Shift`+click, the same point
  is set for all the slices of the sample. The button shows that of the selected slice (`O LOOP 1/2`, `O LOOP —`).
- **`Shift`+`⌘`+click on the waveform** (`Shift`+`Ctrl` outside macOS): the slice there loops from where
  the click landed (at the nearest zero crossing). On an `L`, it removes it.
- **`Shift`+dragging the `L`** moves it, like a slice edge.

**Without slices**, the loop point belongs to the **whole sample** (for example, a freshly recorded take): `O LOOP` and
`Shift`+`⌘`+click work the same way, with the fractions measured over the whole sample, and the loop runs from that point to
the end. It is saved next to the audio. As soon as the sample has slices, each slice's points take over. (The `L` of the
whole sample cannot be dragged yet: it is moved with another `Shift`+`⌘`+click.)

The point is stored as a fraction of the slice: if its edges are moved later, it stays in the same proportion (the
half is still the half). It goes in the `.tele` next to the audio, together with the slices. The loop wrap does not
click even if it does not fall on a zero crossing: in PTCH/TAPE mode the jump is smoothed over 3 ms.

The FX page is the track's effect chain (sample → up to 4 effects → output), drawn as nodes: a click
on a node selects it and shows its knobs in the box below; another click opens the menu to change the
plugin; **×** removes it (the ones after it shift along, with their p-locks) and **+** adds one at the end. Each node has its
**switch**, the light to the left of the ×: one click (or `o` with the focus on the node) turns the effect off and another turns it on.
When it is off, the sound passes straight through and the effect stays in the chain with its knobs, p-locks and scene locks, with its
name in grey; its tail is cut when it is turned off and does not come back when it is turned on. It belongs to the part (it is saved with the project) and
travels with the effect if the effect is dragged. **Dragging a
node** moves it to another place in the chain: while it is being dragged, a mark shows which two it will land between. Each effect
takes its knobs, its p-locks, its scene locks and the LFOs that move it along with it, and keeps sounding without a break (the
tail of a delay or a reverb is not lost); the same goes for the ones that shift when one is removed. With the focus on the node (a
click on it, or `Shift ←→`, which goes to the previous or next effect: its corners get marked), **`⌫`** also
removes it, but asks first: `Enter` confirms and any other key leaves it; `⌘Z` undoes it. With the focus on a
knob (a click on it or `⌥←→`), `⌫` still resets it to its initial value. With an effect selected in the
chain, **`⌘C`** copies it (the plugin and how its knobs are set in the part; p-locks and scene locks do not travel)
and **`⌘V`** pastes it into whichever track you are on, in this pattern or another: it goes in as one more effect, right after
the one selected in the chain (the ones after it shift one place), without overwriting any, and it stays selected. If it is pasted
from another page (SRC, AMP…), where none is selected, it goes at the end. If the 4 places on that track are already taken, nothing is pasted and the
line at the bottom says so. The filter also shows its
response curve (20 Hz to 20 kHz), which follows the knobs, and **SLOP** chooses the slope: 12 or 24 dB per octave (it starts at 24). The delay has one time per
channel (**TM L**, **TM R**) that snaps to the musical fractions (1/16, 1/8, 3/16, 1/4, 1/3, …) when dragged and,
between one and the next, shows the milliseconds at the current tempo; with **SYNC** the two knobs move together.
**MODE** says what happens when the time changes (TAPE glides and changes the pitch, JUMP jumps, FADE crossfades) and **PING**
bounces the echo from one channel to the other. An effect's switches and options are drawn as toggles and
buttons. The sequencer
stays underneath, with its three views; if the 16 tracks do not fit in ALL, the ones around the selected track are shown.

The AMP page has the volume envelope, an ADSR with HOLD: **ATK** (rise), **HOLD** (how long it stays at
full level; at maximum, the whole sample), **DEC** (fall to the sustain), **SUS** (the level it falls to; 0 = it dies away) and
**REL** (how long it takes to die away from the sustain: at 0 it cuts off on arrival, at maximum —INF— it sustains without
end), plus VOL and PAN. Next to ATK, DEC and REL there are three boxes with the shape of that slope: **LIN** (straight), **EXP**
(when falling it drops quickly and leaves a tail; when rising it starts slowly) or **LOG** (when falling it holds up high and drops at the end;
when rising it gets there quickly). A new trig on the track cuts the previous one. All the knobs act on the voice that
is sounding. The resulting curve is drawn alongside, with a cursor that runs along it. A double click on a knob, or
the delete key, resets it to its initial value.

**Double click on the figure** of any knob (teletrack's, the effects' and the channel's in the composer)
lets you type the value: `12.5`, `6k`, `-7`, `L 50`, `C#3`, `FWD`… It goes to the closest value among those the knob can
show (an identical name wins); `Enter` or a click outside confirms it and `Esc` leaves it as it was.

While playing, a **progress bar** from side to side, just above the shortcuts line, shows how far the
pattern has got through its total length: green and, past 75 %, red and blinking (twice per quarter note) because it is about
to start again.

All of them accept p-locks. The **tempo of each sample** is guessed from its duration (`BPM ~120.0` is shown in the
waveform bar) and can be set: `]` doubles it, `[` halves it and the wheel over the chip
moves it by 1 BPM (`⌘`+wheel, by 0.1). A tempo set by hand is saved in the sample's `.tele`.

`■ STOP`, in the waveform bar, cuts the sample that is sounding on the track (and whatever was waiting for its QUANT).

**`I INPUT`** (or `i`), in the same bar, mixes inputs of the audio interface (the one chosen in CONFIG) with the
audio track: a click on a number turns it on or off, with one it sounds in mono and with two in stereo (the first on the
left); a third replaces the oldest and `—` removes them. It also works on a track with no sample. The input is
summed before the track's effects (it goes through them, and through its volume, pan and mute) and the **INP** knob on the AMP
page is the mix between the track and the input (0 % only the track, 100 % only the input), constant-power so that
the level does not drop halfway; like the other knobs, it can be p-locked and carried in the scenes. The chosen
inputs go in the part, like the sample, and the button shows which they are (`IN 3`, `IN 3+4`). With an input chosen, the
header of the track's card (at the top, where its name is) becomes a meter of what is coming in, before INP: from
-48 dB to 0 dB, green, yellow from -12 and red from -3, with a smooth fall like a needle.

The buttons in the **waveform bar** open a menu hanging from them (a click outside, `Esc` or the same
button closes it):

- **GRID** (`g`): splits the sample into 2, 3, 4, 5, 8, 12, 16, 24, 32, 48 or 64 equal slices. Click on one, or the
  arrows and `Enter`.
- **LOOP** (`o`): the loop point of the selected slice (see "Each slice's loop point").
- **BPM** (`b`): the sample's tempo in a small window like the project's, only smaller: the wheel over the number
  moves it, a double click (or typing) lets you write it and `Enter` applies. Next to it, `÷2` and `×2` (also `[` `]`) and
  `~ AUTO`, which goes back to the guessed one.
  When the tempo changes, the slices shift in proportion: each edge stays at the same musical time
  counted from the beginning (with double the BPM, at half). Whatever ends up past the end is trimmed or dropped.

What it says alongside, `zoom ×4`, is how far the waveform is zoomed in (`×1` = the whole sample).

CPLX mode (the `timestretch` crate) does not run on the audio thread: the stretched versions are made separately and
kept in a cache. The first time a combination of tempo, RATE and PTCH sounds, it is not there yet: it is
heard like tape, with the right duration, and on the next pass it already sounds stretched (the waveform bar
shows `CPLX ok` / `CPLX …`). Limits of the algorithm: tempo between 1/32 and 4×, ±24 semitones. The versions already made stay on disk, in the folder
`name.wav.tele.cache/` next to the audio and its `.tele` (the 12 newest per sample), so when the project is reopened
they do not have to be computed again. That folder can be deleted without losing anything.

All tracks (audio and MIDI) also have the **TRIG** page, with what belongs to each trig. On the left, `COND`, the
condition for it to fire, with the Octatrack's conditions. The buttons at the top come in groups of pairs (a condition and its
negation): `ALWAYS`, `1ST` / `!1ST` (the first pass of the pattern), `PRE` / `!PRE` (depending on what happened with the previous
condition on this track), `NEI` / `!NEI` (the same with the track above) and `FILL` / `!FILL` (there is no fill mode: the
first never passes). The `A:B` ones are chosen in two steps: `EVERY` (every how many laps, from 2 to 8) and `LAP` (on which one
it fires; only those that fit in the cycle can be chosen). A strip draws the cycle, with the laps where it fires
filled in, and a sentence says it in words ("fires on lap 6 of every 8"). The `PROB` knob is only for probability (from
`1%` to `99%`; at the bottom stop, `ALWAYS`). On the right, `MICRO`, the
microtiming, with its knob and a ruler beside it: the tall line in the centre is the grid, the small lines are 24ths of
a step and the medium ones, the halves; the mark shows how far the trig is shifted (up to 23/24 of a step earlier or later) and
can be dragged. With a step held (`k`) they are written as a p-lock of that trig; without one, they apply to all the trigs on the
track. A step with p-locks but no trig does not fire: it changes what the sounding voice follows live. The fine tuning of
the audio tracks, `FINE` (±50 cents), is in SRC, next to `PTCH`.

The **LFO** page (also on all tracks) has one column for each of the track's three LFOs, like the
Octatrack's. In each one: `SPD` and `DEP` (speed and depth, with p-locks and scenes), `PHS` (at which point of its cycle
the wave starts, from 0° to 357°), `DST` (a list with the parameter it adds to: those of SRC and AMP, those of its effects
or, on the MIDI tracks, note, velocity, length, chord, TRAN, the two CCs and the arpeggio; `—` = none), `WAV` (another list:
`TRI SAW SQR EXP RMP RND`, their inverted versions `ITRI`… and the eight drawn ones `T1`–`T8`), `MUL` (buttons: multiplies the
speed, from x1 to x64) and `TRG` (buttons: what it does with trigs; `FREE` carries on regardless, `TRIG` starts again,
`HOLD` stays fixed at the value of the moment, `ONE` and `HALF` do one cycle or half and stop, and `S.TRG` `S.ONE` `S.HLF`
do the same with the start of the pattern). Next to the list of waves, a box draws the selected wave, shifted
by whatever `PHS` says; with the transport running, a dot travels along it and marks where the wave is at each moment. If it is a `T`, it is drawn right there with the mouse (16 steps from −127 to 127; near the centre it stays at
zero), and `RAMP` sets all the steps to ramp towards the next one or removes the ramps, and `CLEAR` leaves it at zero. Each track has
its `T` (the one with its number), and any track of its kind, audio or MIDI, can choose it.

They always follow the tempo: an LFO does SPD × MUL / 128 cycles per bar (SPD 32 with x4 = one per bar). With `DEP` 127
it reaches from one end of the destination to the other. LFO 3 can move the speed and depth of 1 and 2, and 2 those
of 1. A CC moved by an LFO is sent every time it changes, not only with the trig.

`.wav` and `.aif`/`.aiff` files are loaded (PCM from 16 to 32 bits, and float). Samples of more than 8 million frames (about
3 minutes at 44.1 kHz) are not loaded into memory: they are read from disk while they play, so a project with hours of
audio opens quickly. Those cannot be stretched with `CPLX` (they sound like tape); `BEAT`, `TONE` and `TEXT` do work. A
pool file that is missing leaves its place silent and gives a warning in the message bar.

`tools/ot2tele/ot2tele.py <OT project> <AUDIO folder> <output folder>` converts an Octatrack project
(banks, patterns, parts, audio and MIDI tracks with their arpeggiators, slices) into a `.teleproj`; it does not copy audio: the
pool points to the files where they are and the slices go into the `.tele` files next to them. With `--dry` it only reports.
The scenes of each part are brought in as scene locks of the audio tracks (pitch, rate, STRT, LFO, AMP, VOL and XVOL,
the filter, the delay and the reverb), along with which ones are on A and B; `ot2tele.py <OT project> <AUDIO folder> --scenes-into
<.teleproj file>` adds them to an already imported project, without touching anything else (it leaves the original as `.bak`).

Each sample's slices are saved automatically in `name.wav.tele`, next to the audio. The browser's preview
goes out through the CUE output: the physical pair and the level are chosen in the [settings](/reference/settings).

**teledrumz** (drum machine with 16 pads, with synthesis and a sample on each)

| Key | Action |
|---|---|
| `1` `2` `3` `4`, and with `⇪` also `q w e r`, `a s d f`, `z x c v` | play the pads, in the order you see them |
| `←` `→` · `⌥←` `⌥→` | pad · step under the cursor |
| `↑` `↓` (with `Shift`, by 8) | moves the last knob touched; with none, changes row of pads |
| `Shift-Enter` · `j` | adds or removes the step's trig · lock trig (only changes parameters, no hit) |
| `k` | holds the step to p-lock it: the knobs write to it. `k` or `Esc` releases it |
| `⌫` | removes the lock of the last knob; if it has none, clears the step. In scene, removes the change or clears the scene |
| `s` | scene mode · `Esc` goes back to play |
| `l` | samples |
| `v` | STEP / ALL 16 view |
| `[` `]` · `f` | page · follow what is playing |
| `{` `}` · `Tab` | previous / next pattern · PATTERNS view (`n` renames, `⌫` clears) |
| `m` · `e` · `g` | mute the pad · FILL · record |
| `Enter` | the sequence goes back to the start |
| `,` `.` | octave of chromatic mode |
| `⌥⇧←` `⌥⇧→` | shifts the track's trigs by one step |
| `⌘C` `⌘V` | copies and pastes the step; in scene, the scene; in PATTERNS, the pattern with its kit and its samples |

With the mouse: a click on a pad plays it, louder the higher it is. A click on a step adds or removes it, and dragging up or down
changes how hard it is. The knobs are dragged (with `⌘`, finely), turn with the wheel, and two clicks assign them to one on the
thumbnail or take them back to their initial value (with a step held, they remove the lock).

- **Pads**: 1 is at the bottom left. Modes: `play`, `mute`, `chromatic` (16 notes of the chosen one), `16 vel` (16 levels) and `scene`.
- **Sound**: each pad adds up a synthesis model (`syn`, eight knobs that change with it) and a `sample`; both go through the filter
  (seven types), the envelope, the `ovr` and an LFO to any parameter. `choke` (1-4) groups pads that cut each other off. The delay and
  the reverb (`sends`) belong to the kit.
- **Models**: 32, and six more ending in `v1`: those of the first teledrumz.
- **Sounds**: 22 from the factory. Your own are saved in `~/.telesintesis/teledrumz.presets` and are there in every project. They don't carry the sample.
- **Samples**: up to 127 per project. A file dropped on a pad is loaded into it.
- **Kits**: up to 128 per project, eight from the factory. A kit is the 16 sounds, the delay and the reverb, the 16 scenes, the sides of the crossfader and the eight knobs of the
  thumbnail. Each pattern picks one, and several can share it.
- **Scenes**: they keep whatever parameters are moved in them, from any pad. The crossfader goes from the one on `A` to the one on `B`; anything
  that is not continuous (types, waveforms) changes half-way.
- **Patterns**: 128 (A01–H16), up to 64 steps, with swing, accent, euclidean spread and per-track length and speed (`per track`).
  Each step has a level, a note, a length, microtiming, probability, a condition and a retrig; `fires` says what starts with it (the
  synthesis, the sample, the filter envelope, the LFO).
- **Recording**: the hits with how hard they were, the notes of chromatic mode and the knobs (as p-locks). `quantize` takes them to the step.

Projects made with the previous teledrumz open and sound the same: its eight tracks go to the pads bd, sd, cp, ch, oh, lt, ht and cb.

**telefemme** (four-operator FM synthesiser, 16 tracks and 16 voices)

| Key | Action |
|---|---|
| `←` `→` · `⌥←` `⌥→` | track · step with the cursor |
| `Shift-Enter` · `j` | adds or removes the step's trig · lock trig (only changes parameters, no note) |
| `k` | holds the step for p-locks: the knobs write on it, and the notes you play stay on it. `k` or `Esc` lets go |
| `↑` `↓` (with `Shift`, by 8) | moves the last knob touched |
| `⌫` | removes that knob's lock on the step; if there is none, empties the step |
| `v` | STEP / ROLL / ALL view |
| `[` `]` · `f` | page · follow what is playing |
| `{` `}` · `Tab` | previous / next pattern · PATTERNS view |
| `l` | presets (`⌫` on one of your own deletes it, after asking) |
| `m` · `e` · `g` | mute the track · FILL · record |
| `Enter` | the sequence goes back to the start |
| `1`…`0`, and with `⇪` also `q w r t y i o` · `,` `.` | play notes (white and black keys) · octave |
| `⌥⇧←` `⌥⇧→` | shifts the track's trigs by one step |
| `⌘C` `⌘V` | copies and pastes the step, the chosen notes in the roll or, in PATTERNS, the pattern |
| `i` | import from a Digitone (see **Digitone: import projects and sounds**) |

With the mouse: a click on a step adds or removes it and dragging paints; `⌘`-click only selects it; `⌥`-click auditions it;
`Shift`-click adds a lock trig. Knobs are dragged (with `⌘`, finely), turn with the wheel, and a double click assigns them to
a knob of the thumbnail or takes them back to their factory value (with a step held, it removes the lock). The points of the envelopes, the filter and the algorithm can be dragged.

- **Engine** (FM TONE): `c`, `a`, `b1` and `b2` are the ratios of the operators; A modulates with its envelope (ENV A) and
  group B with its own (ENV B). Eight algorithms; in the drawing, the filled boxes are what you hear at outputs X and Y, and the
  orange loop is the operator that feeds back. `harm` adds harmonics (negative, to C; positive, to A and B1), `dtun` detunes A
  and B2 (barely up to the middle; at 127, the ratio of A rises by 0.5 and that of B2 by 0.75), `mix x-y` blends the two outputs. `2/2` shows the offsets, the key tracking and the envelope delays. `lev` is how much an operator modulates, not how loud you hear it: in algorithms 7 and 8, the volume of A and B
  follows only their envelope.
- **Filter**: `multi` (from low-pass to high-pass with `type`) or `lp4`, its envelope, and before or after it (`b-w pre` /
  `post`) a band set with `base` and `wdth`. **Amp**: `adsr` or `ahd`. **Fx**: overdrive, bits and sample rate.
- **LFO**: three per track, to any parameter of the sound; `bpm` ties them to the tempo.
- **Sends**: the machine's own delay, reverb and chorus, one of each for the whole pattern (`edit`). Each track sends its share. In the
  delay and the reverb, `lpf` counts from `hpf`, like `wdth` from `base`: if together they reach 127, the highs go through whole.
  `fdbk` at 64 repeats just as loud; above that, the echoes grow.
- **Patterns**: 128 (A01–H16), each with its 16 sounds, up to 128 steps, and length and speed per track
  (`per track`; `master` is how often they all start over). `change` says when the requested pattern comes in.
- **Trigs**: up to eight notes per step, each with its velocity, length and microtiming; condition (FILL, PRE, NEI, 1ST, LST, A:B;
  another click inverts it), probability and retrig.
- **Copying patterns**: `⌘C` and `⌘V` in PATTERNS, within a telefemme or from one to another; they go with their sounds, their effects and the thumbnail's knobs.
- **Presets**: 26 from the factory. Your own are saved in `~/.telesintesis/telefemme.presets` and are there in every project.
- **On the thumbnail**: the sixteen keys are the steps, or whatever PRESET, MUTE, KEYS, TRK, PTN and BANK choose: with TRK they choose
  the track and with MUTE they mute it.
  On the keyboard, `a`…`k` and `z`…`,` are those sixteen, and `1`–`8` mute.
- **The thumbnail's eight knobs** (`a`…`h`) move whatever you assign to them from any track, and stay put when you choose another one. In
  the window, a double click on a knob opens the list of the eight: a click on a row assigns it (on the one that already has it, lets it
  go) and the last one takes the parameter back to its initial value. The assigned one carries its letter beside it; on the thumbnail it
  shows the name, the value and the number of its track. A parameter goes on only one. They belong to each pattern: they change when it changes, and go with it when it is copied. With a step held,
  those of the chosen track write to it, and the double click in the window removes the lock. They are saved with the pattern (`macros`); those of a 0.1.3
  project, which applied to all, go to the patterns with something in them and to the chosen one.

Projects made with the previous telefemme open and are converted; the sound may change slightly.

**teletaur** (monophonic bass synthesiser)

| Key | Action |
|---|---|
| `←` `→` | step with the cursor |
| `Shift-Enter` · `j` | adds or removes the step's note · lock trig (only changes parameters, no note) |
| `a` · `s` | accent · slide of the step |
| `k` | holds the step for p-locks: the knobs write on it. `k` or `Esc` lets go |
| `↑` `↓` (with `Shift`, by 8) | moves the last knob touched; with none, the step's note (with `Shift`, by octaves) |
| `⌫` | removes that knob's lock on the step; if there is none, empties the step |
| `v` | STEP / ROLL view |
| `[` `]` · `f` | page · follow what is playing |
| `{` `}` · `Tab` | previous / next pattern · PATTERNS view |
| `l` | presets (`⌫` on one of your own deletes it, after asking) |
| `m` · `e` · `g` | mute · FILL · record |
| `Enter` | the sequence goes back to the start |
| `1`…`0`, and with `⇪` also `q w r t y i o` · `,` `.` | play notes (white and black keys) · octave |
| `⌥⇧←` `⌥⇧→` | shifts the sequence by one step |
| `⌘C` `⌘V` | copies and pastes the step or, in PATTERNS, the pattern |

With the mouse: a click on a step adds or removes it; `⌘`-click only selects it; `⌥`-click auditions it; `Shift`-click adds a lock trig.
Knobs are dragged (with `⌘`, finely), turn with the wheel, and a double click assigns them to a knob of the thumbnail or takes them back to
their factory value (with a step held, it removes the lock). The points of the filter and the envelopes can be dragged. In the roll: a click
draws a note, and dragging before letting go stretches it; dragging a note moves it (with `⌥`, copies it), dragging its end changes its length and,
up to the next one, ties them with a slide; a double click deletes it; `⌘`-click auditions the pitch.

- **Oscillators**: two, from saw to square with no jumps (`wave 1`, `wave 2`). `freq 2` shifts the second by up to two octaves, in semitones, and `beat`
  detunes it by up to half a semitone. `hard sync` restarts it with the first; `note sync` makes both start together on each note. The **sub** is a
  sine or a square, one or two octaves below the first. `octave` shifts everything.
- **Glide**: `lcr` always goes at the same speed, `lct` always takes the same time and `exp` starts fast and arrives slowly. With `legato`, only between tied notes.
- **Bend**: how many semitones the keyboard's wheel goes down (`▾`) and up (`▴`).
- **Mix**: the two oscillators, the sub, noise and `ext`, what comes in from outside. Connect it with `input` or in the patch bay (`AUDIO IN`): another machine,
  or a pair of the interface, in mono. It goes through the filter and the volume envelope: you hear it while a note sounds.
- **Filter**: low-pass, 24 or 12 dB per octave, which whistles on its own with `reso` all the way up. `env` is how much its envelope moves it (negative
  closes it), `key` how much it follows the note, `vel` how much it depends on velocity, and `drive` saturates before it.
- **Envelopes**: `legato` does not restart them between tied notes, `each` triggers them on every note from where they are, and `reset`, from zero.
- **LFO**: triangle, square, saw, ramp, random (`s&h`) or the filter envelope (`env`), to pitch and filter. `bpm` ties it to the tempo; `vco 2 only` leaves the pitch of the
  first alone; `key trig` restarts it on every note. Without that it keeps running in silence too.
- **Output**: volume, how much it depends on velocity, saturation, and the **priority**: with several keys down, whether the lowest, the highest or the last one sounds.
- **Patterns**: 128 (A01–H16), each with its own sound and its thumbnail's knobs. Up to 64 steps, with speed, swing and `change`, which says when the requested pattern comes in.
  `⌘C` and `⌘V` in PATTERNS copy them, also from one teletaur to another.
- **Each step**: note, velocity, length, microtiming, condition (another click inverts it), probability and retrig. The **accent** is louder and opens the filter further; the
  pattern's `accent` says how much. The **slide** holds the note until the next one and moves to it with the glide.
- **Recording**: what you play is written with its velocity and length; what you play legato, with a slide. `quantize` takes it to the step.
- **Presets**: 28 from the factory. Your own are saved in `~/.telesintesis/teletaur.presets` and are there in every project.
- **On the thumbnail**: the sixteen keys are the steps, or whatever PRESET, KEYS, PTN and BANK choose. On the keyboard they are `a`…`k` and `z`…`,`. The cutoff has its own knob; the other eight
  (`a`…`h`) move whatever you assign to them, with a double click in the window, and belong to each pattern.

Projects made with the previous teletaur open and sound the same: its sound goes to each of its patterns.

**The project's machines.** A new project starts with just one, an empty teletrack. `+ ADD MACHINE` (the small button
in the bottom right corner of the canvas; click, or `Enter` on it) opens a list of types —teletrack, teledrumz, telefemme, teletaur— and the one you choose is added and comes in through the first mixer
channel that has no input and is not a send return. There can be up to six at once and more than one of the same type
(`teletrack-2`…, each with its own file and its own channel). To remove one, select it on the canvas and press `Backspace` or `Del`: it asks for
confirmation (`Enter` or `y` deletes, `Esc` or `n` cancels), leaves its channel without an input and removes its MIDI routes. A click on a thumbnail's header only leaves it selected (two in a row open it); with one selected, `⌘D` duplicates it: a new
machine with everything the original has, on the first free channel and with the volume, pan and sends of its channel. The
thumbnails are all the same size, except teletrack's, which is almost twice as wide (two fit side by side in a 1456 window). The project saves the list of machines in `[composer]` (`machines = [...]`); older projects, without
that list, have whichever machines have a table in the file.

**The machine canvas.** The thumbnails can be arranged wherever you like: they are dragged by the header, or by any part of the
body that is not a button (releasing without having moved is still a click: it opens the machine). They move in steps of 8 pixels, they can
overlap (the last one touched stays on top) and the place of each one is saved with the project (`[composer.tiles]`); a
new machine, or those of an older project, go to the first free spot. The canvas does not end at the window: taking a
thumbnail against the right or bottom edge makes it scroll by itself and carry on, and afterwards you move around it with the wheel (`Shift` + wheel,
sideways) or by dragging the background; a thin bar on the edge shows which part is being viewed. The arrows go to the nearest
thumbnail in that direction and the canvas scrolls to show it. The `+` button does not move with the canvas and is always on top:
if a thumbnail ends up underneath it, it can still be got out of there by scrolling the canvas.

**Firing samples by hand in sync.** On the waveform, a click plays the sample (or the slice) from the beginning and `⌘`+click from where you
clicked. Each sample's `U QUANT` button says how long it waits before sounding, like the Octatrack's QUANTIZED TRIG: `FREE` (right away),
`PLEN` (when the pattern starts) or 1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256 steps (4 = one beat, 16 = one bar).
With `⌘`+click, **where it plays from** is adjusted too: the point goes to the nearest mark of that QUANT, measured at the sample's tempo and counted from the start of the slice (with 16, bar by bar); `FREE` and `PLEN` leave it where you clicked.
With the transport stopped it always sounds right away; the sequence is never quantized. It is saved in the `.tele` next to the audio, and
`tools/ot2tele/ot2quant.py` brings it over from the Octatrack project.

**Undo and redo.** `⌘Z` undoes and `⌘⌥Z` redoes (also `⌘⇧Z` and `⌘Y`; `Ctrl` instead of `⌘` outside macOS), on any
screen. It covers the mixer, the routes, the tempo and everything that is edited in the four machines. An action is whatever happens between
two clicks or keys, or up to 400 ms without touching anything: dragging a knob, painting trigs or turning the wheel are a single step. The
steps share whatever did not change, so each one costs only what was edited, and the history goes up to 2000 steps or about
384 MB of old copies, whichever comes first. It starts from scratch when another project is opened and when a machine is added, duplicated or removed.

**The teletrack thumbnail** (on the machine canvas) is operated with the mouse, like the front panel of an Octatrack: eight
track buttons (T1–T4 on the left, T5–T8 on the right); a click selects the track, `⌘`+click (or its number, `1`…`8`, on the keyboard)
mutes or unmutes it and `Shift`+click solos it (the selected one stays pressed; when on, it has the sky blue light (violet on the MIDI tracks); muted, the light and the legend are off; soloed, the light is yellow); `MIDI` switches the eight buttons to the MIDI tracks (M1–M8) and back. A button lights up with each
trig of its track. The screen in the middle shows the pattern that is playing (and, flashing, the one that is queued), the levels of
what **comes into** (`IN`) and **goes out of** (`OUT`) the channel, and the waveform of the selected track's sample (or of its slice, if it has
`SLIC`, or the slice that is sounding, also when it is played from the keyboard) or, if it is MIDI, the roll of its trigs, with a line that marks where it is passing. In the header, next to the light in the machine's hue that mutes the channel, an indigo one silences all the machine's MIDI (off = silenced; it is the same switch as in the window). On the left: `MIDI`, the **machine's transport** (record, play and stop, as on the Octatrack: stop halts its sequencer even if the host's carries on, and play starts it from the beginning of the pattern on the host's next bar —while it waits, it flashes—; with the host stopped, it starts along with it; for record, see **Recording** below), `BANK` and `PTN` (the screen tells you the bank and the pattern that are playing), and `<` and `>`, which go to the previous
or next pattern, with `RETRIG` in the middle, which makes the playing pattern start again (according to its RETRIG QUANT). Only a click on the screen opens the machine, like `Enter` (or two clicks in a row on the header); the rest of the front panel that is not a button is for grabbing it and moving it.

At the bottom are the **sixteen keys** and `PAGE`, as on the Octatrack; a line above them says what they are when they are not the trigs. With the thumbnail selected, the keys `A`…`K` and `Z`…`,` on the keyboard are those sixteen.
With nothing held, they are the trigs of the selected track: a click turns the step on or off (each key is a pad that lights up in the track's hue, with a dot if it has p-locks), the one that is sounding
is marked and the number of each quarter note is brighter. Below the keys runs the same pattern progress bar as in the window: green and, past 75 %, red and blinking. `PAGE` goes to the track's next page and shows which one is in view and out of
how many (`2:4`), instead of the original's four lights, because here a track goes up to 512 steps. The other keys are
pressed with a click and stay pressed (another click on the same one, or `Esc`, releases them):
- **`A` or `B`** (at the sides of the crossfader): the keys choose the
  scene for that side. The one on A and the one on B are marked and those that have something in them look brighter. The key stays pressed,
  so you can try another scene.
- **`PTN`**: the keys are the sixteen patterns of the bank; a click switches to that pattern (or queues it, `>`) and
  the keys go back to being the trigs.
- **`BANK`**: the keys are the banks (with more than sixteen, `PAGE` goes to the next ones); once one is chosen, the keys
  become its patterns.

On the right there are **eight knobs** (`A`…`H`) that move whatever you assign to them from any track: in the teletrack
window, a double click on a knob opens a menu with the eight and what each one holds (the row under the mouse stays pressed, in sky blue); a click on a row assigns it
(on the one that already has it, it releases it), and the last row resets the knob to its initial value. A parameter goes on only one
knob, and the assignments belong to each part (they are saved with it; those of an older project apply to all of them). The assigned knob carries its letter beside it in the window; on the thumbnail it shows the name of the parameter and, in
the corner, the number of its track. They are dragged (upwards or to the right raises them; meanwhile the value can be read
above the keys) or moved with the wheel (`⌘`: by 8), and they move the base value of the part that is playing. The assignment
is saved with the project (`[[teletrack.macros]]`). Below, the crossfader between
scenes A and B is dragged (or moved with the wheel, in the same direction as the one in the window).
With the thumbnail selected, `1`…`8` mute the tracks; with `Caps Lock`, the row `q` … `p`
fires the slices or plays the notes of the selected track, as in the window, and `{` `}` go to the previous or next pattern.

**Mixer**: `←` `→` channel · `↑` `↓` `PgUp` `PgDn` volume · `⌫` or `Del` the fader goes back to 0 dB · `m` mute.
Each strip has, from top to bottom: `PAN` and the sends `A` and `B`, the fader with its meter and, at the foot, the dB and the keys
`M` (mute, blue) and `S` (solo, red); the equalizer is in the knobs view (`Tab`). A click on the dB takes the channel down
to the minimum (`-inf`). The equalizer is that of a DJ mixer: each knob, in the middle, does nothing; at minimum it removes its band
completely and at maximum it boosts it by 6 dB (the crossovers are at 250 Hz and 2.5 kHz, at 24 dB per octave). It comes after the channel's
effects and before the sends and the fader. The knobs are dragged or moved with the wheel, and they snap to the middle.
**Routing**: arrows to move around, `Enter` connects/disconnects.

On the main screen, `Tab` cycles through the three mixer views: **full** (pan and sends, and the fader with
its meter at full height), **knobs** (the equalizer in a column and larger —`HIGH`, `MID`, `LOW`—, below it the two knobs
for its crossovers, which show the Hz: from 80 to 800 for the lower one and from 0.8 to 8 kHz for the upper one; then pan and sends, and the
meter and the fader lying flat above the dB, `M` and `S`) and **collapsed** (only the channel labels). A click on a
channel's header opens its settings. After touching a knob on a strip with the mouse (drag or wheel), `⌫`
puts it back in its place: the middle, or zero for the sends; if the last thing touched was not a knob, `⌫` leaves the fader at 0 dB.
In the channel's settings, the `NAME` display in the title bar lets you type a name for it (`Enter` or a click outside
confirms it, `Esc` leaves it as it was; empty, it goes back to showing the name of its input). With no
machine selected, `1`…`0` mute or unmute channels 1 to 10 and `Q`…`Y` channels 11 to 16. The wheel or two fingers over a
knob or a fader work like dragging them: upwards raises it. On teletrack's knobs (those in the window and those on the
thumbnail) two fingers also move them the same as dragging: one step per pixel in the window (those with few
options, one every 24) and the whole travel in 127 px on the thumbnail.

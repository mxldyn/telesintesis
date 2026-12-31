---
title: teletrack
summary: The telesintesis sampler and sequencer, with eight audio tracks and eight MIDI tracks, slices, p-locks, scenes and a crossfader.
group: teletrack
---

## What it is

**teletrack** is the machine at the heart of telesintesis: a sampler with a sequencer, designed along the lines of an Octatrack. It has **eight audio tracks** (T1–T8), which play samples, and **eight MIDI tracks** (M1–M8), which send notes to other gear or plugins.

A new project already comes with an empty teletrack. To get in, click the screen on its tile, or select the tile and press `Enter`. `Esc` takes you back to the composer.

![The teletrack window with the "break" track selected: the sixteen tracks at the top, then the waveform cut into 16 slices, the knobs of the SRC page and the sequencer.](/img/shots/en/teletrack.png)

The window reads from top to bottom: the tracks (audio in sky blue, MIDI in violet), the sample's waveform, the knobs and the sequencer, with the p-locks and scenes below it. Click a track to select it; `←` `→` move to the one next to it. `Shift` + `Tab` cycles through the areas from the keyboard.

## Loading a sample

- **Drop a** `.wav` or `.aif` **file** on the waveform.
- **Click the empty waveform** of a track with no sample: the browser opens.
- **Press `l`** (or the `samples` button) at any time.

![The sample browser: places on the left, the folder in the middle and a preview of the selected file on the right.](/img/shots/en/teletrack-navegador.png)

In the browser, typing filters the list by name. `↑` `↓` move, `→` opens a folder and `←` goes back. `Space` auditions the file through the CUE output and `Enter` (or a double click) loads it into the track.

## The waveform and slices

A **slice** is a piece of the sample that can be triggered on its own: each hit of a drum loop, for example. The quickest way to make them is the grid: press `g` (or the `grid` button) and pick how many equal parts to cut the sample into, from 2 to 64.

![The grid menu open over the waveform of the "break" loop: it cuts the sample into equal slices, and "clear slices" removes them.](/img/shots/en/teletrack-rejilla.png)

After that you can adjust them by hand:

| Gesture | What it does |
|---|---|
| click inside a slice | plays it |
| `⌘` + click on the waveform | adds a slice there |
| `Shift` + drag an edge | moves it |
| `a` · `Del` | split the slice · remove it |
| `↑` `↓` or the wheel | zoom |

The `1` to `9` and `0` keys trigger slices 1 to 10. Slices are saved automatically, in a `.tele` file next to the audio. The same bar holds the **sample tempo** (`b`), which teletrack guesses and you can correct, and the slice's **loop point** (`o`).

## The knob pages

`PgUp` and `PgDn` (or a click on a tab) change page. Audio tracks have five:

| Page | What's on it |
|---|---|
| **SRC** | the sample: slice (`SLIC`), pitch (`PTCH`, `FINE`), start, length (`LEN`), speed (`RATE`), mode, direction, loop and retrig |
| **AMP** | the volume envelope, plus `VOL` and `PAN` |
| **FX** | the track's effect chain, covered in [Effects](/docs/effects) |
| **LFO** | three LFOs per track, each with its own destination, waveform and speed |
| **TRIG** | what belongs to each trig: its trigger condition, probability and microtiming |

Drag a knob or turn it with the wheel; double-click its number to type the value. MIDI tracks have their own pages (NOTE, ARP, CC, CHAN, LFO and TRIG) and, instead of the waveform, a keyboard you play with the mouse.

> **Note:** the details of every knob, the trig conditions and the LFOs are in the [keys reference](/reference/keys).

## Playback modes

On the SRC page, **MODE** decides what the `RATE` knob does to the sample:

| Mode | What it's for |
|---|---|
| `PTCH` | like tape: speed and pitch move together |
| `BEAT` | beat-based timestretch, for drums and percussion |
| `TONE` | aligned granular, for vocals, basses and lines with a clear pitch |
| `TEXT` | texture granular, for pads and ambiences; copes with extreme stretching and freezing |
| `CPLX` | spectral, for full loops with drums and harmony |

In the four timestretch modes the sample **follows the project tempo**: `RATE` changes the speed without touching the pitch, and `PTCH` changes the pitch without touching the length. `CPLX` is rendered in the background: the first pass sounds like tape, and the next one is already stretched.

## The sequencer

Every lit step is a **trig**: that's where the track fires its sample (or its note). Click a step to turn it on or off.

- **Pages**: a track can be much longer than the 16 steps you see. `[` and `]` change page.
- **Length**: `Shift` + `←` `→` change it one step at a time and `Shift` + `↑` `↓` by 16. You can also drag the track's end marker.
- **Scale**: with `t`, each track has its own length and speed, or they all follow the pattern.

The sequencer has three views, which you cycle through with `v`: **STEP** (the steps of the selected track), **ROLL** (one row per slice or per note, like a piano roll) and **ALL**, which shows all sixteen tracks together.

![The sequencer's ALL view: one row per track, the eight audio tracks at the top and the eight MIDI tracks below, with each one's length and speed on the right.](/img/shots/en/teletrack-all.png)

Each track's box, at the very top, has a level slider so you can mix without leaving the window, and the light in its corner mutes it (`⌘` + click: solo).

## P-locks: a different value on every step

A **p-lock** (*parameter lock*) pins a knob's value **for a single step**. That's how the same sample can sound high on step 5 and low on step 13.

1. Select the step and press `k` (or the `PLOCK` button): the step is now held.
2. Move any knob. The change goes to that step, not to the track.
3. `Esc` releases the step.

![Step 5 of the kick held for p-locking: the PTCH knob turns red and the panel below lists the step's p-locks.](/img/shots/en/teletrack-plock.png)

The **P-LOCKS** panel lists what the step holds: click a row to select it, `↑` `↓` change its value and `⌫` deletes it. `⌘C` and `⌘V` copy and paste a whole step, with all its p-locks.

> **Tip:** a step with p-locks but no trig doesn't fire anything: it changes what the voice that's already playing follows live.

## Scenes and the crossfader

A **scene** is a set of knob values. The **crossfader** takes each knob from its value in scene A to its value in scene B.

The **SCENES** panel sits next to the p-locks: the 16 scene numbers at the top, and below them the crossfader between the **A** and **B** buttons.

- To send a scene to one end: press **A** or **B**, then its number.
- To edit a scene: select its number and turn on `S PLOCK`. From then on the knobs write into it.
- Drag the crossfader, or move it with `,` and `.` (`<` and `>` push it all the way).

## The tile on the canvas

You don't need to open the window to play: the tile works like the front panel of an Octatrack.

![The teletrack tile on the composer canvas: track buttons on either side of the screen, transport on the left, knobs A–H and the crossfader on the right, and the sixteen keys along the bottom.](/img/shots/en/teletrack-miniatura.png)

- **Eight track buttons**: a click selects, `⌘` + click mutes and `Shift` + click solos. `MIDI` switches them to tracks M1–M8.
- **The sixteen keys** are the trigs of the selected track. With `PTN` held they become the bank's patterns; with `BANK`, the banks; with `A` or `B`, the scenes for that side. `PAGE` changes page.
- **Eight knobs** (`A`…`H`) that move whatever you assign to them: in the window, double-click any knob to open the menu and give it to one of the eight. The crossfader is below them.

## Where to go next

- [Patterns and banks](/docs/patterns), [Effects](/docs/effects), [Recording and playing](/docs/recording) and [the Octatrack](/docs/octatrack).
- The [Create a teletrack](/tutorials/create-a-teletrack) tutorial, step by step.

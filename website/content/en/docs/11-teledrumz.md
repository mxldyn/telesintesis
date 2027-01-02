---
title: teledrumz
summary: A drum machine with 16 pads, synthesis and samples on each one, scenes with a crossfader and its own sequencer.
group: teledrumz
---

**teledrumz** is a drum machine: 16 pads, each with a synthesised sound and, if you like, a sample on top. It has its own sequencer, 16 scenes and a crossfader to go from one to another. It's inspired by the Analog Rytm.

![The teledrumz thumbnail: the 16 pads, the screen, the eight knobs, the crossfader and the steps.](/img/shots/en/teledrumz-miniatura.png)

## Getting started

1. With **+ add machine**, choose `teledrumz`.
2. Click a pad: it sounds, and stays selected. The higher you click, the louder.
3. Below, the sixteen steps are those of the selected pad: a click turns one on.
4. Press `space` to listen.

Pad 1 is at the bottom left, and the colour tells you which family its sound belongs to: kicks in coral, snares in yellow, toms in aqua, cymbals in purple and the rest in pink.

To see everything at once, open it with a double click on its screen.

![The teledrumz detail view: the pads on the left, the whole sound on the right and the sequence below.](/img/shots/en/teledrumz.png)

## The pad modes

| Mode | The pads… |
|---|---|
| **play** | play the 16 sounds |
| **mute** | silence or release each track |
| **chromatic** (`chrom`) | play the selected sound on 16 notes; `,` and `.` change octave |
| **16 vel** | play the selected sound at 16 levels (detail view only) |
| **scene** | are the 16 scenes |

On the keyboard, `1` `2` `3` `4` play the top row. With **keys** on (or `⇪`), so do `q w e r`, `a s d f` and `z x c v`: the same four rows as the pads.

## The sound

Each pad has a synthesised source and a sample, which sound together and go through the same filter, the same envelope and the same LFO.

| Panel | What it does |
|---|---|
| **syn** | The model: kicks, snares, toms, hi-hats, cymbals, cowbells, synths and noise. The eight knobs change with each one. |
| **sample** | The loaded file: tuning, start, end, loop and level. |
| **filter** | Seven types, with their envelope. |
| **amp** | The volume envelope, the overdrive, the delay and reverb sends, the pan and the volume. |
| **lfo** | One per pad, to any parameter. |

**choke** groups pads that cut each other off, like the closed and the open hi-hat.

**save** keeps the pad's sound under the name you give it, and makes it available in all your projects.

## Loading a sample

1. Select a pad and press **l samples** (or `l`).
2. Go into a folder with `→` and out with `←`. Typing searches the one that is open.
3. `space` listens to it. With **listen with the synth**, you hear it together with the pad's sound.
4. `Enter` loads it. Clicking another pad changes where it goes, and you can keep loading.

![The sample browser takes the place of the sound; the pads stay in view.](/img/shots/en/teledrumz-samples.png)

You can also drop a file from the Finder onto a pad. With **remove**, the pad is left with just the synthesis.

## The scenes and the crossfader

A **scene** is a list of changes to the kit: "the snare with more reverb, the hi-hat shorter". The crossfader goes from scene `A` to scene `B`, through every point in between.

1. Press **scene** (or `s`) and pick one with a click.
2. Turn any knob, of any pad: the value stays in the scene, and the kit's sound doesn't change. To move another pad, select it with the arrows.
3. Press **A** or **B** and then a pad: that scene goes to that side.
4. Move the crossfader.

![Scene mode: 1 on A, 3 on B, and below what the selected one changes.](/img/shots/en/teledrumz-scene.png)

The list shows the kit's value (**base**), the scene's, and what sounds **now**. Anything with no points in between, like the filter type, changes half-way.

> **Tip:** leave an empty scene on `A` and build the other one on `B`. The crossfader goes from the kit as it is to the changed version.

## The steps

The **step** view has those of the selected pad; **all 16** (`v`), everyone's.

![The all 16 view: one row per pad.](/img/shots/en/teledrumz-16.png)

- A click adds or removes a trig, and dragging up or down changes how hard it is.
- Each step can have an accent, a condition, a probability, a retrig, microtiming, a note and a length.
- **euclid** spreads out evenly the hits you ask for.
- **length** goes up to 64 steps, and with **per track** each pad has its own, and its own speed.
- **double** copies what's there right after it and makes the pattern twice as long.

To p-lock, select the step, press `k` and move any knob: the value stays only there. `k` again lets go of it.

## Recording as you play

With **record** (`g`) and the transport running, what you play stays in the sequence: the hits with how hard they were, the notes of chromatic mode and the knob movements, as p-locks. With **quantize**, the hits go exactly on the step; without it, they stay where you played them.

## Kits and patterns

`Tab` shows the 128 patterns. A **kit** is the 16 sounds, the scenes and the knobs on the thumbnail, and each pattern picks one of the project's. Several can use the same one: change it, and it changes in all of them.

> **Warning:** to try variations without touching the other patterns, open the kit list and choose **save a copy as...**.

A new project comes with eight kits. `⌘C` copies the pattern under the cursor and `⌘V` pastes it, in the same teledrumz or in another one: it goes with its kit and its samples.

## The knobs on the thumbnail

The eight knobs move whatever you choose, from any pad: in the detail view, double-click the knob of the parameter, and pick one from `a` to `h`. They're saved with the kit. The knobs of an APC40 move these same eight.

## With MIDI and with the APC40

- The pads can be played from outside on channel 10, with the General MIDI drum map. See [MIDI](/docs/midi).
- On an [APC40 mkII](/docs/apc40), with the detail view open, the pads on the left are teledrumz's 16.

Every key is in the [reference](/reference/keys).

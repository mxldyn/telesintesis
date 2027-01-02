---
title: telefemme
summary: A four-operator FM synthesiser with 16 tracks and its own sequencer, modelled on the Digitone II.
group: telefemme
---

**telefemme** is a four-operator FM synthesiser with a sequencer: 16 tracks, 16 voices shared among them and 128 patterns. It's inspired by the Digitone II: a few controls that go a long way, and everything can be p-locked.

![The telefemme thumbnail: the screen with the algorithm, the eight knobs and the sixteen keys.](/img/shots/en/telefemme-miniatura.png)

## Getting started

1. With **+ add machine**, choose `telefemme`.
2. On the thumbnail, the sixteen keys are the steps: a click turns one on.
3. Press `space` to listen.

Every track already comes with a sound: bass, keys, bell, pad, kick, snare, hat… Buttons **1** to **16** choose the track, and with **keys** the sixteen keys play it.

To see everything at once, open it with a double click on its screen.

![The telefemme detail view: the 16 tracks at the top, the whole sound in the middle and the sequence below.](/img/shots/en/telefemme.png)

## The knobs on the thumbnail

The eight knobs move whatever you choose, from any track:

1. In the detail view, double-click the knob of the parameter you want at hand.
2. In the list, pick one of the eight, from `a` to `h`.

On the thumbnail it shows the name of the parameter and the number of its track, and it stays there when you choose another one. To let go of it, pick the same row again. Each pattern has its own assignments: copy one and they go with it. The knobs of an APC40 move these same eight.

## The sound

In FM, one oscillator (the **modulator**) moves the frequency of another (the one you hear). The harder it moves it, the brighter it sounds.

| Control | What it does |
|---|---|
| **Algorithm** | Who modulates whom. In the drawing, you hear the filled boxes and the others modulate. |
| `c` `a` `b1` `b2` | The ratio of each operator to the note. Whole numbers sound in tune; the rest, metallic. |
| `lev` in **env a** and **env b** | How much A and group B modulate: the brightness. |
| `atk` `dec` `end` | How that brightness changes over time. |
| `harm` | Adds harmonics to the operators. |
| `fdbk` | An operator that modulates itself: from a sine to nearly noise. |
| `mix x-y` | How much you hear of each of the two outputs. |

> **Tip:** to begin with, choose a preset close to what you want and move only `lev` and `dec` on the two envelopes. That's half the way there.

Then come the filter, the volume envelope, the effects and three LFOs that can move any parameter. You can also drag the points on the curves.

## Presets

A click on the preset's name (or `l`) opens the list. **save** saves the track's sound under the name you give it, and it's there in all your projects.

![The preset list open over the detail view.](/img/shots/en/telefemme-presets.png)

## The steps

In the **step** view, a click turns a step on or off. Below you see what the selected one holds (`⌘`-click selects it without changing it):

- **The notes**: up to eight, each with its volume, its length and its shift in time.
- **The condition**: play only the first time round, one time in four, with a given probability…
- **The p-locks**: the parameters that change only on that step.

To p-lock, press `k` and move any knob: the value stays on that step. `k` again lets go of it.

![A held step: the knobs with a p-lock show their value on pink, and the list is below.](/img/shots/en/telefemme-plock.png)

With `j`, a step with no note can change parameters too: it's a **lock trig**, shown in yellow.

## The roll

`v` switches to the roll. A click on an empty spot draws a note, dragging it moves it and dragging its end stretches it. With **select** you mark several to move them together.

![The roll with the chords of the keys track.](/img/shots/en/telefemme-roll.png)

Choose a scale and turn on **only the scale** so there are no wrong notes.

## Patterns

`Tab` shows all 128. Each pattern keeps its own 16 sounds, so changing pattern can change everything. If one is playing, the next comes in when it ends, or every so many steps if you say so in **change**.

`⌘C` copies the pattern under the cursor and `⌘V` pastes it, in the same telefemme or in another one: it goes with its sounds, its effects and the thumbnail knobs.

With **per track**, each track has its own length and speed.

## Bringing in your Digitone

If you have a Digitone or a Digitone II, you can bring in its projects and sounds:

1. Save them to the computer with Elektron Transfer, or as a SysEx dump.
2. Press `i` (or the **import digitone** button, next to the preset), or drop the file on telefemme's detail view.
3. On the right you see what's in it. `p` brings in the patterns; `s` keeps the sounds among your presets; and a click on a sound puts it on the selected track.

Opening the file changes nothing, and if the patterns would replace yours, it asks first.

Below you see what doesn't come across, such as the arpeggiator or the MIDI tracks. The engine was measured knob by knob against a real Digitone; the reverb is what strays the most. The details are in the [reference](/reference/digitone).

## With MIDI and the APC40

- Each track plays from outside on its own MIDI channel: track 1 on 1, track 2 on 2… Change it in **midi**, above the keyboard. See [MIDI](/docs/midi).
- On an [APC40 mkII](/docs/apc40), with the detail view open, the pads are the track's steps.

All the keys are in the [reference](/reference/keys).

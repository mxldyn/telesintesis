---
title: Add a VSTi
summary: Bring in a VST instrument as one more machine and play it from a teletrack MIDI track.
time: 8 min
level: intermediate
video: 04-agregar-un-vsti
cover: /img/shots/en/tut-vst-midi.png
---

In telesintesis a VST instrument is one more machine: it has its thumbnail on the canvas, its channel in the mixer and its jacks in the patch bay.

## Before you start

telesintesis has to know about your plugins. Open the settings (`⌘;` or the `config` button) and scan your VSTs once. The details are in [the VST guide](/docs/vst).

## 1. Add the VST machine

Click `+ add machine` and choose **vst machine**.

![The list of machines with "vst machine" selected.](/img/shots/en/tut-vst-menu.png)

The list of brands opens and, inside each one, its instruments. Choose one with `Enter`. (`←` or `Esc` go back one level.)

## 2. Get to know the thumbnail

The machine appears on the canvas under the instrument's name, and the plugin's window opens. It has no screen of its own: everything is on its thumbnail.

![A VST machine ("acid bass") next to a teletrack, each on its own channel.](/img/shots/en/tut-vst-maquina.png)

> **Note:** in this screenshot the plugin is an example and is not installed: hence the warning in red. With a real plugin there is nothing in that spot.

- `open` opens the plugin's window.
- `assign` opens the window and waits: every control you touch there becomes a knob on the thumbnail, up to nine.
- `A`, the crossfader and `B` keep two versions of the knobs and move from one to the other, like teletrack's scenes.

## 3. Send it notes from teletrack

An instrument needs someone to play it. Open the patch bay with `Shift` + `Tab` and drag a cable from the teletrack's **MIDI OUT** to the VST machine's **MIDI IN**.

![A MIDI cable from the teletrack's OUT to the instrument's IN. The VST's audio already comes in on channel 02.](/img/shots/en/tut-vst-midi.png)

MIDI jacks are the round five-pin ones; audio jacks are the plain ones. An audio cable does not fit a MIDI jack, or the other way round.

## 4. Write the notes

Go back to the composer with `Esc` and open the teletrack. Tracks `m1` to `m8` are the MIDI ones. Select one, put trigs in the sequencer and hit play with `Space`: the instrument sounds through its mixer channel.

> **Tip:** with the sequencer's `roll` button you see the MIDI track as a piano roll, with one row per note.

## 5. Adjust the channel

The instrument comes in on the first free channel (here, 02). From there it has a fader, pan, sends to the reverb and the delay, EQ and effects, just like any other machine.

## What next

- All about plugins, knobs and presets: [VST](/docs/vst).
- Routing, clock and external gear: [MIDI](/docs/midi).
- Last tutorial: [create a pattern](/tutorials/create-a-pattern).

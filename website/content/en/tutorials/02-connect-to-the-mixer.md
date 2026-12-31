---
title: Connect it to the mixer
summary: Run cables in the patch bay so that a machine, or just one of its tracks, comes in on the channel you want.
time: 5 min
level: basic
video: 02-conectar-al-mixer
cover: /img/shots/en/tut-patch-pista.png
---

Every machine you add goes into the first free mixer channel by itself, so it makes sound without you doing anything. But often you want something finer: the bass on its own channel, with its own EQ and sends. That is what the patch bay is for.

## 1. Open the patch bay

From the composer, press `Shift` + `Tab`. It is the back of the rack: at the top, a panel per machine with its outputs; at the bottom, the mixer with the input of every channel, and the audio interfaces.

![The patch bay: the teletrack's MAIN output goes to the input of channel 01, and the mixer's MAIN output to the speakers.](/img/shots/en/tut-patchera.png)

Whatever is already connected shows up as a cable. Here there are two: the one from the teletrack to channel 01 and the one from the mixer to the audio output.

## 2. Drag from an output to an input

A teletrack has nine outputs: **MAIN**, with everything mixed, and one per track, **T1** to **T8**. Let's give track 5, where the bass is, a channel of its own.

Click the **T5** jack and, without letting go, drag: a cable comes out and hangs from the pointer.

![Dragging a cable from the T5 output.](/img/shots/en/tut-patch-arrastrar.png)

## 3. Drop it on the channel input

Take the plug to input **02** of the mixer and let go. The cable stays plugged in and the bar at the bottom tells you what you connected.

![Track 5 plugged into channel 02, with a cable of a different colour.](/img/shots/en/tut-patch-pista.png)

> **Note:** a track plugged in on its own stops sounding through MAIN, so you do not hear it twice. The others keep going out through MAIN as before.

## 4. Look at the mixer

`Esc` (or `Shift` + `Tab` again) goes back to the composer. Channel 02 now carries the name of the track and has its own fader, pan and sends.

![Back in the composer: channel 02 receives track 5.](/img/shots/en/tut-patch-mixer.png)

## Removing or moving a cable

- **Remove it:** pull the plug at the input end and drop it in mid-air. Or put the pointer over the jack and press `⌫`.
- **Move it:** pull the plug and drop it on another input.
- **One audio input, one cable:** if you plug something in where there was already a cable, the new one replaces it.

> **Tip:** everything can be undone with `⌘Z`, cables included.

## What next

- [The patch bay guide](/docs/patch-bay) covers MIDI cables, the mixer's direct outputs and the audio interfaces.
- The signal path inside a channel is in [the mixer](/docs/mixer).
- Next tutorial: [duplicate a machine](/tutorials/duplicate-a-machine).

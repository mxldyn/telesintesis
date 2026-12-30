---
title: Recording and playing
summary: teletrack's red button, audio inputs on a track, playing slices and notes from the keyboard, triggering in sync, and retrig.
group: teletrack
---

## The red button

teletrack records from its **tile** on the composer canvas. On the left, below `MIDI`, is the machine's transport: record, play and stop.

![The teletrack tile with track T8 selected: since it has no sample, the screen says "no sample" and the red record button is enabled.](/img/shots/en/grabar-miniatura.png)

The rule behind it is simple: **it records into the selected track, and never over anything**. The button is only enabled if:

- the audio track **has no sample**, or
- the MIDI track **has no trigs** in the pattern.

While the take lasts, the tile's screen turns into a cassette deck, with the reels spinning and the time (or the notes) recorded so far.

> **Note:** does the track already have something? Free it with `CLEAR`: the one on the waveform bar removes the sample, and the one on the sequencer bar deletes the trigs. Both ask first, and `⌘Z` undoes them.

## Recording audio

An audio track records whatever comes in through the interface. First you have to tell it where from:

1. Open teletrack and select an empty audio track.
2. Press `i` (or the `INPUT` button on the waveform bar) and tick the inputs: one records in mono, two in stereo.
3. Go back to the canvas and use the red button.

![The INPUT menu of an empty track. Here no interface with inputs is open, and the menu says so: you choose them in the settings.](/img/shots/en/grabar-input.png)

The inputs listed are those of the audio interface chosen in the [settings](/docs/settings). If the menu comes up empty, as in the screenshot, none is open yet.

When you finish, the take is loaded as the track's sample. It's a WAV file in the project's `samples/` folder.

### Saving the take

A freshly recorded take is provisional. While it's unsaved, the waveform bar reads `TAKE` and shows the `SAVE TAKE` button:

- `SAVE TAKE` opens a field with a suggested name. Type your own and `Enter` gives it to the file.
- Saving the project also counts it as saved, under its provisional name.

And there's an upside: you can **record again** over an unsaved take. The new one takes its place and the previous file is deleted. So you can repeat until it's right, without filling the disk with attempts.

## Recording MIDI notes

On a MIDI track, the red button records the notes arriving from a keyboard or controller. The track needs to know which channel to listen to: press `i` on the keyboard bar.

![The INPUT menu of a MIDI track: the channel it listens to (none, 1 to 16 or all) and, on the right, the THRU switch.](/img/shots/en/grabar-midi.png)

- Pick a channel from `1` to `16`, or `ALL` for every one. `—` is none.
- Each note you play lights the trig on the **nearest step**, with its note, velocity and length.
- Several notes on the same step form a chord, of up to four.
- With **THRU** on, what you play goes out on the track's channel, so you can hear it while recording.

For the notes to arrive, the keyboard's port has to be routed to the machine. That's done from the MIDI menu: see [MIDI](/docs/midi).

## When it starts and when it ends

The `U QUANT` button (the `u` key), next to `INPUT`, decides how the red button behaves.

![The U QUANT menu on an empty track: FREE, PLEN and a list of step counts. 4 is a beat, 16 a bar and PLEN the whole pattern.](/img/shots/en/grabar-quant.png)

| Value | How it records |
|---|---|
| `FREE` | records **while you hold the button down** |
| a number | one click arms the take, which starts on the next mark; another click ends it when the following one arrives |
| `PLEN` | the same, with the pattern length as the mark |

The numbers are steps: `4` is a beat and `16` a bar. While it waits for the mark, the button blinks.

> **Tip:** to record a loop that closes exactly, set `U QUANT` to `16` or `PLEN` and hit play. The take starts and ends on the bar, ready to loop without any editing.

With the transport stopped there are no marks: it always records as in `FREE`.

## Live inputs: the INP knob

`INPUT` isn't only for recording. A selected input is **mixed live into the track**, so teletrack can process a synth, a microphone or a turntable as if it were one more sample.

- The input is added **before the effects**: it goes through the track's FX chain, its volume, pan and mute.
- It works on a track with no sample too.
- The **INP** knob, on the AMP page, is the mix: at 0 % you hear only the track and at 100 % only the input.

`INP` can be p-locked and stored in scenes, like any other knob. With the crossfader you can fade from a recorded loop to the live input.

With an input selected, the track's header (where its name is) becomes a meter of what's coming in: green, yellow from −12 dB and red from −3.

## Playing from the computer keyboard

The `1` to `9` and `0` keys always play the selected track:

- On an **audio track**, they trigger its slices 1 to 10.
- On a **MIDI track**, they're a keyboard: the white keys from C3 (`1`) to E4 (`0`). The note sounds for as long as the key is held.

For more, turn on **keyboard mode** with `Caps Lock` (or the `KEYS` switch in the title bar):

| Track | What the `q` … `p` row adds |
|---|---|
| audio | slices 11 to 20 |
| MIDI | the sharps: `q` `w` `r` `t` `y` `i` `o` |

> **Warning:** with keyboard mode on, those letters stop being shortcuts. If `t` or `r` suddenly don't do what they usually do, check whether it was left on.

It works the same with the tile selected on the canvas, without opening the window.

## Triggering samples by hand, in sync

A click on the waveform plays the sample (or the slice) from the start. With `⌘` + click, it plays from where you clicked.

On a track **with** a sample, the same `U QUANT` does something else: it sets **how long the sample waits before sounding** when you trigger it by hand. It's the Octatrack's *quantized trig*.

- `FREE`: it sounds right away.
- `PLEN`: when the pattern starts.
- A number of steps: on the next mark (`4` = a beat, `16` = a bar).

With a value set, you can fire a loop without aiming: press whenever you like and it comes in on the bar. While it waits, the slice blinks with a stripe on the waveform. `■ STOP`, on the same bar, cuts what's sounding on the track and whatever was waiting.

Two details: this only applies to what you play by hand (the sequence is never quantised), and with the transport stopped it always sounds right away. A freshly recorded sample inherits the wait it was recorded with.

## Retrig: repeating the hit

**Retrig** makes a sample sound again several times after each trig: rolls, hi-hat bursts, stutters.

It's on the SRC page, in two knobs:

- **RTRG**: how many more times it sounds (`OFF` = none).
- **RTIM**: how far apart, in steps. It goes from `1/16` of a step to 8 steps.

![The hi-hat's SRC page with RTRG at 6: after each trig, the sample repeats six more times, spaced as RTIM says.](/img/shots/en/grabar-retrig.png)

A new trig cuts off the retrigs left over from the previous one. And since they're ordinary knobs, they take p-locks: hold a step with `k`, raise `RTRG` and the roll appears only there.

> **Note:** don't confuse it with the `RETRIG` button on the tile (or the `Enter` key), which restarts **the whole pattern**.

## Where to go next

- [Recording](/reference/recording) and [Retrig](/reference/retrig), in the reference.
- [All the teletrack keys](/reference/keys).
- [Effects](/docs/effects), for processing what comes in live.

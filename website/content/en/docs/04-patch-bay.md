---
title: The patch bay
summary: The back of the rack: audio and MIDI cables between the machines, the mixer and the interfaces.
group: The composer
---

## The back of the rack

From the [composer](/docs/composer), `Shift` + `Tab` turns the rack around and shows **the patch bay**: every jack of every machine, and the cables that join them. Another `Shift` + `Tab` (or `Esc`) takes you back.

Everything the program connects by itself when you add a machine is here, in plain sight, and you can change it by pulling a cable.

![The patch bay with four teletrack tracks plugged into channels of their own, the VST output on channel 2 and a MIDI cable between the two machines.](/img/shots/en/patchera.png)

## What's in each panel

From top to bottom:

- **One panel per machine**, with its audio outputs and its three MIDI jacks. A teletrack also has the audio inputs of its tracks.
- **One panel for each audio interface** on the system, with its name and its pairs of inputs and outputs.
- **`CLOCK`**, with its MIDI output.
- **One panel per external machine**, if the project has any.
- **The mixer**, at the bottom: the **input** of its sixteen channels on the top row and its **outputs** on the bottom row, with the master's (`MAIN`) at the end.

There are two kinds of jack, and they don't mix:

| Jack | Carries |
|---|---|
| round, metal | audio (stereo) |
| five-pin | MIDI |

![A freshly made project: each machine goes from its main output to a channel, and the mixer's MAIN to the interface outputs.](/img/shots/en/patchera-vacia.png)

## Patching a cable

**Drag from an output to an input** (or the other way round, it makes no difference). While you drag, the jacks where that cable can go light up.

![Halfway there: the cable leaves T1 and the mixer's input jacks light up to show where it can go.](/img/shots/en/patchera-arrastrando.png)

The cable comes out in a random colour, hangs and swings for a moment until it settles. The colour is saved with the project.

## Unplugging a cable

- **Pull the plug that's in the input** and drop it anywhere. Or take it to another input, to move it.
- `⌫` with the mouse over a jack removes **all** its cables.

## How many cables a jack takes

The rule that keeps everything in order:

- An **audio input** takes a single cable. Plug in another and it replaces the one that was there.
- A **MIDI input** can take several, for example two teletracks into the same interface, and what they bring is mixed. Pulling the plug takes out the last one you plugged in.
- An **output** can go to several inputs.

> **Note:** a channel's input here is the same "input" as in [its detail in the mixer](/docs/mixer). What you change in one place shows in the other.

## Finding out where a cable goes

With lots of crossed cables, rest the mouse over a jack: the bar at the bottom says where it goes, and its cables stay lit above the rest.

![The mouse over the input of channel 3: its cable lights up and the bar at the bottom says it comes from track 1 of the teletrack.](/img/shots/en/patchera-pista.png)

## teletrack's tracks, one by one

A teletrack's panel has an output per audio track (`T1`…`T8`) as well as `MAIN`. At first everything comes out together through `MAIN`, into a single channel.

If you plug a track into a channel of its own, that track **stops playing through `MAIN`**: it comes out only through its channel, with its track volume, pan and effects. That way you don't hear it twice. Unplug it and it returns to `MAIN`.

> **Tip:** take the kick and the bass out to channels of their own to equalize them separately, and leave the rest of the tracks together on `MAIN`.

### Audio into a track

Above the outputs, `AUDIO IN` has an input per track. Run a cable from an input pair of your interface to `T7`, for example, and what you have plugged in there is mixed into track 7, with its effects.

It's the same as choosing the inputs with the track's `I INPUT` button: what you change in one place shows in the other. And like everything in a track's sound, it belongs to the **part** in use, which is written next to `AUDIO IN`.

**Another machine** can go in too: take the `OUT` of a telefemme to `T3` and it goes through track 3, with its effects, its scenes and recording. The track's `INP` knob sets how much comes in.

- The machine keeps sounding through its mixer channel. To hear it only through the track, pull that cable.
- Two teletracks cannot listen to each other: they would feed back.
- A cable brings both sides of the pair, in stereo. For just one, in mono, use the button.

A [teletaur](/docs/teletaur) has its own `AUDIO IN` too, with a single input: whatever you plug in there goes through its filter.

## MIDI: IN, OUT and THRU

Each machine has three MIDI jacks:

- **`IN`**: what reaches it.
- **`OUT`**: what the machine plays.
- **`THRU`**: repeats what arrives at `IN`. It's for chaining gear.

To have a teletrack's MIDI tracks play a VST instrument, for example, all it takes is a cable from the `OUT` of one to the `IN` of the other.

![A MIDI cable from the teletrack's OUT to the VST machine's IN; the bar at the bottom confirms it.](/img/shots/en/patchera-midi.png)

An external machine shows the `MIDI IN` and `MIDI OUT` of its ports. And a machine can't be plugged into itself.

> **Note:** these are the same routes as in each machine's MIDI menu. More about that in [MIDI](/docs/midi).

## The mixer outputs

- **`MAIN`** always goes to a pair of outputs on the interface. To change it, take its plug to another pair.
- A channel with **no cable** on its output goes to the master. You don't need to plug anything in for it to sound.
- A channel **plugged into an interface pair** comes out straight through it, without going through the master. That's how you send something to another physical output: an external effect, another desk, a recorder.
- Channels can't be plugged into the pair the master uses.

![The mouse over the output of channel 2, which has no cable: the bar at the bottom says it goes to the master.](/img/shots/en/patchera-directa.png)

## The audio interfaces

The patch bay shows **every** audio interface on the system, not just the one you're using. The ones that aren't open look **switched off**, with their name in grey.

Which one is opened for output and which for input is chosen in the [settings](/docs/settings).

### Cables aren't lost

Cables belong to the interface they were made with. If that interface isn't there (you unplugged it, or you open the project on another computer):

- its cables **aren't lost**, and they don't move to whatever interface is there;
- they stay saved in the project and show switched off in that interface's panel;
- they **come back by themselves** when it's opened again.

> **Warning:** a new cable on the same input (or on the same mixer output) replaces the saved one.

So a project built in the studio, with its many-output interface, can be opened on the laptop without taking anything apart.

## Next steps

- [Connect to the mixer](/tutorials/connect-to-the-mixer): the tutorial, step by step.
- [The mixer](/docs/mixer): the same thing, seen from the channel strips.
- [The patch bay reference](/reference/the-patch-bay): all the rules, in detail.

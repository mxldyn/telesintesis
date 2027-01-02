---
title: MIDI and sync
summary: MIDI routes between machines and gear, each machine's clock, MIDI clock, Ableton Link and MIDI over the local network.
group: Connect
---

The machines in telesintesis talk MIDI to each other and to whatever you have plugged in: synths, drum machines, controllers, another computer. This page covers how those routes are set up and how to get everything in time.

## Routes: who sends to whom

There are two places to do the same thing. Use whichever suits you.

### The machine's MIDI menu

In the title bar of teletrack and telefemme there's a **midi** button. It opens a menu with the other machines, the ports and that machine's clock:

- **midi in**: the machines and ports it receives from.
- **midi out**: the machines and ports it sends to.

They are the same cables as in the patch bay: what you change here changes there. You can tick several, and your choices are saved with the project. `↑` `↓` and `Enter` choose; `Esc` or a click outside closes it.

![A teletrack's MIDI menu: the machines and ports in and out at the top, and the clock source below, following the composer.](/img/shots/en/midi-menu.png)

### The patch bay

`Shift` + `Tab` opens the patch bay, where every machine has **MIDI IN**, **OUT** and **THRU** jacks. Drag from an output to an input and the cable is there.

![The patch bay with a freshly run MIDI cable: from the teletrack's MIDI OUT to the VST machine's MIDI IN.](/img/shots/en/midi-cables.png)

Everything about cables is in [The patch bay](/docs/patch-bay).

> **Tip:** a device you plug in while the program is running shows up in the lists when you open the settings or a machine's MIDI menu. No restart needed.

## What teletrack listens to

- **Notes on channels 1 to 8** trigger audio tracks 1 to 8. The note, relative to C4, is the transposition; velocity is the volume.
- **MIDI tracks (M1 to M8)** send, on their channel (`CHAN`), chords of up to 4 notes, with velocity, length, arpeggiator, two CCs and bank/program.
- **THRU**: a MIDI track with an input channel chosen forwards live, on its `CHAN`, the notes, controllers and pitch bend it receives. It lets you play an external synth from your keyboard without recording anything, even with the transport stopped.

With a generic controller, **CC 1** is the crossfader and **CC 70 to 77** are the first eight parameters of the current page (on a telefemme, a teledrumz or a teletaur, the eight knobs of its thumbnail). If you own an APC40 mkII, see [its page](/docs/apc40).

## Each machine's clock

In the same MIDI menu, the **clock source** section decides where that machine takes its time from:

| Source | What it does |
|---|---|
| `int` | Runs at its own tempo. A **tempo** row appears; adjust it with `−` `+`, the scroll wheel or `←` `→`. It starts and stops with the composer. |
| `ext · composer` | Follows the composer. This is the usual setting. |
| `ext · <port>` | Follows the clock coming in on that MIDI port. |

![The same teletrack with the clock source on "int": the "tempo" row appears with its own value, and the title bar now says so.](/img/shots/en/midi-reloj.png)

If you switch to `int` while it's playing, the machine carries on from where it was. And whenever it isn't following the composer, the title bar says so next to the button: `INT 128.0 BPM`, `EXT Digitakt`.

> **Tip:** two teletracks at different tempos in the same project: leave one on `ext · composer` and set the other to `int`.

## MIDI clock: sending and following

The global clock is set up in the [settings](/docs/settings), on the **midi** tab.

### Sending tempo to your gear

Under **midi clock out**, tick the ports that should receive the composer's clock (24 ppq with start/stop). You can tick several, and they apply to every project.

### Following an outside clock

1. Under **midi clock in**, choose the port it arrives on.
2. Under **transport clock**, switch to `ext`. That's the same as the **ext** button in the top bar.

From then on, the transport follows the clock on that port.

## Ableton Link

The third **transport clock** option is `link`. The composer joins the **Ableton Link** session on the local network: every program that has it switched on (another computer running telesintesis, Live…) shares tempo, bar position and play/stop. There are no ports or addresses to choose.

- Whoever hits play starts on the others' next bar. If you're alone, it starts right away.
- A tempo change by one is a tempo change for all.
- Whoever joins takes the session's tempo.

Next to it you'll see how many others are there, and the button in the top bar changes to `LNK`: lit when someone else is around. A click turns it off. MIDI clock out keeps going regardless.

## MIDI over the local network

Every list of MIDI inputs and outputs has one extra port: **telesintesis net**. It joins the computers running telesintesis that use it: what one sends through it reaches the others. Notes, CCs, program changes and clock travel both ways.

- They find each other on their own, over whatever network joins them: Wi-Fi, an Ethernet cable or a direct Thunderbolt/USB4 cable between the two.
- Next to the name it says how many are connected (in the screenshots above, `0`).
- Nothing goes out to the network until something uses it, and a new project doesn't add it by itself.
- If the connection drops, it reconnects.

> **Note:** to share just the tempo between computers, `link` is a better choice than clock over the network.

## External machines

A real synth or drum machine can be one more machine in your project. An external machine brings three things together:

- the MIDI port we receive from,
- the MIDI port we send to,
- and the audio interface inputs its sound comes back on.

They're declared in the project file:

```toml
[[composer.external]]
name = "digitone"
midi_in = "Elektron Digitone"
midi_out = "Elektron Digitone"
audio_in = [3, 4]
```

Every external machine with `audio_in` is a mixer channel: mix it and add effects to it like any other.

> **Warning:** the audio comes in through the **input** interface chosen in the [settings](/docs/settings). With none chosen, those channels stay silent. The first time, macOS asks for microphone permission.

Without a project, every MIDI port on the system shows up as an external machine: the machines send to them and listen to them.

## Where to go next

- The full details: the [MIDI reference](/reference/midi) and [external machines](/reference/external-machines).
- Getting a machine's audio into a channel: the [Connect to the mixer](/tutorials/connect-to-the-mixer) tutorial.
- Every key: the [keys reference](/reference/keys).

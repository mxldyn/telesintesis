---
title: Effects
summary: The effect chain on each teletrack track, the built-in plugins, effect p-locks and teleplug plugins.
group: teletrack
---

## A track's chain

Every audio track in teletrack has its own effect chain: the sample goes in at one end, passes through **up to four effects** in order and comes out into the track's volume and pan.

The chain lives on the **FX** page. From the teletrack window, press `PgDn` until you reach it, or click the `fx` tab.

![The kick's FX page: the chain drawn as nodes (sample, filter, delay, reverb, output) and, below, the filter's knobs with its response curve.](/img/shots/en/efectos.png)

The chain is drawn as a row of **nodes**. The sample is on the left, the output on the right, and the effects in between. The knobs of the selected effect appear underneath.

## Adding, changing and removing

Everything is done with the mouse on the nodes:

- **`+`** adds an effect at the end: it opens a menu with everything available.
- **Clicking a node** selects it and shows its knobs.
- **Clicking again** on the selected node opens the menu to change its plugin.
- **`×`** removes it. The ones after it move up a place, taking everything with them.

![The menu opened by the + button: the fourteen built-in effects and, at the end, the entry for loading a VST plugin.](/img/shots/en/efectos-agregar.png)

From the keyboard, `Shift` + `←` `→` moves to the previous or next effect, and `⌫` with the focus on the node removes it. It asks first: `Enter` confirms. If you change your mind, `⌘Z` undoes it.

> **Note:** the built-in effects start with `MIX` at 0. Freshly added, they change nothing: you have to bring the mix up to hear them.

## Reordering

Order matters: a delay before a filter doesn't sound like a delay after one. To change it, **drag a node**: while you move it, a marker shows where it will land.

Each effect takes its knobs, p-locks, scene locks and the LFOs that move it along with it. And it keeps sounding without a break: the tail of a delay or a reverb isn't lost when you reorder.

## Turning effects on and off

Every node has a **switch**: the light to the left of the `×`. One click turns it off and another turns it back on (or press `o` with the focus on the node).

When it's off, the sound passes straight through. The effect stays in the chain, with its name greyed out and all its knobs kept, ready to come back. It's the way to compare with and without the effect without losing your settings.

## Copying and pasting an effect

With an effect selected in the chain:

- **`⌘C`** copies the plugin and how its knobs are set.
- **`⌘V`** pastes it into whichever track you're on, in this pattern or another.

It goes in as one more effect, right after the selected one, without overwriting anything. If the track's four slots are already taken, nothing is pasted and the bottom line says so.

> **Warning:** what travels is the plugin with its base values. P-locks and scene locks are not copied.

## The built-in effects

teletrack comes with fourteen:

| Effect | What it's for |
|---|---|
| **Filter** | high-pass and low-pass with resonance; `SLOP` picks the slope, 12 or 24 dB per octave |
| **Delay** | stereo echo with a time per channel |
| **Reverb** | the general-purpose reverb |
| **Dark Reverb** | wide, stereo, with long tails |
| **Plate Reverb** | a dense plate with a gate |
| **Spring Reverb** | springs |
| **Chorus** and **Flanger** | modulation; modelled on the Octatrack's |
| **Phaser** | 2 to 10 stages |
| **Tremolo** | vintage, with four waveforms and tempo sync |
| **Comb Filter** | a comb filter tuned to a note |
| **Spatializer** | widens the stereo image |
| **Compressor** | a compressor with attack, release, threshold and ratio |
| **DJ EQ** | the three-band equaliser from the mixer channels |

The **filter** draws its response curve, from 20 Hz to 20 kHz, and the curve follows the knobs as you move them.

The **delay** deserves a closer look:

![The delay's knobs: a time per channel (TM L, TM R), SYNC, feedback, mix, the SEND switch, the mode (tape, jump, fade), PING and WET.](/img/shots/en/efectos-delay.png)

- **TM L** and **TM R** are the time for each channel. They snap to musical fractions (1/16, 1/8, 3/16, 1/4…), and with **SYNC** the two move together.
- **MODE** says what happens when the time changes: `TAPE` glides and shifts the pitch, `JUMP` jumps and `FADE` crossfades.
- **PING** bounces the echo from one channel to the other.

### The SEND switch

The delay and the four reverbs have a **SEND** switch next to `MIX`. With it on, `MIX` becomes a console-style send: it sets how much goes **into** the effect, and what comes out passes at full level.

You hear the difference when you close `MIX`: without the switch, the tail is cut; with it, the echoes already sounding carry on until they die away by themselves.

> **Tip:** `SEND` plus a p-lock is the recipe for sending a single hit to the reverb and letting its tail fade over the rest of the bar.

A knob-by-knob description of every effect is in the [plugins reference](/reference/plugins).

## Effect p-locks

Effect knobs take **p-locks**, just like the sample's: a different value for a single step.

1. In the sequencer, select the step and press `k` to hold it.
2. Move the effect's knobs. They turn red: the change belongs to that step.
3. `Esc` releases the step.

![Step 5 of the kick held, with the filter's low-pass and resonance p-locked: both knobs in red, and the panel below lists them as "fx1 lp" and "fx1 reso".](/img/shots/en/efectos-plock.png)

This lets a filter close on one hit and open on the next, or a delay appear only on the last note of the bar.

Effect knobs can also be stored in **scenes**, to sweep them with the crossfader, and be the destination of an **LFO** (an LFO can move the first eight knobs of an effect). Both are covered on the [teletrack](/docs/teletrack) page.

## What a teleplug plugin is

All of teletrack's effects are **teleplug** plugins, telesintesis's own format. They have one peculiarity: **they have no interface of their own**. The plugin declares its parameters and teletrack builds the screen from knobs, switches and buttons. That's why they all look and behave the same, and all accept p-locks, scenes and LFOs without any extra work.

A teletrack effect has up to nine controls.

There are two kinds:

- **Native**: the fourteen built-in ones, which ship inside the program.
- **Community**: `.wasm` files you copy into the `~/.telesintesis/plugins/` folder.

`.wasm` plugins run isolated, in a *sandbox*. If one hangs or fails, it goes into bypass and **the audio keeps going**: a broken plugin doesn't bring down the session.

> **Note:** how to build and install a `.wasm` plugin is in the [plugins reference](/reference/plugins).

## Effects elsewhere

The track's chain isn't the only place with effects:

- **The mixer** has effects per channel too, which act on the whole machine rather than on a single track. See [The mixer](/docs/mixer).
- **VSTs** can be loaded from the same effect menu (the last entry, `vst plugin…`). How they work is in [VST](/docs/vst).

A rule of thumb: what belongs to one sound (the bass filter, the echo on a snare) goes in its track's chain, where it can be p-locked. What belongs to the whole (a shared reverb, a bus compressor) goes in the mixer.

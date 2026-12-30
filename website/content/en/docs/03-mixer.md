---
title: The mixer
summary: The sixteen channels on the main screen, the sends to reverb and delay, the detail of each channel and the master.
group: The composer
---

## Sixteen channels and a master

The mixer takes up the bottom of the [composer](/docs/composer). It has **sixteen channels** and, on the right, the **master**, which is where everything comes out.

Every machine you add feeds the first free channel by itself, so at the start there's nothing to connect.

![The full mixer: sixteen strips with pan, sends, fader and meter, and the master on the right.](/img/shots/en/composer.png)

## A strip, from top to bottom

- **The header**: the channel number and its name (that of whatever feeds it). A click on it, or on its three dots, opens the channel detail.
- **`pan`** and the sends **`a`** and **`b`**: three knobs.
- **The fader**, with its meter next to it.
- **At the foot**: the dB, and the **`M`** (mute, blue) and **`S`** (solo, red) keys.

Knobs and faders are dragged or moved with the wheel: up means more.

| Key or gesture | Action |
|---|---|
| `←` `→` | previous / next channel |
| `↑` `↓` · `PgUp` `PgDn` | volume |
| `m` | mute |
| `Enter` | opens the channel detail |
| `⌫` or `Del` | the fader returns to 0 dB |
| `⌫` after touching a knob with the mouse | that knob returns to its place (the centre, or zero for the sends) |
| click on the dB | drops the channel to the minimum (`-inf`) |
| `1`…`0` · `Q`…`Y` (with no machine selected) | mute channels 1 to 10 · 11 to 16 |

## Sends and returns

Channels **15** and **16** come set up as **returns**: 15 is called `reverb` and 16, `delay`. Out of the box, send `a` of the channels goes to 15 and send `b` to 16.

So to put reverb on something there's nothing to build: turn up the `a` knob on its strip. For delay, the `b` knob. The fader of channel 15 or 16 sets how much of that effect comes back into the mix.

![Channel 15 on the inside: no input of its own, a reverb in the chain and the output to the master.](/img/shots/en/mixer-retorno.png)

> **Tip:** a return is a channel like any other. You can change its effect, add another one after it or use it for something else.

## The three views

On the main screen, `Tab` cycles through three sizes of the mixer:

1. **Full**: pan and sends, and the fader with its meter standing tall. It's the everyday view.
2. **Knobs**: the **equalizer** appears in a column, and larger (`high`, `mid`, `low`), with the two knobs for its crossovers below; then pan and sends, and the fader lying on its side.
3. **Collapsed**: just the channel labels. It hands the window over to the canvas.

![The knobs view: each channel's three-band equalizer, with its crossovers at 250 Hz and 2.5 kHz.](/img/shots/en/mixer-perillas.png)

![The collapsed mixer: only the headers, and all the room for the machines.](/img/shots/en/mixer-colapsado.png)

### The equalizer

It's a DJ mixer's equalizer, made for playing:

- Each knob, **at the centre, does nothing**.
- At **minimum** it removes its band completely.
- At **maximum** it boosts it by 6 dB.
- The crossovers start at 250 Hz and 2.5 kHz, and move with the two small knobs: 80 to 800 Hz for the lower one and 0.8 to 8 kHz for the upper one.

It comes after the channel's effects and before the sends and the fader. The knobs snap to the centre, so you can get back to neutral without looking.

## The channel detail

`Enter` on a channel (or a click on the three dots in its header) opens its detail. At the top you see the **signal path** as a chain of nodes:

**INPUT → up to four effects → OUTPUT**, and hanging below, the two **sends**.

A click on a node shows its controls underneath.

### Input

Where the channel comes from: a machine, an external machine with audio or a pair of inputs on the interface (`IN 1/2`, `IN 3/4`…). Next to it is the input **gain**, from −24 to +23.6 dB (at 0 dB it does nothing), and the meter of what enters the chain, with that gain already applied.

> **Note:** the input pairs appear once an input interface is chosen in the [settings](/docs/settings).

### Effects

The `+` in the chain opens the menu to add an effect; there's room for up to four. Another click on the selected effect changes it and `×` removes it. They're the same effects as in teletrack, with the same knobs: they're covered in [Effects](/docs/effects).

### Output

Where the channel goes: to the master, to another channel or straight to a pair of physical outputs on the interface. The **volume**, the meter of what goes out, the pan, mute and solo are here too.

### Sends: PRE or POST

Each send says which channel (or output pair) it feeds, how much, and where it's tapped:

- **POST** (after the fader): it follows the channel's volume and pan. Turn the channel down and the send goes down with it. That's the usual choice for a reverb.
- **PRE** (before the fader): volume and pan don't change it; mute does silence it. It's useful for building a separate mix, for headphones for instance.

The drawing shows it: a POST send hangs from the output node; a PRE send, from the node before it.

![The detail of channel 1: the signal path at the top and, selected, send A, which goes to channel 15 (reverb) post fader.](/img/shots/en/mixer-envio.png)

### From the keyboard

`Tab` and `Shift` + `Tab` step through the nodes, `←` `→` move the node's knob, `f` switches PRE / POST on a send, `e` adds an effect and `Esc` goes back to the mixer. The full table is in the [channel reference](/reference/the-channel).

Double-click a knob to return it to 0 dB (the pan, to the centre). At the top, in the title bar, the `name` field lets you give the channel a name.

## The master

The `master` opens the same way: `Enter` on its strip or a click on its header. It's one more channel, **without sends**:

- Its **input** is whatever the channels send it. The list shows them, and choosing one opens that channel.
- Then come up to four effects, for the whole mix.
- Its **output** has the volume, the meter and the pair of interface outputs it leaves through (`OUT 1/2`, `OUT 3/4`…).

![The master on the inside: the channels that reach it, its gain, and the output through OUT 1/2.](/img/shots/en/mixer-master.png)

> **Warning:** channels aren't offered the pair used by the master as a direct output.

Everything you change on a channel's input or output also shows up as a cable in [the patch bay](/docs/patch-bay): they're two ways of looking at the same thing. The [Connect to the mixer](/tutorials/connect-to-the-mixer) tutorial walks through it step by step.

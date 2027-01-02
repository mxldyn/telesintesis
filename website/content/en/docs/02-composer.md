---
title: The composer
summary: The canvas where the machines live, the transport, the tempo and the keys for moving between views.
group: The composer
---

## The main screen

The composer is the screen you always come back to. At the top, the transport bar; in the middle, the **machine canvas**; at the bottom, the [mixer](/docs/mixer). Each machine in the project appears on the canvas as a **thumbnail**: a small front panel with its most-used controls, so you can play it without opening it.

![The composer with two machines: a teletrack and a VST machine, each on its own mixer channel.](/img/shots/en/composer-dos-maquinas.png)

The header of each thumbnail shows its name and the mixer channel it feeds (`→ ch 01`). The one with the sky blue border is the **selected** one: the keys go to it.

## Moving the thumbnails

The canvas is yours: arrange the machines however suits you.

- **Drag** a thumbnail by its header, or by any part of its body that isn't a button.
- They move in 8-pixel steps and **can overlap**: the last one you touched stays on top.
- Each one's position is saved with the project.

![One thumbnail dragged over another: the last one touched stays on top.](/img/shots/en/composer-mover.png)

The canvas doesn't end at the window. Take a thumbnail to the right or bottom edge and the canvas scrolls by itself and keeps going. Afterwards you move around it with two fingers on the trackpad, in any direction, with the wheel (`Shift` + wheel for sideways) or by dragging the background. The bar on the edge tells you which part you're looking at, and you can drag it too.

## Focus and the arrow keys

On the keyboard, the **arrows** move the focus to the nearest thumbnail in that direction, and the canvas scrolls to show it.

| Key | Action |
|---|---|
| arrows | focus the thumbnail on that side |
| `Enter` | open the selected machine |
| a click on the header | just selects it; two clicks in a row open it |
| `\|` | next machine (after the last one, the first) |
| `⌘D` | duplicate the selected machine |
| `⌫` or `Del` | remove the selected machine (asks for confirmation) |

## Adding a machine

The `+ add machine` button sits in the bottom right corner of the canvas, and stays put even when you scroll the canvas. A click (or `Enter` on it) opens the list of types.

![The list opened by the "+ add machine" button, with the available types.](/img/shots/en/composer-agregar.png)

Pick one and that's it: the machine appears in the first free spot on the canvas and feeds the **first mixer channel that has no input** (and isn't a send return). There's nothing to connect by hand.

- You can have up to **six machines** at once.
- You can have more than one of the same type: the second teletrack is called `teletrack-2`, and each has its own channel.

For a VST instrument, see [Add a VSTi](/tutorials/add-a-vsti).

## Duplicating and removing

With a machine selected, `⌘D` **duplicates** it: a new machine appears with everything the original had, on the first free channel, and with the same volume, pan and sends as the original's channel.

![After ⌘D: a teletrack-2 identical to the first, already connected to channel 2.](/img/shots/en/composer-duplicar.png)

It's covered step by step in [Duplicate a machine](/tutorials/duplicate-a-machine).

To **remove** a machine, select it and press `⌫` or `Del`. It asks for confirmation: `Enter` or `y` removes it, `Esc` or `n` cancels. Its channel is left with no input and its MIDI routes are taken out.

> **Warning:** adding, duplicating or removing a machine starts the undo history over. `⌘Z` won't bring back a removed machine.

## The transport

The space bar (or a click on the `play` / `stop` button on the bar) starts and stops everything. To its right, `1.1` shows the bar and beat it's at.

### The tempo

| Key | Action |
|---|---|
| `-` `=` | tempo −1 / +1 |
| `_` `+` | tempo −10 / +10 |
| click on the BPM | opens the tempo large |

In the tempo window, the **wheel** over the number moves it: slowly, in steps of 0.1; rolling faster, in steps of 0.5 and 1 BPM. Double-click the number (or just start typing) to type it in, with one decimal if you like (`111.1`): `Enter` applies, `Esc` cancels. A click outside closes the window.

![The tempo window: the number shown large and, below it, the nudge − and nudge + buttons.](/img/shots/en/composer-tempo.png)

### Nudge: pushing without changing the tempo

The `nudge −` and `nudge +` buttons are for lining up with something playing outside that isn't connected over MIDI, like a turntable. While you hold one down, the transport runs up to 3 % slower or faster (1 % with `⌘`) **without changing the tempo**. It eases in and out, and while it lasts the BPM shows the speed it's really running at. When you let go it returns to its tempo, shifted by however much you pushed it.

### The metronome

`click`, to the left of `play` / `stop`, turns the metronome on and off. With the transport running you hear a short click on every quarter note, higher and louder on the first beat of each bar. When it's on, the button pulses with every quarter note.

Where it comes out (the `CUE` listening output or `MAIN`) and its level are chosen in the [settings](/docs/settings), and are remembered for every project.

### Following an external clock

- **`ext`**: the transport follows the MIDI clock arriving at the port chosen as MIDI CLOCK IN. Play, stop and tempo come from outside; the space bar and the tempo here do nothing. Another click turns it off and the transport carries on by itself, at its own tempo.
- **LINK**: in the settings you can have the transport join an Ableton Link session on the local network. Every program that has it switched on shares tempo, bar and play/stop. The button on the bar changes to `lnk`.

> **Note:** while following an external clock or Link, nudge does nothing.

The details of both are in the [settings reference](/reference/settings) and in [MIDI](/docs/midi).

## Changing views

| Key | Where it goes |
|---|---|
| `F1` | machine view; `F1` again, the next machine |
| `` ` `` | cycles through the views, like `F1` `F2` `F3` |
| `Shift` + `Tab` | opens [the patch bay](/docs/patch-bay) (and comes back) |
| `Tab` | changes the [mixer](/docs/mixer) view: full, knobs, collapsed |
| `Esc` | goes back |

The complete list of shortcuts is in the [keys reference](/reference/keys).

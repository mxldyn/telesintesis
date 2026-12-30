---
title: VST plugins
summary: Scan your VST 2 and VST 3 plugins, use them as effects in the mixer and in teletrack, and add instruments as machines.
group: Connect
---

telesintesis loads **VST 2 and VST 3** plugins. Effect plugins go in the effect chains, side by side with the built-in ones. Instrument plugins become one more machine in your project: the **VST machine**.

> **Note:** for now, VST plugins work on macOS only.

## First, scan

The program doesn't look for plugins on its own: you have to ask once. Open the settings (`⌘;` or the **config** button) and go to the **vst plugins** section:

- `system folders` turns on or off the folders where the system installs plugins: `/Library/Audio/Plug-Ins/VST` and `VST3`, plus the same ones in your user folder.
- `custom folder` turns on or off a folder of your own, which you pick with `browse…`.
- `rescan` walks those folders and builds the list.

Below, you'll see how many effects and instruments it found and how many failed to load. The list is saved, so you only need to scan again when you install or remove plugins.

![The settings sheet: bottom right, the "vst plugins" section with its four buttons. Here nothing has been scanned yet.](/img/shots/en/config-hoja.png)

> **Tip:** each plugin is tested in a separate process. If one is broken or hangs, the scan sets it aside and carries on with the rest.

## A VST as an effect

In the chain of a mixer channel (or of the master), click the `+` or press `e`. The last row of the menu is `vst plugin…`.

![The detail of channel 01 with the effect menu open: after the built-in effects, the last row is "vst plugin…".](/img/shots/en/vst-canal.png)

Once inside, the menu lists the **brands** in alphabetical order and, inside each one, its **plugins**. `< ..`, `Esc` or `←` go back one level. Pick one: it loads, it's wired into the chain and its window opens.

The window floats over the program's. Close it with `Esc` or with its own button: the plugin keeps sounding.

### The effect panel

Below the chain, where any effect shows its knobs, a VST has its own controls:

| Control | What it does |
|---|---|
| `OPEN` | Opens the plugin window. |
| `ASSIGN` | Enters assign mode: every control you touch in the plugin window becomes a knob on the panel. Up to 12. |
| `SAVE` | Saves the plugin's state as a preset, under the name you give it. |
| The display next to it | Shows the current preset; a click opens the list of saved ones. |

In assign mode, a click on a knob selects it and `⌫` or `Del` removes it. Press `ASSIGN` again, or close the window, to finish.

Presets live in `settings/<plugin name>.telepresets`, next to the project. And even if you never save one, the plugin's state is saved with the project: open it again and everything comes back as it was.

### On a teletrack track

The menu, the window and the presets are the same. Three things change:

- Assigned knobs are teletrack parameters like any other: they run from 0 to 127 and take p-locks and scene locks. LFOs reach the first eight.
- The plugin in a slot is a single one for every part: each part stores its own knob values, and the rest of the state is shared.
- `Enter` on a VST opens its window.

> **Warning:** in teletrack, presets need the project's `settings/` folder, so you must have saved the project at least once.

More about effect chains in [Effects](/docs/effects).

## Instruments: the VST machine

A VST instrument is added like any other machine. Click **+ add machine** and choose `vst machine`: you get the instrument brands and, inside each one, its plugins. Pick one and the machine appears on the first free mixer channel, with the instrument loaded and its window open.

![The "add a machine" menu: the second row is "vst machine", a VST instrument played by MIDI.](/img/shots/en/vst-menu.png)

### Everything is on the thumbnail

The VST machine **has no screen of its own**. Its thumbnail carries the instrument's name and holds everything: that's why `Enter` doesn't open a detail view, it opens the plugin window.

![On the right, a VST machine called "acid bass": OPEN, ASSIGN, SAVE and the preset display at the top; MIDI IN and CH; six assigned knobs; and A, the crossfader and B.](/img/shots/en/vst-composer.png)

| On the thumbnail | What it's for |
|---|---|
| `OPEN` | Opens the plugin window (`Esc` closes it). |
| `ASSIGN` | Assign mode: whatever you touch in the plugin becomes a knob. Up to 9: six on top and three below. |
| `SAVE` and the display | Save and load presets. In the list, each one has its number (`01`, `02`…). |
| `MIDI IN` | Where notes come from: other machines in the project and MIDI input ports. You can tick several. |
| `CH` | The MIDI channel it listens to: `ALL` or one of the sixteen. |
| `A`, crossfader, `B` | Two versions of the sound and the path between them. |

Move the knobs by dragging or with the scroll wheel. Click the number under a knob to **type the value**: `Enter` sets it, `Esc` leaves it as it was.

> **Note:** if a project's plugin isn't installed or fails to load, the thumbnail says so in red, as in the screenshot. The knobs and everything else stay saved.

### A, B and the crossfader

It works like in teletrack. Click `A` (or `B`): it stays pressed. From then on, whatever you set on a knob is **its value on that side**, and meanwhile you hear that side. Another click, or `Esc`, releases it.

After that, the crossfader takes each knob from its A value to its B value. Knobs with nothing pinned don't move.

![With A pressed, the knobs that have something pinned on that side turn red: here, cutoff and resonance.](/img/shots/en/vst-lado-a.png)

With neither side pressed, a small light next to the knob tells you it has something pinned. With a side pressed, `⌫` or `Del` clears the selected knob.

### Playing it from teletrack

1. In the VST machine's `MIDI IN`, tick the teletrack.
2. Set the same channel on a teletrack MIDI track (`CHAN`) and on `CH`.

A **program change** on that channel loads the preset with that number (program 1 is `01`). Since that's the MIDI track's `PROG`, the sound can change with the part.

The step-by-step is in the [Add a VSTi](/tutorials/add-a-vsti) tutorial; MIDI cables are covered in [MIDI](/docs/midi).

## Good to know

- VST plugins run inside the program: if one crashes, it takes everything down with it. Save often.
- VST 2 plugins built only for Intel won't load on an Apple Silicon Mac. The scan counts them among the ones that failed.
- If a plugin exists in both formats under the same name, the menu shows the VST 3.

The full details are in the [VST reference](/reference/vst).

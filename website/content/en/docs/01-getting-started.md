---
title: Getting started
summary: What you see when telesintesis opens, how to save and open a project, and where to go next.
group: Start here
---

## What you see when it opens

telesintesis always opens on the same screen: the **composer**. It's your workbench, and it has three parts:

- **The top bar**: the transport, the tempo and the project buttons.
- **The machine canvas**: the big space in the middle, where each machine lives as a thumbnail.
- **The mixer**: sixteen channels and the `master`, at the bottom.

If you open it without telling it which project you want, it starts with a demo beat, so there's something to listen to from the first minute.

![The composer with the demo project: the bar at the top, a teletrack thumbnail with its beat in the middle, the mixer at the bottom.](/img/shots/en/composer.png)

The very last line of the window is a hint that changes with where you are: it reminds you of the keys that work on that screen. When you don't know what to do, look there.

## A new project

A new project starts with a single machine: an empty **teletrack**, already connected to channel 1 of the mixer. Its screen says `no sample` because you haven't loaded any sound yet.

![A brand-new project: an empty teletrack on channel 1, and the reverb and delay returns waiting on channels 15 and 16.](/img/shots/en/primeros-nuevo.png)

From here there are two ways to go: open that teletrack and start loading samples, or add more machines with the `+ add machine` button. Both are covered in the pages that follow; the list is at the end of this one.

## The top bar

From left to right:

| On the bar | What it is |
|---|---|
| the project name | the file you're working on |
| `click` | turns the metronome on and off |
| `play` / `stop` | starts and stops the transport (the space bar does the same) |
| `120.0 bpm` | the tempo; click it to open it large |
| `midi in│out` | two lights: they flash when MIDI comes in or goes out through the external ports |
| `ext` | the transport follows an external MIDI clock |
| `1.1` | the bar and beat the music is at |
| `cpu` | how hard the audio is working your computer; from 80 % it turns red |
| `open` · `save` · `save as` | the project |
| `config` | the general settings (also `⌘;`) |

The tempo, the metronome and the `ext` button are explained in full in [The composer](/docs/composer).

> **Note:** the settings (audio interface, buffer size, clock ports, metronome output) don't belong to the project: they apply to all of them. They're covered in [Settings](/docs/settings) and, in full, in the [reference](/reference/settings).

## Saving

`⌘S` (or the `save` button) saves the project. The first time it asks where; after that it saves straight to the same file, no questions asked.

![The save dialog: folders at the top, the name in the middle, and the checkbox to copy the samples next to the project at the bottom.](/img/shots/en/primeros-guardar.png)

The dialog is a folder browser:

- `↑` `↓` choose; `Enter` or a click goes into a folder; `←` goes up.
- `N` (or the `new folder` button) creates a folder right there.
- The name goes at the bottom. With `.teleproj` it's saved as is, in the folder you're looking at. **Without an extension** it gets a folder of its own: `live` ends up as `live/live.teleproj`.
- `Enter` (outside the list) or `⌘S` again confirms.

If you leave **copy samples into the project folder** checked, any sounds that live elsewhere are copied to `samples/`, next to the project, along with their slices. That's how you keep a whole project in a single folder, ready to take to another computer.

`⌘⇧S` (or `save as`) always asks where, and warns you before overwriting a file that already exists.

> **Tip:** projects are text (TOML inside). You can read them in any editor, compare versions and keep them in a repository.

## Opening

`⌘O` (or the `open` button) shows another folder browser, which starts in the current project's folder and lists the projects in each one.

![The open dialog, with the projects in the folder and the recent button.](/img/shots/en/primeros-abrir.png)

- `↑` `↓` choose, `Enter` or a click opens, `⌫` or `←` goes up a folder.
- `Tab`, `R` or the `recent` button shows the last projects you opened or saved.

The project loads while the program keeps running: there's nothing to close, only the transport stops. Each teletrack remembers which pattern it was on and picks up from there.

## Undo and redo

Mistakes are free. `⌘Z` undoes and `⌘⌥Z` redoes (also `⌘⇧Z` and `⌘Y`), on any screen. It covers the mixer, the routing, the tempo and everything you edit inside the machines.

A "step" is whatever happens between two clicks or key presses: dragging a knob from one end to the other, or painting several trigs in one go, is undone all at once. The history is long: up to 2000 steps.

> **Warning:** the history starts over when you open another project and when you add, duplicate or remove a machine. `⌘Z` won't undo those.

> **Note:** outside macOS, every `⌘` shortcut uses `Ctrl` instead.

## Where to go next

- **[The composer](/docs/composer)**: moving machines around the canvas, adding and duplicating them, the tempo and the metronome.
- **[The mixer](/docs/mixer)**: the sixteen channels, the sends to reverb and delay, and the detail of each channel.
- **[The patch bay](/docs/patch-bay)**: the back of the rack, with real cables.
- **[teletrack](/docs/teletrack)**: the main machine, an eight-track sampler with a sequencer.
- **[Create a teletrack](/tutorials/create-a-teletrack)**: the tutorial that gets your first beat playing, step by step.

And when you want the complete list of shortcuts, it's in the [keys reference](/reference/keys).

---
title: Settings
summary: The settings sheet: audio interface, sample rate, buffer, cue, metronome, MIDI clock, plugins and the project's tuning, plus what to check when the audio drops out.
group: Settings
---

The settings are a single sheet with five tabs: **audio**, **midi**, **plugins**, **look** and **project**. The first four apply to every project; the last one belongs to the one you have open.

## Opening it

Click the **config** button in the top bar, or press `⌘;` (also `⌘,`) from any screen. If something was open on top, it closes.

![The settings sheet on the audio tab: the interfaces on the left; the cue and the metronome on the right.](/img/shots/en/config-hoja.png)

Two things to know before you touch anything:

- **Every change applies right away** and saves itself. There's no OK button.
- It's saved in `~/.telesintesis/config.toml`; what's on the **project** tab, with the project.

At the bottom right you see the version that's running, to compare it with the one on the [download page](/download).

From the keyboard: `↑` `↓` `←` `→` move the focus, `Enter` chooses, `Tab` jumps to the next tab and `Esc` closes.

## Audio

### Output and input

- **audio output**: the interface everything plays through.
- **audio input**: the interface outside sound comes in on. It can be `<none>`.

> **Warning:** switching interface or sample rate cuts the audio for a moment. Best not done mid-song.

If the saved interface isn't connected at startup, the program uses the system output and no input. What you saved isn't overwritten: plug it back in and it's used again.

You need an input for channels that take audio from outside, such as [external machines](/docs/midi). With none chosen, those channels stay silent, and the channel detail reminds you:

![A channel's detail view with no input interface: at the bottom it tells you to pick one in config to use its inputs here.](/img/shots/en/config-entrada.png)

### Sample rate

You get the rates the output interface accepts, between 44.1 and 192 kHz. In the screenshot, the interface offers four and is running at 44.1 kHz.

### Buffer size

This is the number of frames per block requested from the interface: `auto` (whatever it has), 128, 256, 512, 1024 or 2048. Next to it you see the one in use and how long it lasts: in the screenshot, `512 · 11.6 ms`.

| Buffer | What you gain | What you lose |
|---|---|---|
| Smaller | Less latency: snappier response | Handles less load |
| Larger | Handles more load | More latency |

### Cue

- **cue output**: the pair of physical outputs the cue comes out of.
- **cue level**: 0 to 127; 100 is unity. Click, drag or scroll over the bar to move it.

> **Tip:** with an interface that has four outputs or more, send the cue to a different pair from the master and you get pre-listening in your headphones.

## Colors

The **look** tab has nine palettes. Click one and the whole interface changes right away:

| Palette | What it looks like |
|---|---|
| graphite | the factory one: neutral gray and sky blue |
| petrol | petrol blue and mint |
| midnight | dark violet and pink |
| forest | dark green and lime |
| wine | burgundy and peach |
| paper | light and warm, with teal ink |
| mist | light and cool, with blue ink |
| high contrast | black, white and full colors |
| monochrome | grays only, from black to white |

![The "paper" palette, with the settings sheet open.](/img/shots/en/config-paleta.png)

Each color means the same in all of them: what's lit, MIDI, loops, solo and what's recording can always be told apart (in monochrome, by how bright it is). This guide names them as they look in graphite.

> **Tip:** to play in bright light, try one of the two light ones or high contrast.

## The metronome

The metronome is switched on and off with the **click** button in the top bar. On the **audio** tab you choose where it comes out and how loud:

- **metronome output**:
  - `cue`: it goes to the cue output, at the cue level. If the cue goes to a different pair from the master, only the player hears it.
  - `main`: it goes to the master outputs, summed in after the fader. The master volume doesn't move it, and it doesn't show on the master meters.
- **metronome level**: 0 to 127; 100 is unity.

## MIDI clock and sync

On the **midi** tab:

- **midi clock out**: the ports the composer's clock goes to. You can tick several. A ticked port that isn't connected stays in the list, so you can untick it.
- **midi clock in**: the port an outside clock arrives on, or `<none>`.
- **transport clock**:

| Option | Tempo is set by… |
|---|---|
| `int` | The composer. |
| `ext` | The clock coming in on the midi clock in port. |
| `link` | The Ableton Link session on the local network. |

How to use each one is covered in [MIDI and sync](/docs/midi).

## VST plugins

On the **plugins** tab you tell the program where to look for VST 2 and VST 3 plugins:

- `system folders`: the folders where the system installs them.
- `custom folder`: a folder of your own, which you pick with `browse…` (only with `custom folder` switched on).
- `rescan`: walks those folders and builds the list.

Below, you'll see how many effects and instruments it found and how many failed to load. The list is saved in `~/.telesintesis/vst-plugins.toml`: you only need to scan when you install or remove plugins. The rest is in [VST plugins](/docs/vst).

## The project's tuning

Almost every instrument is tuned with A at 440 Hz. On the **project** tab you can change that base, from 400 to 480 Hz: drag the bar, or click the number and type it.

![The project tab: the tuning and, below, how each VST instrument follows it.](/img/shots/en/config-proyecto.png)

telefemme, teletaur and the synthesis in teledrumz always follow it. Each VST instrument works out its own tuning, so you choose how it follows:

| Option | What it does |
|---|---|
| `off` | Nothing: it sounds as the plugin tunes it. |
| `per note` | Each note carries its offset. Exact, but most plugins don't read it. |
| `bend` | A fixed pitch bend. It works in almost all of them, if the range you set next to it with `−` and `+` is the one the plugin has. |

Try `per note` first. If the plugin's pitch doesn't change, check its window for its pitch bend range, choose `bend` and set that one. Diva and ACE, for example, come with 7 semitones down.

> **Warning:** samples and outside gear don't follow it. With another tuning, they'll sound off against the rest.

## Where things are saved

| What | Where |
|---|---|
| The global settings | `~/.telesintesis/config.toml` |
| The list of scanned plugins | `~/.telesintesis/vst-plugins.toml` |
| Each machine's MIDI routes | In the project |
| The tuning | In the project |

## Diagnostics: when something's not right

### The audio drops out

Look at the **cpu** meter in the top bar, next to the bar counter. Then the rule is simple:

- **With the load high**, the processing can't keep up: lighten the project.
- **With the load low**, a larger buffer is the way to go.

If you launched the program from a terminal, the console writes one line per second while there are dropouts: how many there were, the highest load on the audio thread and the buffer.

### The meter moves but there's no sound

Check the **audio output**: make sure it's the interface your speakers or headphones are connected to.

### Outside audio isn't coming in

- Is an **audio input** chosen? With `<none>`, the input channels stay silent.
- macOS asks for microphone permission the first time.

### A MIDI device doesn't show up

Ports are opened when something uses them, also while the program is running. Open the settings or a machine's MIDI menu: the lists refresh there.

> **Note:** to dig deeper there are command-line tools that test the audio, list the MIDI ports and measure the load. They're in the [diagnostics reference](/reference/diagnostics).

Every option in detail: the [settings reference](/reference/settings).

---
title: VST
---

VST 2 and VST 3 effect plugins are used in the chain of a mixer channel (or of the
master) and in the chain of a teletrack track, mixed in with the built-in ones; instrument plugins are machines (see below). For now,
macOS only. What follows applies to both effect locations; what is specific to teletrack is
at the end.

- **Adding one**: in the chain's effects menu (the `+`, or `e`), the last row is
  `VST PLUGIN…`. On entering it, the menu switches to showing the **brands** in alphabetical order (with
  how many plugins each one has) and, on entering a brand, **its plugins**, also in alphabetical
  order and with their format alongside. `< ..` (or `Esc`, or `←`) goes back one level; long
  lists scroll with the wheel, the arrows and `PgUp`/`PgDn`. If a plugin exists in both
  formats under the same name, the VST 3 is shown, and of those that come as `Mono` and `Stereo`
  (the Waves ones), the stereo one. Choosing it loads it, leaves it connected in the chain and opens
  its window.
- **The plugin window** floats above the program's window. It is closed with `Esc` or with its button;
  the plugin keeps sounding.
- **The effect panel** (below the chain, where the knobs of the other effects go):
  - `OPEN` opens the plugin window.
  - `ASSIGN` opens it if it is not open and enters assign mode: every control touched in the
    plugin window becomes a knob on the panel, with the name the plugin gives it
    (like *Configure* in Ableton Live). Up to 12. In this mode, a click on a knob selects
    it and `⌫` or `Del` removes it. `ASSIGN` again (or closing the window) ends it.
  - The knobs are moved by dragging, with the wheel or with `↑` `↓` (`←` `→` choose which one); the
    value reads the way the plugin writes it, and whatever is moved in its window shows up here.
  - `SAVE` saves the plugin's state as a **preset**: it asks for a name (`Enter` saves,
    `Esc` cancels) and, with no name, makes one up (`preset_01`, `preset_02`…). A name that already
    exists overwrites that preset.
  - The display next to it shows the chosen preset; a click opens the list of saved ones, and
    choosing one puts it into the plugin.
- **Where the presets are kept**: in `settings/<plugin name>.telepresets`, next to the
  project. It is a text file with all of that plugin's presets, each with its name.
- **The state is saved with the project**, whether or not a preset has been saved: on saving, each
  plugin writes its state into the `.teleproj` (along with its assigned knobs), and on opening it
  comes back as it was.

The plugin is the same one even if it changes place in the chain, and removing an effect is undone along with
its state. If, when a project is opened, a plugin is not installed or does not load, its place stays in
the chain (it lets the audio through) and the panel says why. At a different sample rate the
plugins are loaded again with their state (the window closes).

### Instruments: the VST machine

A VST instrument is one more machine. In **ADD MACHINE**, `VST MACHINE` enters the instrument
brands and, within each one, its plugins (`< ..`, `Esc` or `←` go back; the wheel,
the arrows and `PgUp`/`PgDn` scroll the lists). Choosing one adds the machine on the
first free mixer channel, with that instrument loaded, and opens its window. (The other
machines that are not teletrack are listed greyed out, with `(soon)`: they cannot be added yet;
projects that already have them still open.)

The machine has no screen of its own: everything is on its thumbnail, which carries the name of the
instrument. That is why it is not opened with `Enter`, and `|`, `` ` `` and `F1` skip it when cycling through the
machines' screens.

- `OPEN` (or `Enter` with the thumbnail selected) opens the plugin window; `Esc` closes it.
- `ASSIGN` opens it and enters assign mode: every control touched there becomes a
  knob on the thumbnail, up to 9: six above and three below. In that mode, a click on a
  knob selects it and `⌫` or `Del` removes it. The knobs are moved by dragging or with the wheel.
  A click on the number below a knob lets you **type the value**: `Enter` (or a click
  elsewhere) sets it and `Esc` leaves it as it was. A number is accepted (`12`, `-3.5`; the
  closest one the plugin has is used) or the beginning of a word on controls with
  options (`mo` → `mono`). While typing, the keys do not act as shortcuts.
- **`A`, the crossfader and `B`**, next to the three lower knobs, as in teletrack. A click on
  `A` (or on `B`) leaves it held down: from then on, whatever is set on a knob is **what it is worth on that
  side**, and meanwhile that side sounds, wherever the crossfader is. Another click (or `Esc`)
  releases it. The crossfader takes each knob from what it is worth on A to what it is worth on B; a knob set
  on one side only is worth, on the other, what it was worth before being set, and those with nothing set do not
  move. With `A` or `B` held down, the knobs that have something set on that side are shown in red (the
  knob and its value), like teletrack's p-locks; with neither held, a light next to the knob
  says it has something set on one side or the other; with the side held down, `⌫` or `Del` clear what is set on the selected knob. The
  crossfader is dragged or moved with the wheel, and everything is saved with the project. Loading a preset
  does not change what is set. With the APC40, with the machine selected, the knobs move the first eight and
  the A-B slider moves the crossfader.
- `SAVE` saves a named preset (empty: `preset_01`…) and the display next to it opens the list
  of saved ones, in `settings/<instrument>.telepresets` next to the project. In the
  list each preset has its number in front (`01`, `02`…, in the order in which they were saved).
- A **program change** arriving on the channel it listens to (`CH`) loads the preset with that
  number: program 1 is `01`. It is the `PROG` of a teletrack MIDI track, so the
  sound can change with the part. If there is no preset with that number, the status line
  says so and nothing changes. The message is not passed on to the plugin.
- `MIDI IN` is where it receives notes from: a dropdown with the other machines in the project
  (`teletrack`, `teletrack-2`…) and the MIDI input ports, each with its light. A click
  ticks or unticks a source (there can be several; the list stays open until you click
  outside). To play it from a teletrack MIDI track: tick that teletrack here and set
  the same channel on the track and in `CH`.
- `CH` is the MIDI channel it listens to: a dropdown with `ALL` and the sixteen channels.
- In the header, as on every machine: which mixer channel it goes to (`→ CH 02`, a click
  changes it), the channel's little square (mute) and the MIDI one (when off, no notes reach it
  and the ones that were sounding are released).

The instrument, its state, its knobs, the MIDI channel and the chosen preset are saved with the
project.

**In teletrack** the menu, the window and the presets are the same; the `OPEN`,
`ASSIGN` and `SAVE` buttons and the preset display go in the header of the effect panel. In addition:

- The assigned knobs (up to 12) are teletrack parameters like those of any
  effect: they go from 0 to 127 and take p-locks and scene locks; the LFOs reach the first
  eight. Moving the control in the plugin window moves the knob, and vice versa.
- The plugin in a slot is **a single one for all the parts** that use it: each part keeps the
  values of its knobs (and sets them on the plugin when it starts sounding), but the rest of the
  plugin's state belongs to all of them.
- `Enter` on a VST opens its window (it does not move on to the next effect, as with the built-in ones).
- A VST copied and pasted onto another track is another plugin, with the same state and the same
  knobs.
- The presets go in `settings/` next to the project, so it has to have been saved
  once. The state and the knobs are saved with the project, inside the teletrack part of it.

VSTs run inside the program, not in a sandbox like the `.wasm` ones: one that crashes takes
everything down with it. VST 2 plugins built only for Intel do not load on a Mac with Apple Silicon (the scan
counts them among those that did not load).

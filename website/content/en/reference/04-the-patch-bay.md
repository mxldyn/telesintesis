---
title: The patch bay
---

`Shift-Tab` from the composer (or `F3`) opens the patch bay: the back of the rack. There is one panel per
machine, one for each audio interface in the system (with its name, its pairs of inputs and of outputs; those that are not open look unlit), one for the `CLOCK`, one per external machine and,
at the bottom, the mixer: the inputs of its 16 channels above and its outputs below, with the master's (`MAIN`) at the end. The round metal jacks are audio (stereo) and the
five-pin ones are MIDI.

- **Running a cable**: drag from an output to an input (or the other way round). While dragging, the jacks
  where it can go light up; the cable comes out in a random colour, hangs and swings until it comes to rest.
  The colour is saved in the project.
- **Pulling it out**: pull the plug that is in the input and drop it anywhere (or take it to another
  input). `⌫` with the mouse over a jack pulls out all of its cables.
- **One audio input, one cable**: the new one replaces the one that was there. **A MIDI input can take several**
  (for example, two teletracks into the same interface) and everything they bring is mixed; if both use the same
  channels, the device receives the notes and programs of both. Pulling the plug takes out the last one plugged in, and
  `⌫` removes them all. An output can go to several inputs. It is the same thing as the channel's input: what is changed here shows there.
- **teletrack** has one output per audio track (`T1`…`T8`) besides `MAIN`. A track plugged into a
  channel **stops sounding through `MAIN`**: it comes out only through its channel, with its track volume, pan and effects, so
  that it is not heard twice. When unplugged it returns to `MAIN`.
- **teletaur's input** (`AUDIO IN`, `IN`): what goes through its filter, from the interface or from another machine. `ext`, in its mix, sets how much comes in.
- **teletrack's inputs** (`AUDIO IN`, `T1`…`T8`, above the outputs): what is mixed into each audio track. They take inputs of
  the interface, or the output of another machine: a telefemme plugged into `T3` goes through track 3, with its effects, and `INP` sets how
  much comes in. It also keeps sounding through its mixer channel, if it has one: to hear it only through the track, pull that cable. A
  single track (`T1`…`T8`) of another teletrack cannot go in, nor can two teletracks listen to each other in a ring: they would feed back.
  They are the same as in the track's `I INPUT` button and, like it, they belong to the current **part**,
  which is shown next to them (`PART 1`): with another part, the cables are that part's. A cable carries the whole pair, in stereo; to take
  only one side (mono) there is the button (it says which machine comes in, but only picks those of the interface), and the patch bay shows it too and says so at the bottom.
- **Mixer outputs**: `MAIN` always goes to a pair of interface outputs (it is changed by taking its plug
  to another pair). A channel with no cable in its output goes to the master; plugged into a pair of the interface it goes
  straight out through there, without passing through the master. Channels cannot be plugged into the master's pair.
- **Cables belong to the interface they were made with.** If that interface is not there (it was unplugged, or the
  project is opened on another computer), its cables are neither lost nor moved to whichever one is there: they stay saved in
  the project, look unlit on that interface's panel and come back on their own when it is opened again. A
  new cable in the same input (or in the same mixer output) replaces the saved one.
- **MIDI**: each machine has `IN`, `OUT` and `THRU`. `OUT` is what the machine plays; `THRU` repeats what
  arrives at its `IN` (this is how devices are chained). An external machine shows the `MIDI IN` and the `MIDI OUT` of its
  ports. They are the same routes as in each machine's MIDI menu, which lists the other machines and the ports, and can also plug and unplug them (those of a `THRU` and of the clock show there when they are plugged). A machine cannot be plugged into itself.
- With the mouse over a jack, the bottom line says where it goes, and its cables stay lit above the rest.

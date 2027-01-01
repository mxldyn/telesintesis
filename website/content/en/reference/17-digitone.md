---
title: "Digitone: import projects and sounds (telefemme)"
---

In the detail view or in PATTERNS, `i` (or the `i import digitone` button, next to the preset) opens a list of folders and files. Files from the Digitone, the Digitone Keys
and the Digitone II are read: the projects (`.dnprj`, `.dn2prj`) and the sounds that Elektron Transfer saves to the computer, and the
SysEx dumps (`.syx`) of patterns, sounds or the whole project. `↑` `↓` move, `→` or `Enter` opens, `←` goes up a
folder and `Esc` closes. With `⇪` on, `i` plays a note: use the button. A file dropped on telefemme's detail view opens directly.

Opening a file changes nothing: the box on the right says what is in it, and each thing has its own button.

- **`p` brings the patterns.** Those of a project take their places, A01 to H16, and replace all 128 of that telefemme; a loose one
  goes into the pattern you are in, and several loose ones to the places they had. If that replaces patterns with steps, it asks first. `⌘Z`
  undoes the whole import.
- **`s` saves the sounds** as your own presets, which are there in every project. Those you already had are not repeated, and a
  different sound with a name already in use gets a number.
- **A click on a sound** puts it on the selected track.

**What comes across**: the FM sounds with their operators, envelopes, filter, amp, effects and LFOs; the steps with up to
eight notes, each with its velocity, length and microtiming; the p-locks (sound locks arrive as p-locks), the conditions and
probabilities, the lock trigs; the length and speed of each track, and the pattern's delay, reverb and chorus. The project's tempo is
reported, but it does not change the host's.

**What does not**: the MIDI tracks and the Digitone II machines other than FM TONE (FM DRUM, WAVETONE, SWARMER) come with
their steps but not their sound; the arpeggiator, the filters telefemme does not have, notes after the eighth of a step and songs
stay out. The box counts what was left out and where (pattern, track, step); songs are not counted. Retrigs, swing and whether a sound is
mono are not read either, and are not counted.

From the VOICE menu of a first generation Digitone come the locked voices (`voices`), the unison and its spread; a track with
one voice, or with two in unison, plays one note at a time. From a Digitone II they are not read.

The engine follows the laws of a Digitone, measured knob by knob on a first generation one: how much each level modulates and how its
envelope lowers it, HARM, FDBK, DTUN, the filter and its resonance, BASE and WDTH, the overdrive, the times, the pan, the delay, the
chorus and the reverb, and how far unison detunes (up to half a semitone, with the square of its spread) (the amp times and the LFO fade come from the measurements published by ChoralRoot FM-1). The reverb is the
one that strays the most: it lasts and darkens the same, but it is not the same room. LEV of B above 96 and how far an LFO moves each
destination are not measured either. An LFO in `free` does not start with the note: each note falls on a different point of its cycle, on the device too, and its `fade` does nothing.

What was imported with version 0.1.1 or earlier used other scales and sounds different: import it again.

Elektron does not publish these formats. What is known about them comes from the work of [DNX](https://github.com/NoiseAndMatter/DNX),
[SYXGRID](https://github.com/xrcstrecords/syxgrid-digitone-ii), [libdigitone](https://github.com/d-huck/libdigitone),
[digitone-syx-toolkit](https://github.com/emnyeca/digitone-syx-toolkit) and [ChoralRoot FM-1](https://github.com/Quixotic7/ChoralRootFM1);
telefemme's reader is its own.

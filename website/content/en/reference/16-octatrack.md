---
title: "Octatrack: import and export (teletrack)"
---

In PATTERNS, `i` (or the `i import octatrack` button) opens a list of folders: the ones that hold an Octatrack
project (`project.work`) appear marked. `↑` `↓` move, `→` enters, `←` goes back, `v` goes to the volumes (the
card), `Tab` switches from import to export and `Esc` closes.

**Import** (`Enter` on a project, or `g`) replaces what that teletrack has: the banks with used
patterns, the parts (as they are now, not the saved ones), the scenes, the sample pool with its trims, slices,
loop, tempo and wait, the trigs with their locks, conditions and microtiming, and the eight MIDI tracks with their arpeggiator.
`s` chooses what happens to the samples: they stay where they are, or they are copied to the project's `samples/` (the project has to
be saved). Slices are saved next to each sample, unless it already had its own. Projects from the
factory system and from octamax (256 STATIC slots) are read. Effects are converted to the tele-fx ones that emulate them
(filter, DJ EQ, phaser, flanger, chorus, spatializer, comb filter, compressor, echo, the three reverbs), and RTRG and RTIM
to the retrig on the SRC page. The parametric EQ, the lo-fi, the Pickup and Neighbor machines and the recorder
trigs do not carry over: the box on the right counts what was left out and where (bank, part or pattern, track), and
`c` copies that report to the clipboard. The project's tempo is
reported, but it does not change the host's.

**Export** (`g`) builds, in the folder being viewed, a folder with the project (`project.work`,
`markers.work`, `bank01`–`16.work`, `arr01`–`08.work`). With `s`, the samples are copied to `AUDIO/` alongside, as in
a set; otherwise, the project references them where they are (this works on the computer, not on the card). `o` chooses which
system it is built for (the twelve arpeggiator scales belong to octamax). The first 16 banks and 64 steps per
track go; samples longer than 30 s go to STATIC slots and the rest to FLEX. The Octatrack plays at 44.1 kHz: anything at
another rate is noted.

The files are read and written with the [ot-tools-io](https://crates.io/crates/ot-tools-io) library,
licensed under GPL-3.0.

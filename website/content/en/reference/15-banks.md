---
title: "Banks: delete, export and import (teletrack)"
---

**Copying a bank**, within a teletrack or from one to another: a click on its letter (or `Shift+B`, the one under the cursor) picks it, and its row is
marked; `⌘C` copies it. Then, with the destination bank picked (or the cursor in it), `⌘V` pastes it. Its 16 patterns go, its 4 parts, the
names and colours, the thumbnail's knobs, the samples with their slices and the VSTs, as separate plugins. If the destination is not
empty, `⌘V` has to be pressed twice in a row: it replaces the whole bank, and undo brings its patterns and parts back. The chain does not change.

In PATTERNS, on the bank under the cursor (also with the buttons at the bottom):

| Key | What it does |
| --- | --- |
| `Shift+D` | deletes the bank: its 16 patterns, its 4 parts and its name. It has to be pressed twice in a row; undo brings it back. The whole row goes away and the banks below move up one place, with their patterns, parts, name and place in the chain (the one that was in C becomes B). There are never fewer than 16: with no added banks, the last row is left empty |
| `Shift+E` | exports the bank: a folder is chosen and a folder of its own is left inside it (the bank's name, or `bank-A`) with a `.telebank` file |
| `Shift+I` | imports a bank: the folder that has the `.telebank` is chosen (it appears marked `bank`) |

To change the order, a bank is dragged by its letter (or its name) up or down: the whole row moves
to the place where it is dropped and the ones in between shift. The letters belong to the place, so they stay in order (a, b,
c…); what is sounding, the chain and the cursor follow their bank. A click without dragging still opens the name.

On the folder screen, `S` decides what happens to the samples. On export: copy them to `samples/` inside the
bank's folder (with their slices), or let the file name them where they are. On import: copy them to the
project's folder, or use them from where they are. The imported bank goes to the bank under the cursor if it is empty and, if
not, to the first empty one: it never replaces anything. Samples the project already has are not loaded twice. The
thumbnail knobs of its parts and the VSTs in its chains travel too; the pattern chain and the mutes do not.

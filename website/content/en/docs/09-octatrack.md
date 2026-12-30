---
title: The Octatrack
summary: Importing and exporting Octatrack projects from teletrack, what carries over and what doesn't, and how to move or rename a project.
group: teletrack
---

## There and back

teletrack is designed along the lines of an Octatrack, so it can **read and write its projects**. You can bring in a set you built on the machine and carry on at the computer, or build something here and take it away on the card.

Both are done from the PATTERNS view. Open teletrack and press `Tab`. The two buttons are at the foot of the view:

![The PATTERNS view: at the bottom, the "i import octatrack" and "e export octatrack" buttons.](/img/shots/en/patterns.png)

| Key | What it opens |
|---|---|
| `i` | import an Octatrack project |
| `e` | export this teletrack as an Octatrack project |

Both open the same screen: a folder list on the left and the options on the right. `Tab` switches between import and export.

## Getting around the folders

| Key | What it does |
|---|---|
| `↑` `↓` | move |
| `→` | open the folder |
| `←` | go back |
| `v` | go to the volumes (that's where the card shows up) |
| `s` | what happens to the samples |
| `g` | go: import or export |
| `Tab` | switch between import and export |
| `Esc` | close |

## Importing

![The import screen: the folder list on the left and, on the right, the samples option and the notice of what will be replaced.](/img/shots/en/octatrack-importar.png)

Find the project's folder. Folders with an Octatrack project inside (a `project.work` file) **show up marked**. With the cursor on one, `Enter` or `g` imports it.

> **Warning:** importing **replaces what that teletrack holds**: its banks, parts, patterns, scenes and samples. If you want to keep what was there, save the project first, or import into a new teletrack. `⌘Z` undoes it.

### What comes across

Nearly everything:

- **The banks** that have patterns in use.
- **The parts**, as they are now (not the saved ones).
- **The scenes**.
- **The sample pool**, with trims, slices, loop point, tempo and wait.
- **The trigs**, with their locks, conditions and microtiming.
- **The eight MIDI tracks**, with their arpeggiator.
- **The effects**, converted to the telesintesis ones that emulate them: filter, DJ EQ, phaser, flanger, chorus, spatializer, comb filter, compressor, echo and the three reverbs.
- **Retrig**: `RTRG` and `RTIM` go to the knobs on the SRC page.

Projects from the factory OS and from octamax are both read.

### What doesn't

A few things have no equivalent and are left out:

- the **parametric EQ**,
- the **lo-fi**,
- the **Pickup** and **Neighbor** machines,
- the **recorder trigs**.

You don't have to guess what was lost: the box on the right **lists what was left out and where** (bank, part or pattern, and track). `c` copies that report to the clipboard, so you can go through it at leisure.

> **Note:** the Octatrack project's tempo is reported, but it doesn't change the telesintesis tempo. If you need it, set it by hand in the top bar.

### Samples on import

The `s` key chooses between two routes:

![The same screen with the samples option set to "copy into the project".](/img/shots/en/octatrack-importar-copiar.png)

- **Leave them where they are**: the project points at the files on the card or in the original folder. It's quick and duplicates nothing, but it needs that folder to stay put.
- **Copy into the project**: copies them to the project's `samples/` folder. The project has to be saved for this.

Slices are saved next to each sample, unless the sample already had its own.

> **Tip:** if you import straight from the card, choose to copy. When you take the card out, the project will keep playing.

## Exporting

![The export screen: the samples, which system it's made for, and the button that creates the project folder in the chosen place.](/img/shots/en/octatrack-exportar.png)

Navigate to the folder where you want it and press `g`. A folder with the complete project is created inside: `project.work`, `markers.work`, the banks and the arrangements.

There are two options:

- **`s`, the samples**: they're copied to an `AUDIO/` folder alongside, as in an Octatrack set, or the project references them where they are.
- **`o`, the system**: which system it's made for, the factory OS or octamax.

![Exporting with the samples copied to AUDIO/ and the project made for octamax.](/img/shots/en/octatrack-exportar-set.png)

> **Warning:** if you don't copy the samples, the exported project works on the computer but **not on the card**: the machine won't find the files. To take it to the Octatrack, copy them.

### The machine's limits

teletrack goes further than the Octatrack in several ways, so exporting trims a few things:

- **The first 16 banks** go.
- **64 steps per track** go. Anything a track has beyond that doesn't travel.
- Samples longer than 30 seconds go to **STATIC** slots and the rest to **FLEX**.
- The Octatrack plays at **44.1 kHz**: anything at another rate is noted in the report.
- The arpeggiator's twelve scales are octamax's.

## Moving or renaming a project

With or without an Octatrack involved, sooner or later you'll want to move a project: to another disk, another folder, another name. teletrack is ready for that.

The project names its samples **relative to its own folder**:

- those inside it, as `samples/x.wav`;
- those in a neighbouring folder, as `../AUDIO/x.wav` (up to three folders up);
- anything further away or on another disk, with the full path.

In practice, that means you can:

- **rename** the project file or its folder, and
- **move it**, as long as you move it together with the folders it uses.

### If a sample doesn't turn up

If, on opening, a sample isn't where the project says, teletrack **looks for it by name**: in the project's folder, in the one above and in the ones inside them. It tells you how many it found that way, and on saving they're named at their new location.

A sample that can't be found anywhere leaves its slot silent and says so in the message bar. The rest of the project opens as usual.

> **Tip:** to make a project easy to move or share, save it with the samples copied inside. Everything ends up in one folder, and moving it moves the whole project.

## Where to go next

- [Octatrack](/reference/octatrack), in the reference, with the full details.
- [Moving or renaming a project](/reference/moving-or-renaming-a-project).
- [Patterns and banks](/docs/patterns): to carry a single bank from one project to another, you don't need to go through the Octatrack.
- [Getting started](/docs/getting-started), for saving and opening projects.

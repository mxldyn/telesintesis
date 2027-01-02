---
title: Patterns and banks
summary: teletrack's PATTERNS view, where you play, chain, copy and name patterns, and manage banks.
group: teletrack
---

## How a song is organised

In teletrack, music is stored on three levels:

- A **pattern** is a sequence: the trigs of all sixteen tracks, with their p-locks.
- A **bank** holds **16 patterns** and **4 parts**. Banks are named with letters (A, B, C…) and patterns with a letter and a number: `A01`, `B07`.
- A **part** is the sound: each track's samples, knobs, effects and scenes. Every pattern uses one of its bank's four parts.

Put another way: the pattern says **when** things play, and the part says **what with**. Several patterns can share the same part.

## The PATTERNS view

From the teletrack window, `Tab` opens the PATTERNS view, and another `Tab` goes back. The `patterns` button in the title bar does the same.

![The PATTERNS view: one row per bank and sixteen patterns in each. The ones with content show their name, colour and part.](/img/shots/en/patterns.png)

Each cell is a pattern. Empty ones are dimmed; those with something in them show their name and part (`p1`…`p4`). The current pattern has a green line under it.

| Key | What it does |
|---|---|
| arrows | move the cursor |
| `Enter` or double click | play that pattern (or queue it, if another one is playing) |
| `{` `}` | previous / next pattern |
| `f` or a click | open the pattern's sheet |
| `r` | name it |
| `1`–`4` | choose its part |
| `⌘C` `⌘V` | copy / paste |
| `Shift` + `Del` | clear it |

## Playing and queueing

With the transport stopped, `Enter` chooses the pattern that will play. **While the music is running, the change is queued**: the new pattern waits its turn, and blinks while it does.

How long it waits is set by the **change** row on the sheet (or the `c` key):

| Rule | When the queued pattern comes in |
|---|---|
| **end** | when the current pattern finishes |
| **bar** | on the next bar |
| **beat** | on the next beat |
| **now** | immediately |
| **jump** | on the next beat, without going back to step 1: it carries on from where it was |

With every rule except `jump`, the incoming pattern starts from step 1.

> **Tip:** `jump` is ideal for variations. Go from the main pattern to a fill and back without losing your place in the bar.

## The pattern sheet

Clicking a pattern (or `f`) opens a drawer at the side with everything that belongs to it. Changes apply as you make them; `save` or `Esc` closes it.

![The sheet for pattern A02 open on the right: name, part, length, speed, scale, change, retrig quant, colour and chain.](/img/shots/en/patterns-ficha.png)

- **name**: a text field.
- **part**: which of the four it uses.
- **length**: `auto`, 16, 32, 64 or 128 steps, with `-` `+` to fine-tune one step at a time.
- **speed** and **scale**: how fast it runs, and whether each track keeps its own length or they all follow the pattern.
- **change**: the rule from the table above.
- **retrig quant**: how long `RETRIG` waits before restarting the pattern.
- **colour**: a palette for painting the cell so you can spot it at a glance.

The same sheet opens from the main window, by clicking the `A01` label in the title bar.

## Copy and paste

`⌘C` copies the pattern under the cursor and `⌘V` pastes it wherever you are. It's the fastest way to build variations: copy the main pattern, paste it alongside and change two or three trigs.

The cell lights up green for a moment with the word `pasted`, so you can see where it went.

Because the sound lives in the part, **copying a pattern brings its part along**:

- **Within the same bank**, the copy shares the part with the original. Change a sample and it changes in both.
- **In another bank**, the part is copied into that bank, to a slot no other pattern is using.
- **In another teletrack**, the samples travel too, with their slices, along with the VSTs and the thumbnail knobs: `⌘C` in PATTERNS of one, `⌘V` in PATTERNS of the other.

> **Warning:** if all four parts of the destination bank are already in use, none of them is overwritten: the pattern is pasted without its part, and a message tells you so.

### A whole bank

Click the bank's letter (or press `Shift` + `B`): its row is marked. `⌘C` copies it, and `⌘V` pastes it over another bank, in the same teletrack or in another one. The 16 patterns, the 4 parts, the samples and the VSTs all go.

If the destination bank isn't empty, `⌘V` asks you to press it again before replacing it.

## Selecting several at once

`Shift` + click selects the range from the last pattern you touched, and `⌘` + click adds or removes one. Always within a single bank.

![Four patterns selected with Shift+click: the sheet is titled "patterns a01-a04" and the "chain selection" button appears.](/img/shots/en/patterns-varios.png)

With several selected, whatever you change on the sheet goes to all of them: part, length, change rule, colour. The name is the exception: it belongs only to the pattern under the cursor. A plain click, the arrows or `Esc` go back to a single pattern.

## Chains

A **chain** is a list of patterns that play in order and then start over: the way to leave a song's structure running.

| Key | What it does |
|---|---|
| `Shift` + `Enter` | adds the pattern under the cursor to the chain |
| `⌫` | removes the last one |
| `Shift` + `⌫` | clears the chain |
| `x` | turns the chain on or off |

The handiest shortcut: select several patterns and press `Shift` + `Enter` (or the `CHAIN SELECTION` button). It builds the chain from them, one pass each, turns it on and starts it from the first.

![A chain of four patterns: each cell carries its position (#1 to #4) and the sheet shows the list, with the switch set to ON.](/img/shots/en/patterns-cadena.png)

With the switch `ON`, the list plays in a loop. With it `OFF`, the chain is kept but a single pattern plays. If you pick a pattern by hand that's in the chain, the chain carries on from it.

## Switching banks

To go to another bank, move the cursor to its row and play one of its patterns. There's one thing to keep in mind:

> **Note:** when you move to a pattern in **another bank**, the audio tracks that were playing are cut off, because parts belong to each bank. Within the same bank, whatever was sounding plays out.

That's why it's worth building each section of a song inside one bank, and using banks to separate songs or clearly different moments.

You can switch from the tile on the canvas too: `BANK` turns the sixteen keys into the banks, and `PTN` into the bank's patterns.

## Bank names

Besides its letter, a bank can have a name of up to 8 letters. Double-click the letter at the left of the row (or press `Shift` + `R`), type it and confirm with `Enter`. Left empty, it goes back to just the letter. In the screenshot above, banks A and B are called "demo" and "live".

To **change the order**, drag a bank by its letter up or down: the whole row moves to where you drop it. Letters belong to the position, so they stay in order.

## Adding, deleting, exporting and importing banks

The buttons at the foot of the view act on the bank under the cursor:

| Button | Key | What it does |
|---|---|---|
| add bank | `b` | adds a new row at the end |
| import bank | `Shift` + `I` | brings in a bank from a folder holding its `.telebank` file |
| export bank | `Shift` + `E` | saves the bank into a folder of its own |
| delete bank | `Shift` + `D` | removes its 16 patterns, its 4 parts and its name |

Deleting asks you to press `Shift` + `D` twice in a row, and `⌘Z` brings the bank back. There are never fewer than 16 banks.

![The export-bank screen: you choose the destination folder, and the S key decides whether samples are copied or left where they are.](/img/shots/en/patterns-exportar.png)

When exporting and importing, the `S` key decides what happens to the **samples**: copy them alongside the bank (with their slices) or use them from where they are. An imported bank goes into the bank under the cursor if it's empty and, if not, into the first empty one: **it never replaces anything**.

It's a good way to carry a bank from one project to another, or to keep a finished kit for reuse.

## Where to go next

- The full details are in [Banks](/reference/banks) and in the [keys reference](/reference/keys).
- The two buttons on the right, for Octatrack projects, have [their own page](/docs/octatrack).
- The [Create a pattern](/tutorials/create-a-pattern) tutorial walks through it step by step.

---
title: Create a pattern
summary: Copy a pattern, vary it and chain the two so they play one after the other.
time: 6 min
level: basic
video: 05-crear-un-pattern
cover: /img/shots/en/tut-pattern-cadena.png
---

A pattern is what plays in one pass: the trigs of every track. Each bank has sixteen of them, and a project has sixteen banks (`a` to `p`). So far you have always worked in `a01`. Let's make the second one.

## 1. Open the PATTERNS view

Inside a teletrack, press `Tab` (or click the `patterns` button at the top). Each row is a bank and each cell a pattern. The ones with something in them look lighter; the current one is amber.

![The PATTERNS view: only a01 has content.](/img/shots/en/tut-pattern-vista.png)

## 2. Copy the pattern

The easiest way to make a new pattern is to start from one that already sounds good.

1. With the cursor on `a01`, press `⌘C`.
2. Move with `→` to `a02`.
3. Press `⌘V`.

![a01 copied into a02: the cell lights up green for a moment. The bar at the bottom confirms it.](/img/shots/en/tut-pattern-pegar.png)

> **Note:** if you would rather start from a blank page, skip this step: pick an empty cell and write the trigs from scratch.

## 3. Choose the new pattern

With the cursor on `a02`, press `Enter` (or double-click). If the transport is stopped, it becomes the current pattern; if it is playing, it is queued and comes in when the current one ends.

`Tab` goes back to the machine. The top left now reads `pattern a02`.

## 4. Make the variation

Change something so you can hear the difference. For example, on the snare track add hits on steps 8 and 16.

![Pattern a02: the snare with two more hits than the original.](/img/shots/en/tut-pattern-variar.png)

`a01` stays as it was: each pattern has its own trigs.

> **Tip:** `{` and `}` go to the previous and the next pattern without leaving the machine.

## 5. Chain them

To make them play one after the other, go back to PATTERNS with `Tab`:

1. With the cursor on `a01`, press `Shift` + `Enter`: it joins the chain as number `#1`.
2. Go to `a02` and press `Shift` + `Enter`: `#2`.

![The two patterns in the chain, numbered. The top reads "chain 1/2".](/img/shots/en/tut-pattern-cadena.png)

Hit play with `Space`: `a01` plays, then `a02`, and it starts over.

| Key | What it does |
|---|---|
| `Shift` + `Enter` | adds the pattern to the chain |
| `⌫` | removes the last one from the chain |
| `Shift` + `⌫` | empties the chain |
| `x` | turns the chain on or off |

## What next

- Names, parts, when a pattern changes and how to select several: [patterns and banks](/docs/patterns).
- With this you have the basics. The [guide](/docs) goes through every part in detail and the [reference](/reference) lists every key.

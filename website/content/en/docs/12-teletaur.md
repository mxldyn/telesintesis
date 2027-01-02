---
title: teletaur
summary: A monophonic bass synthesiser, with a big cutoff knob, accent, slide and its own sequencer.
group: teletaur
---

**teletaur** is a bass synthesiser: a single voice, two oscillators, a sub and a filter that can whistle. It has its own sequencer, with accent and slide on every step. It is inspired by the Minitaur.

![teletaur's thumbnail: the screen, the big cutoff knob, the eight knobs and the sixteen steps.](/img/shots/en/teletaur-miniatura.png)

## Getting started

1. With **+ add machine**, choose `teletaur`.
2. Click some of the sixteen steps: each one turns on a note.
3. Press `space` to listen, and turn the **cutoff**.

To see everything at once, open it with a double click on its screen.

![teletaur's detail: the sound at the top, from the oscillators to the output, and the sequence below.](/img/shots/en/teletaur.png)

## The sound

It is all in view, from left to right, in the order the signal goes through it.

| Panel | What it does |
|---|---|
| **oscillators** | Two, going from saw to square. `freq 2` and `beat` move the second away from the first. The **sub** sounds one or two octaves below. |
| **glide** | How it slides from one note to another: always at the same speed (`lcr`), always in the same time (`lct`) or fast and then slow (`exp`). |
| **mix** | How much there is of each one, of noise and of what comes in from outside. |
| **filter** | The cutoff, the resonance, how much the envelope moves it and the saturation before it. 24 or 12 dB. |
| **envelopes** | One for the filter and one for the volume. Their points can be dragged. |
| **lfo** | Moves the pitch or the filter, at the tempo or free. |
| **output** | The volume, the saturation, and which note wins when you press several. |

**save** keeps the sound under the name you give it, and it is there in all your projects. To choose another one, open the **preset** list (or `l`).

![The preset list, with the 28 from the factory.](/img/shots/en/teletaur-presets.png)

## The steps

- A click adds or removes a note.
- `a` gives it an **accent**: louder, and with the filter further open. The `accent` number, above the steps, says how much.
- `s` gives it a **slide**: the note lasts until the next one and slides to it, with the glide.
- Below are the note, velocity, length, microtiming, probability, retrig and condition of the chosen step.
- **length** goes up to 64 steps, and **double** copies what is there after itself.

To make a knob change on a single step, choose it, press `k` and move the knob. The **p-locks** list says what changes, from what to what. `k` again lets go.

![A held step: the cutoff and the filter's decay apply only there.](/img/shots/en/teletaur-plock.png)

> **Idea:** start with a single repeated note. With two or three accents, a slide to the octave and the cutoff moving, you already have a line.

## The roll

`v` switches to the **roll** view, with the notes drawn against time.

![The roll: notes with a slide are joined by a line to the next one.](/img/shots/en/teletaur-roll.png)

- A click draws a note. Drag it to move it, or with `⌥` to copy it.
- Drag its end to stretch it. If it reaches the next one, they are tied with a slide.
- A double click deletes it.
- Below is the velocity of each one; those with an accent are white.

## Playing it

With the keys `1` to `0`, or with more notes if you turn on **keys** (or `⇪`). `,` and `.` change the octave. From outside, on MIDI channel 12: change it at the top right, next to `midi`.

With **record** (`g`) and the transport running, what you play is written down. What you play legato gets a slide.

## Running another machine through the filter

1. In **mix**, open the **input** list and choose another machine or a pair of your interface. You can also run the cable in the [patch bay](/docs/patch-bay).
2. Turn up **ext**.
3. Play a note, or put one in the sequence: what comes in is heard while the note sounds.

The `filter in` preset is ready for this, with the oscillators at zero.

> **Careful:** the other machine also keeps sounding through its mixer channel. To hear it only here, pull that cable.

## The patterns

`Tab` shows the 128 patterns. Each one has its own sound and its own knobs on the thumbnail, so you can change bass with each part of the track. `⌘C` copies the one under the cursor and `⌘V` pastes it, in the same teletaur or in another.

## The thumbnail's knobs

The cutoff always has its own. The other eight move whatever you choose: in the detail, double click the parameter's knob and pick one from `a` to `h`. The knobs of an [APC40 mkII](/docs/apc40) move these same eight.

All the keys are in the [reference](/reference/keys).

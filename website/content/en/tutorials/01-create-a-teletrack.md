---
title: Create a teletrack
summary: From an empty project to a four-on-the-floor kick: add the machine, load a sample and put trigs on it.
time: 5 min
level: basic
video: 01-crear-un-teletrack
cover: /img/shots/en/tut-trigs.png
---

teletrack is the sampler and sequencer of telesintesis: eight audio tracks and eight MIDI tracks. In this tutorial you will add one, load a sample into it and write your first rhythm.

## 1. Start with a new project

A new project comes with an empty teletrack on the canvas, already plugged into channel 01 of the mixer. If one is enough for you, skip to step 3.

> **Note:** if you open the program without any project, it starts with a demo beat. That works just as well for this tutorial: use a track that is empty.

![A new project: an empty teletrack on the canvas and, below, the mixer.](/img/shots/en/tut-nuevo.png)

## 2. Add another machine

At the bottom right of the canvas is the `+ add machine` button. Click it (or reach it with the arrow keys and press `Enter`) and the list of machines opens.

![The list of machines: teletrack is the first one.](/img/shots/en/tut-agregar.png)

Choose **teletrack** with `Enter` or a click. The new machine appears on the canvas with its name (`teletrack-2`) and goes into the first free channel of the mixer by itself.

![Two teletracks: the new one is selected and came in on channel 02.](/img/shots/en/tut-dos.png)

> **Note:** there can be up to six machines at once. To remove one, select it and press `Del`: it asks for confirmation first.

## 3. Open it

Double-click the header of the thumbnail, or select it and press `Enter`. You will see the whole machine: the tracks at the top, the waveform, the knobs and the sequencer. `Esc` goes back to the canvas.

## 4. Load a sample

With track `t1` selected, press `l` to open the sample browser.

- Type to search: the list narrows down to the names that contain what you typed.
- `Space` plays the file without loading it.
- `Enter` loads it into the track.

![The sample browser searching for "kick".](/img/shots/en/tut-navegador.png)

> **Tip:** you can also drag an audio file from the Finder and drop it on the window.

## 5. Put the trigs

The sequencer shows the steps of the track. A click on a step puts a trig on it; another click removes it. For a kick on every beat, click steps **1, 5, 9 and 13**.

![Track t1 with the sample loaded and trigs on steps 1, 5, 9 and 13.](/img/shots/en/tut-trigs.png)

## 6. Listen

Press `Space` to start the transport and again to stop it. You can add and remove trigs while everything is playing.

## 7. Save

`⌘S` saves the project. The first time it asks where; the project is a `.teleproj` text file.

## What next

- Repeat steps 4 and 5 on `t2`, `t3`… to build a full rhythm.
- [Connect the machine to the mixer](/tutorials/connect-to-the-mixer) the way that suits you best.
- Everything the machine does is in [the teletrack guide](/docs/teletrack).

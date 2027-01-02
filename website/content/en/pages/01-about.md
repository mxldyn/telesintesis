---
title: The project
summary: What telesintesis is, where it comes from and the decisions it stands on.
---

## What it is

telesintesis is a suite of music machines. A host program, the **composer**, builds a studio out of them: it puts them on a canvas, mixes their audio in a sixteen-channel mixer and carries MIDI from one to another with cables.

The main machine today is **teletrack**, a sampler and sequencer with eight audio tracks and eight MIDI tracks. Next to it there can be VST instruments, which come in as one more machine, and external gear that sounds through the audio interface.

![The composer: the machines at the top, the mixer below.](/img/shots/en/composer.png)

## Why it exists

Hardware grooveboxes have something software tends to lose: they are an instrument. They have a clear limit, every control is always in the same place and, in time, your hands learn them. The downside is well known: small screens, projects locked inside a card, and nothing of what is on your computer within reach.

telesintesis wants to keep the best of both worlds:

- **The hardware way of working.** Sixteen trig keys, p-locks, scenes and a crossfader, patterns and banks. The inspirations are in plain sight: the Octatrack for teletrack, the Digitone II for telefemme, and machines like the Minitaur for the ones to come.
- **What a computer does well.** A big screen where you can see everything, undo for every single thing, projects that are text files, your plugins and your whole audio interface.
- **A studio, not one program per machine.** All the machines run together, on the same clock, and they connect the way gear connects: with cables, in a patch bay.

## The founding decisions

**One process, one audio callback.** The machines are compiled into the host. There is no latency between them and timing is sample-accurate.

**Serious about real time.** In the audio path no memory is allocated, nobody is waited for and the disk is never touched. The interface and the engine talk through queues that do not block.

**Readable projects.** A project is a `.teleproj` file in TOML: you can open it in an editor, compare versions and keep it in git.

**It looks like what it is.** A graphite panel, big keys, lit displays and cables that hang. What you can do is in plain sight, and nearly everything has its key.

**Written in Rust.** For safety in the real-time code, and because the same code can be taken to macOS, Linux and Windows.

**It gets along with what you already have.** It reads and writes Octatrack projects, loads VST2 and VST3 plugins, speaks MIDI clock and Ableton Link, and uses an APC40 mkII as a control surface.

## The machines

| Machine | What it is | Status |
|---|---|---|
| **composer** | the host: canvas, transport, mixer, patch bay | available |
| **teletrack** | sampler and sequencer with 8 audio and 8 MIDI tracks | available |
| **VST machine** | any VST instrument, as one more machine | available |
| **teledrumz** | drum machine with 16 pads, synthesis and samples | available |
| **telefemme** | four-operator FM synthesiser with 16 tracks | available |
| **teletaur** | monophonic bass synthesiser, with its own sequencer | available |

## Status

telesintesis is under active development and changes often. Today it is published for macOS on Apple Silicon.

<p class="actions"><a class="cta" href="/download">Download for macOS</a> <a class="ghost" href="/docs/getting-started">Getting started</a></p>

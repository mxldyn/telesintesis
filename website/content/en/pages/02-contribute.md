---
title: How to contribute
summary: telesintesis is free software and open to everyone. Where the code is, where help is needed most, and how to send a pull request that can be merged.
---

<p class="actions"><a class="cta" href="https://github.com/mxldyn/telesintesis">The repository on GitHub</a> <a class="ghost" href="https://github.com/mxldyn/telesintesis/issues">Open an issue</a></p>

You don't have to be a Rust or audio expert. Trying it on your system, reporting a bug with the steps to repeat it, or telling us where it got in your way while making music all help. If you write code, this is where to start.

## Where help is needed most

### Linux and Windows

Today telesintesis is developed and published only for macOS on Apple Silicon. What is missing elsewhere:

- **Linux**: it builds and every change runs the tests there, but nobody has properly used it. It needs people to play it, report what fails and fix it.
- **Windows**: untested. The first step is to build it and tell us what happens.
- **VST hosting**: loading plugins and showing their windows only works on macOS. It lives in `crates/tele-vst`.
- **Real-time priority** for the MIDI thread: only done on macOS, in `crates/tele-core/src/thread.rs`.
- **Packages** to download, like the macOS disk image.

### Machines

Three are already in the code but not in the menu yet, because they are not finished: **teledrumz** (drum machine), **telefemme** (four-operator FM synth) and **teletaur** (bass synth). You can help finish one or propose a new one. The README explains [how to write a machine](https://github.com/mxldyn/telesintesis#write-a-machine).

### Effects

The easiest way into the code: an effect is a small file, and the host draws its knobs. You can also publish it as your own plugin, with no pull request. See [how to write an effect](https://github.com/mxldyn/telesintesis#write-an-effect).

### And also

- Support for **other controllers**, besides the APC40 mkII.
- **Documentation, tutorials and translations**.

## Before you write code

| Your change | What to do first |
|---|---|
| a bug fix, a test, a documentation fix | send the pull request |
| a new effect for the ones that come with the program | open an issue saying what it adds |
| a key, a gesture, a screen, or how something sounds | open an issue and wait for an answer |
| a new machine, a dependency, the file format, a large refactor | open an issue and agree on the design |

The issue saves you from writing something that can't be merged.

## Send a pull request

1. **Fork** [the repository](https://github.com/mxldyn/telesintesis) and create a branch from `main`.
2. **Make one change.** A fix and a feature are two pull requests. Don't run `cargo fmt` over the repository: it rewrites thousands of lines.
3. **Add tests**, and update the manual if someone using the program would notice the change.
4. **Run the two checks** that GitHub will run. Both must pass:

```sh
rustup target add wasm32-unknown-unknown   # only once
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

5. **Sign off your commits** with `git commit -s`, which certifies that you have the right to submit the change.
6. **Open the pull request** and fill in the template: what changes, why, and how you tested it. Open it as a draft if you want early comments.

Issues, pull requests and commits are in English.

## What we look at

People play this program live and keep their music in its files. That is why the review looks at, in this order:

1. **Real time comes first.** The audio thread never allocates memory, waits or touches the disk.
2. **Old projects still open** and sound the same.
3. **What your hands know stays put.** Keys, gestures and defaults don't change without agreeing on it first.
4. **The code is simple** and is where it belongs.

> **Note:** this is a summary. Before you send code, read [CONTRIBUTING.md](https://github.com/mxldyn/telesintesis/blob/main/CONTRIBUTING.md), which has all the rules.

## License

telesintesis is licensed under the GPL, version 3 or later. Your contribution is published under the same license and you keep your copyright.

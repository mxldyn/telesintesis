# telesintesis

**A studio of music machines, written in Rust.** A sampler and sequencer you play like hardware, your VST instruments
and your external gear, all on one clock, one mixer and one patch bay.

[**Website**](https://telesintesis.fly.dev) ·
[Download](https://telesintesis.fly.dev/download) ·
[Guide](https://telesintesis.fly.dev/docs) ·
[Tutorials](https://telesintesis.fly.dev/tutorials) ·
[Reference](https://telesintesis.fly.dev/reference) ·
[Contributing](CONTRIBUTING.md)

[![The composer: the machines on the canvas and the sixteen-channel mixer below](website/public/img/shots/en/composer.png)](https://telesintesis.fly.dev)

Hardware grooveboxes are instruments: they have clear limits, every control stays in its place, and your hands learn
them. telesintesis keeps that way of working (trig keys, p-locks, scenes, a crossfader) and adds what a computer does
well: a big screen, undo for nearly everything, your plugins, and projects that are plain text files.

- [What is in it](#what-is-in-it)
- [Install](#install)
- [Your first beat](#your-first-beat)
- [Learn the rest](#learn-the-rest)
- [How the code is organised](#how-the-code-is-organised)
- [Extend it](#extend-it)
- [Contribute](#contribute)
- [License and credits](#license-and-credits)

## What is in it

| Machine | What it is | Status |
|---|---|---|
| **telecomposer** | the host: machine canvas, transport, 16-channel mixer, patch bay | available |
| **teletrack** | sampler and sequencer with 8 audio and 8 MIDI tracks, inspired by the Octatrack | available |
| **televst** | any VST 2 or VST 3 instrument, as one more machine | available on macOS |
| **teledrumz** | drum machine with 16 pads, synthesis and samples, inspired by the Analog Rytm | available |
| **telefemme** | four-operator FM synthesiser with 16 tracks, inspired by the Digitone II | available |
| **teletaur** | monophonic bass synthesiser with its own sequencer, inspired by the Minitaur | available |

Around the machines there are:

- **Fourteen effects**, from filter and delay to plate and spring reverbs, for tracks and mixer channels.
- **[teleplug](docs/TELEPLUG.md)**, a small open plugin format. The plugin declares its parameters and the host draws
  the interface. Community plugins run sandboxed as WebAssembly.
- **Sync** with MIDI clock and Ableton Link, and MIDI over the local network.
- **Octatrack projects**, imported and exported.
- **APC40 mkII** support, with its lights.
- **Nine colour palettes**, dark and light, and an interface in English and Spanish.

telesintesis is under active development. It is developed and published for macOS on Apple Silicon. It also builds
on Linux, where every change runs the tests, but nobody has properly used it there. Windows is untested, and VST hosting is
macOS only. Reports from those systems are one of the [most useful contributions](#contribute) you can make.

## Install

**On a Mac with Apple Silicon**, get the disk image from the
[download page](https://telesintesis.fly.dev/download). The app is not notarised, so macOS asks for confirmation the
first time; that page explains how to open it.

**From source** you need:

- [Rust](https://rustup.rs) 1.97 or newer.
- CMake, a C++ compiler and libclang, which build Ableton Link. On macOS: `xcode-select --install` and
  `brew install cmake`.
- On Linux, also the ALSA development files (`libasound2-dev` on Debian and Ubuntu).

```sh
git clone https://github.com/mxldyn/telesintesis.git
cd telesintesis
cargo run --release -p telecomposer
```

Always use `--release` to make music: a debug build is much slower. Some useful variants:

```sh
cargo run --release -p telecomposer -- song.teleproj samples/   # a project, plus WAVs or folders for its pool
cargo run --release -p telecomposer -- --lang es                # interface in Spanish
cargo run --release -p telecomposer -- --tui                    # in the terminal, without a window
```

## Your first beat

Without a project, telesintesis opens with a demo beat. Press `Space` to hear it. To make your own:

1. **Add a machine.** Click `+ add machine` and choose **teletrack**. It connects itself to the first free mixer channel.
2. **Open it.** Select its thumbnail and press `Enter`. `Esc` comes back.
3. **Load a sample.** With track `t1` selected, press `l`. Type to search, `Space` to listen, `Enter` to load. You can
   also drop an audio file on the window.
4. **Write the rhythm.** Click steps 1, 5, 9 and 13 for a kick on every beat.
5. **Play.** `Space` starts and stops. Keep editing while it runs.
6. **Save** with `⌘S`. The project is a `.teleproj` file: TOML you can read, compare and keep in git.

[![A teletrack: tracks, waveform cut into slices, knobs and sequencer](website/public/img/shots/en/teletrack.png)](https://telesintesis.fly.dev/docs/teletrack)

These keys take you a long way. Outside macOS, `⌘` is `Ctrl`.

| Key | What it does |
|---|---|
| `Space` | play / stop |
| `Enter` / `Esc` | open the selected machine / go back |
| `Shift` + `Tab` | on the composer, turn the rack around: the patch bay |
| `Tab` | in a teletrack, all its patterns and banks |
| `l` | in a teletrack, the sample browser |
| `⌘Z` / `⌘⇧Z` | undo / redo |
| `⌘S` / `⌘O` | save / open |
| `⌘;` | settings: audio interface, buffer, clock, VST folders |

The bottom line of the window always shows the keys that work where you are.

## Learn the rest

| I want to… | Go to |
|---|---|
| follow a short video, step by step | [Tutorials](https://telesintesis.fly.dev/tutorials) |
| find my way around the composer | [The composer](https://telesintesis.fly.dev/docs/composer) |
| mix, and use sends and effects | [The mixer](https://telesintesis.fly.dev/docs/mixer) · [Effects](https://telesintesis.fly.dev/docs/effects) |
| connect things with cables | [The patch bay](https://telesintesis.fly.dev/docs/patch-bay) |
| sample, slice and sequence | [teletrack](https://telesintesis.fly.dev/docs/teletrack) · [Patterns](https://telesintesis.fly.dev/docs/patterns) · [Recording](https://telesintesis.fly.dev/docs/recording) |
| use my plugins or my gear | [VST](https://telesintesis.fly.dev/docs/vst) · [MIDI](https://telesintesis.fly.dev/docs/midi) · [APC40](https://telesintesis.fly.dev/docs/apc40) |
| bring in an Octatrack project | [Octatrack](https://telesintesis.fly.dev/docs/octatrack) |
| look up any key or behaviour | [Full reference](https://telesintesis.fly.dev/reference), or [docs/MANUAL.md](docs/MANUAL.md) (Spanish) |

## How the code is organised

It is one process with one audio callback. Machines are crates compiled into the host, and each one has two halves:

```
 interface thread                               audio thread
┌──────────────────────────┐   commands        ┌──────────────────────────┐
│ MachineUi (tele-ui)      │ ────────────────▶ │ Machine (tele-core)      │
│ owns the editable model, │   lock-free queue │ sequences and makes      │
│ draws, saves and loads   │ ◀──────────────── │ sound, block by block    │
└──────────────────────────┘   state, garbage  └──────────────────────────┘
```

The audio half never allocates, locks or touches the disk. Most of our rules follow from that one.

| Path | What lives there |
|---|---|
| `apps/telecomposer` | the program: canvas, mixer and patch bay screens, projects, settings |
| `machines/*` | one crate per machine |
| `crates/tele-core` | the `Machine` trait, transport and MIDI types |
| `crates/tele-engine` | the audio engine: mixer, MIDI router, clock, audio and MIDI ports |
| `crates/tele-ui` | the `MachineUi` trait and the interface texts (`i18n.rs`) |
| `crates/tele-gfx` | the CPU-drawn canvas, fonts, controls (`skin.rs`), colour palettes (`palettes.rs`) and window |
| `crates/tele-dsp` | samples and voices |
| `crates/tele-link` | Ableton Link |
| `crates/tele-vst` | the VST 2 and VST 3 host |
| `crates/teleplug` | the plugin standard: descriptor, trait and registry |
| `crates/teleplug-wasm` | the WebAssembly runtime and the `teleplug` command |
| `plugins/tele-fx` | the factory effects |
| `plugins/bitcrush` | an example plugin to copy from |
| `tools/ot2tele` | an Octatrack importer in Python |
| `website` | [telesintesis.fly.dev](https://telesintesis.fly.dev), with its [own README](website/README.md) |

[DESIGN.md](DESIGN.md) (Spanish) records the decisions behind all this and what is still pending.

## Extend it

### Write an effect

This is the best place to start: an effect is a small file with no interface code. Implement `Plugin`, and the host turns
your parameters into knobs, p-locks and scene targets.

```rust
use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

pub struct Gain {
    gain: f32,
}

impl Plugin for Gain {
    fn descriptor() -> Descriptor {
        Descriptor {
            id: "yourname.gain".into(), // unique, and it never changes: projects save it
            name: "Gain".into(),
            version: "1.0.0".into(),
            author: "Your name".into(),
            description: "Turns the signal down".into(),
            params: vec![ParamInfo::linear("gain", "GAIN", "Output level", 0.0, 100.0, 100.0).unit(Unit::Percent)],
            graph: None,
            links: vec![],
        }
    }

    fn new(_sample_rate: f32, _max_block: usize) -> Self {
        Self { gain: 1.0 } // allocate everything you need here, and only here
    }

    fn set_param(&mut self, index: usize, value: f32) {
        if index == 0 {
            self.gain = value / 100.0; // values arrive in real units
        }
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32], _t: &Transport) -> Status {
        for x in l.iter_mut().chain(r.iter_mut()) {
            *x *= self.gain;
        }
        Status { silent: false }
    }

    fn reset(&mut self) {}
}

teleplug::export_plugin!(Gain);
```

There are two ways to ship it:

- **As your own plugin.** Copy `plugins/bitcrush`, which has the right `Cargo.toml`. Build it to WebAssembly, check it and
  install it. No pull request needed. With the example itself:

  ```sh
  rustup target add wasm32-unknown-unknown
  cargo build --release -p tele-bitcrush --target wasm32-unknown-unknown
  cargo run --release -p teleplug-wasm --bin teleplug -- check target/wasm32-unknown-unknown/release/tele_bitcrush.wasm
  cargo run --release -p teleplug-wasm --bin teleplug -- install target/wasm32-unknown-unknown/release/tele_bitcrush.wasm
  ```

- **As a factory effect.** Add a file to `plugins/tele-fx/src/`, without `export_plugin!`, and register it in `lib.rs`.
  Its default values must leave the dry signal untouched; a test checks that.

The whole standard, for Rust or any language that compiles to `wasm32`, is in [docs/TELEPLUG.md](docs/TELEPLUG.md) (Spanish).

### Write a machine

Read `machines/teletaur` first: it is a complete machine, and the smallest one. The usual layout is:

| File | What it does |
|---|---|
| `lib.rs` | the messages between the halves, and `new()`, which returns both |
| `model.rs` | the editable data and its limits |
| `rt.rs` | `impl Machine`: the audio half |
| `synth.rs` | the sound |
| `ui.rs` | `impl MachineUi`: screen, keys and mouse |
| `file.rs` | how it is saved, as TOML |
| `tests/sequencer.rs` | tests that run the machine without an audio device |

To plug it into the host:

1. Create the crate in `machines/yourmachine`. The workspace picks it up by itself.
2. Add it to `apps/telecomposer/Cargo.toml`.
3. In `apps/telecomposer/src/fleet.rs`, add its name to `KINDS` and build it in `create_with`. List it in `SOON` while it
   is not ready for everybody.
4. In `apps/telecomposer/src/home.rs`, give it a size, a colour and a description in `kind`.
5. Add that description in English and Spanish to `crates/tele-ui/src/i18n.rs`.

Most of `MachineUi` has default methods, so you can begin with a text screen and add the drawn one, the thumbnail and
undo later. **Open an issue before you start**: a machine is a big commitment, for you and for the project.

### Other ways in

- **A control surface.** `apps/telecomposer/src/apc.rs` drives the APC40 mkII through the `surface_*` methods of
  `MachineUi`, so a new one does not need to know about any machine.
- **A language.** The texts are a table in `crates/tele-ui/src/i18n.rs`. A third language needs a column there; open an
  issue and we will prepare it with you.
- **The website and tutorials.** They are Markdown files in `website/content/`, with screenshots and videos made by the
  program itself.

## Contribute

You are invited, and you don't have to be a Rust or audio expert. Good first contributions:

- **Try it on Linux or Windows** and tell us what happens.
- **Report a bug** with the steps to repeat it.
- **Make music with it** and tell us where it got in your way.
- **Write an effect**, or improve a page of the guide.
- **Pick something** from the pending list in [DESIGN.md](DESIGN.md).

Before you send code, read **[CONTRIBUTING.md](CONTRIBUTING.md)**. It is short, and it says exactly what a pull request
needs. In brief:

1. Agree on it in an issue first if it changes how something works or looks.
2. One pull request, one change.
3. Nothing blocks or allocates in the audio thread.
4. Old projects still open and sound the same.
5. Tests and clippy pass, and the manual says what the program does.

## License and credits

telesintesis is free software under the **GNU General Public License, version 3 or later**. You can use it, study it,
change it and share it; if you distribute a modified version, you must share its source under the same license. It comes
with no warranty. The full text is in [LICENSE](LICENSE). The music you make with it is yours.

The look of the window, its palette and its controls are our own, in `crates/tele-gfx/src/skin.rs`, and share the same
license. Third-party work with its own terms:

- The fonts are [Spleen](https://github.com/fcambus/spleen) (2-clause BSD) and
  [GNU Unifont](https://unifoundry.com/unifont/) (OFL 1.1 or GPLv2+ with the font exception). See their
  [notices](crates/tele-gfx/font/LICENSE.md).
- [ot-tools-io](https://crates.io/crates/ot-tools-io) (GPLv3+) reads and writes Octatrack files, and
  [rusty_link](https://crates.io/crates/rusty_link) (GPLv2+) brings in Ableton Link.
- Reading Digitone files was possible thanks to what [DNX](https://github.com/NoiseAndMatter/DNX),
  [SYXGRID](https://github.com/xrcstrecords/syxgrid-digitone-ii), [libdigitone](https://github.com/d-huck/libdigitone),
  [digitone-syx-toolkit](https://github.com/emnyeca/digitone-syx-toolkit) and
  [ChoralRoot FM-1](https://github.com/Quixotic7/ChoralRootFM1) found out about them. No code of theirs is included.

Octatrack, Digitone, Minitaur, Ableton Link, VST and APC40 are trademarks of their owners. telesintesis is not affiliated
with or endorsed by any of them.

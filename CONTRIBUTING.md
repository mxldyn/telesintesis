# Contributing to telesintesis

Thank you for being here. Bug reports, ideas, documentation, translations, sounds and code are all welcome.

This page is specific on purpose. People play this program live and keep their music in its files, so a small change can
break a set or a project. If you follow these rules, your pull request can be reviewed on its merits and merged without
surprises. If one is unclear or gets in your way, open an issue and ask.

## Before you write code

| Your change | What to do first |
|---|---|
| a bug fix, a typo, a test, a documentation fix | send the pull request |
| a new effect in `plugins/tele-fx` | open an issue saying what it adds to the ones there are |
| a key, a gesture, a screen, a default value, or how something sounds | open an issue and wait for an answer |
| a new machine, a new dependency, the file format, the plugin ABI, a refactor across crates | open an issue and agree on the design |

An issue saves you from writing something that can't be merged. For a bug, include the steps to repeat it, what you
expected, what happened, and your system, audio interface and buffer size.

## Set up

Install what [the README](README.md#install) lists, fork the repository and create a branch from `main`:

```sh
git switch -c teletrack-swing
cargo test --workspace
```

Tests need no audio device. The ones marked `#[ignore]` need plugins or projects that only some computers have; you don't
have to run them.

To look at a screen without opening the window, draw it to a file. Use a separate `HOME` so your settings stay out of it:

```sh
cargo build --release -p telecomposer
mkdir -p /tmp/tele-home
HOME=/tmp/tele-home target/release/telecomposer --snapshot screen.png --machine 1 --keys "tab"
```

> `--snapshot` still starts the real audio engine. Don't put a `sample_rate` in a test configuration: it changes the rate
> of your interface.

## The rules

### 1. Real time comes first

Everything called from `Machine::process`, `Plugin::process`, `set_param` or `reset` runs in the audio callback. There:

- **No allocating or freeing memory.** No `Vec::push` that can grow, `String`, `format!`, `Box::new`, or dropping the
  last reference to a buffer. Reserve in `prepare` or `new`; send what is no longer needed back to the interface thread.
- **No locks, no files, no network, no printing, no waiting.**
- **No panics.** No `unwrap` on something that can fail, and no index that can go out of range.
- Talk to the interface with the queues and atomics the machine already has.

If you touch DSP or the engine, run the benchmark that covers it before and after, and put both numbers in the pull
request:

```sh
cargo run --release -p tele-engine --example bench     # the mixer
cargo run --release -p telecomposer --example bench    # teletrack
cargo run --release -p teletaur --example bench        # also teledrumz and telefemme
```

### 2. Never break somebody's project

- A project saved by an earlier version must open and sound the same. If the format changes, convert on load and add a
  test with the old form.
- New fields have a default and are not written when they hold it.
- The `id` of a plugin or of a parameter never changes. New parameters go at the end.
- A missing sample or plugin is reported. It never stops a project from loading, and what it had is not lost on saving.

### 3. Don't change what people's hands know

- Don't move, reuse or remove an existing key, gesture or default unless the issue agreed on it.
- The same gesture does the same thing on every screen. Before inventing one, look for how the program already does it.
- What edits a project can be undone, in one step per gesture.
- Anything that destroys work asks first.
- Everything visible goes through `crates/tele-ui/src/i18n.rs`, in English and Spanish, with the table sorted by key.
  Machine names and short labels such as `FREQ` are not translated.
- Shortcuts use `tele_ui::COMMAND`, never a fixed `Cmd` or `Ctrl`.

### 4. Put the code where it belongs

- The host knows nothing about what is inside a machine. If it needs something, that is a method of `Machine` or
  `MachineUi` with a default, so the other machines don't change.
- Machines don't depend on one another. What two of them need goes in a crate under `crates/`.
- `teleplug` depends on nothing else in the project.
- Drawing uses the controls and the colours in `crates/tele-gfx/src/skin.rs`, not new colours or a new kind of button.
- Ask for a colour by its meaning (`tok::ink()`) each time you draw, and never keep it: the palette can change. Look at
  your screen in a dark palette and in a light one.
- A new palette goes in `crates/tele-gfx/src/palettes.rs`. Its tests check that it can be read and that colours with
  different meanings do not look alike.
- Don't copy the look, icons or CSS of another project unless its license is compatible with the GPL. "Non-commercial" ones
  are not.
- Before writing a helper, search for it: it probably exists.

### 5. Keep the diff small

- **One pull request, one change.** A fix and a feature are two. A refactor goes alone and changes no behaviour.
- **Don't run `cargo fmt` over the repository.** The code is not formatted with rustfmt's defaults, and running it rewrites
  thousands of lines. Follow the style of the file, and turn off format-on-save.
- Don't rename, reorder or tidy code your change doesn't need.
- A new dependency needs a reason in the pull request and a license compatible with GPLv3.
- Don't commit samples, plugins, projects or images you have no right to share.

### 6. Test what you change

- A bug fix brings a test that fails without it.
- New behaviour brings tests of what it does, not of how it is written. Sequencer and engine tests run blocks and look at
  the output: see `machines/*/tests/sequencer.rs` and `crates/tele-engine/tests/router.rs`.
- Test names are sentences: `depth_sets_how_far_the_volume_drops_at_the_rate`.
- Don't weaken or delete a test to make it pass. If it was wrong, explain why.
- Try interface changes by hand too, and attach a screenshot.

### 7. Document it in the same pull request

If someone using the program would notice the change, update:

- `docs/MANUAL.md`, the full reference in Spanish, which feeds the Spanish website.
- The matching file in `website/content/en/reference/`, its English translation.
- The page of the guide in `website/content/`, if it covers that subject.

If you only write one of the two languages, write that one and say so: we will do the other. If you touched the website or
the manual, check the links:

```sh
cd website && npm install && node tools/check-links.mjs
```

### Languages

Issues, pull requests, commits, identifiers and test names are in **English**. Existing comments are in Spanish; please
don't translate them. New comments can be in either, and they explain why, not what the line already says.

## Send the pull request

GitHub runs these two checks on every pull request, and both must pass before it can be merged. Run them yourself first:

```sh
rustup target add wasm32-unknown-unknown   # once: a test builds a WASM plugin
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

GitHub runs them on Linux, so it does not check the code that is only for macOS (loading VSTs and their windows). If you
change that code, run both on a Mac and say so in the pull request.

**Commits** name the crates they touch and say what changes for whoever uses it:

```
teletrack: JUMP keeps the position when the pattern changes

- Trig conditions count again after the change.
- A shorter pattern starts from step 1.
```

**Sign off** every commit with `git commit -s`. That line certifies the
[Developer Certificate of Origin](https://developercertificate.org): you wrote the change, or you have the right to submit
it. Your contribution is published under the project's license, GPL-3.0-or-later, and you keep your copyright.

**Fill in the template.** Say what changes, why, and how you tested it. Open it as a draft if you want early comments.

You can use AI tools. You are still the author: understand every line, test it yourself, and be ready to explain it.

## The review

A maintainer reads every pull request and has the last word on what goes in. We look, in this order, at whether it is safe
in real time, whether old projects still work, whether it fits the way the program is played, and whether the code is
simple. We may ask you to split it or to make it smaller. Sometimes the answer is no, even to good code, because each
feature has to be maintained; the issue is there so that you hear it early.

Add commits while it is being reviewed instead of rewriting the branch, so we can see what changed.

## How we treat each other

Be kind and assume good faith. Criticise the code, not the person. Beginners' questions are welcome. Harassment and
insults are not, and maintainers will remove them and whoever insists.

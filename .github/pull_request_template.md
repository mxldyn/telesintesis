<!-- The rules are in CONTRIBUTING.md. Small and focused gets merged sooner. -->

## What changes, and why



Closes #

## How I tested it

<!-- System, audio interface if it matters, what you tried by hand. A screenshot if it is visible. -->



## Checklist

<!-- Write "n/a" next to what doesn't apply. -->

- [ ] It is one change, with nothing reformatted or renamed that it didn't need.
- [ ] If it changes keys, screens, defaults, sound, formats or dependencies, it was agreed on in the issue above.
- [ ] Nothing in the audio thread allocates, frees, locks, waits or can panic.
- [ ] Projects from earlier versions open and sound the same.
- [ ] `cargo test --workspace` passes, with tests for this change.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes.
- [ ] New texts are in `i18n.rs`, in English and Spanish.
- [ ] `docs/MANUAL.md` and `website/content/en/reference/` describe the new behaviour.
- [ ] Benchmark before and after, if it touches DSP or the engine:
- [ ] My commits are signed off (`git commit -s`).

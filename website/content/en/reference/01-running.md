---
title: Running
---

```sh
cargo run --release -p telecomposer                          # demo (or telesintesis.teleproj if it exists)
cargo run --release -p telecomposer -- tema.teleproj samples/    # project + WAVs/folders into the pool
cargo run --release -p telecomposer -- --lang es             # interface in Spanish (English by default)
cargo run --release -p telecomposer -- --tui                 # in the terminal, with no window
cargo run --release -p telecomposer -- --snapshot p.png      # draws one frame to a PNG and exits
(with `--snapshot` also: `--keys "tab S-right M-c C-s enter"` (`S-` shift, `C-` control, `M-` the shortcut modifier: ⌘ or Ctrl), `--mouse "down:x,y up:x,y"` (a key can go between the clicks: `key:enter`) and `--drop file.wav` simulate keys, mouse and dropped files)
```

With no project it starts with a demo beat. **⌘S** on macOS / **Ctrl-S** elsewhere (or the SAVE button) saves: the
first time it asks where, and after that it saves straight to the same file. **⌘⇧S** / **Ctrl-Shift-S** (or the
SAVE AS button) always asks, and warns before overwriting a file that already exists. The save dialog is a folder browser for choosing where (`↑` `↓`, `Enter` or a click goes in, `←` goes up), `N` or
the NEW FOLDER button creates a folder right there, and the name goes at the bottom. A name with `.teleproj` is saved as is in the
folder on view; without an extension it creates a folder of its own (`live` → `live/live.teleproj`). Projects are text (TOML inside); the `.toml` files of earlier versions
still open and save. Each teletrack also saves which pattern it was on (the last one that played), and when the
project is opened it picks up from that one; a project saved before this opens on A01. If the option is left ticked, the
samples that are outside the project folder are copied to `samples/` with their slices. `Enter` (outside the
list) or `⌘S` again confirms. In the terminal (`--tui`) Ctrl-S saves directly.

---
title: External machines
---

In the project, one per entry:

```toml
[[composer.external]]
name = "digitone"
midi_in = "Elektron Digitone"    # port we receive from
midi_out = "Elektron Digitone"   # port we send to
audio_in = [3, 4]                # interface inputs through which its audio comes back
```

Each external machine with `audio_in` is a mixer channel. Its audio comes in through the input
interface chosen in the [settings](/reference/settings) (macOS will ask for microphone permission
for the terminal); with none chosen, those channels stay silent.

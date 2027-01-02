---
title: Diagnostics
---

```sh
cargo run -p telecomposer --example probe       # 3 s of kick, reports peak and callbacks
cargo run -p telecomposer --example midi_ports  # visible MIDI ports
cargo run -p telecomposer --example midi_sink   # virtual port that prints what it receives
cargo run -p telecomposer --example midi_send -- 2 1=127   # virtual port that sends CCs
cargo run --release -p telecomposer --example bench        # teletrack CPU at full load
cargo run --release -p telecomposer --example blocks -- project.teleproj 30 128   # slowest blocks of a project
cargo run --release -p telecomposer --example blocks -- project.teleproj 80 128 9 6   # same, changing pattern every 9 s among the first 6
cargo run --release -p teledrumz --example bench           # teledrumz CPU, a factory kit (1.0%; with everything on, 5.2%)
cargo run --release -p tele-engine --example bench          # mixer CPU, 16 channels with effects (0.8%)
cargo run --release -p telefemme --example bench           # telefemme CPU, 16 voices (1.6%; with everything on, 4.1%)
cargo run --release -p teletaur --example bench            # teletaur CPU (0.15%)
```

If the meter in the top bar moves but nothing is heard, check the audio interface:
teletrack comes out of outputs 1-2 of the default macOS output device.

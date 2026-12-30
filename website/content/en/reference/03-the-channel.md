---
title: The channel
---

`Enter` on a mixer channel (or a click on the three dots in its header) opens its detail. At the top is the **signal
path** as a chain of nodes: INPUT → up to four effects → OUTPUT, and on a line further
down the two sends, each one hanging from the node it is taken from. A click on a node shows
its controls below:

- **INPUT**: where the channel comes from (a machine, an external machine with audio, or a pair of
  inputs of the audio interface: `IN 1/2`, `IN 3/4`…, as many as the input interface chosen in the
  [settings](/reference/settings) has), the input **gain** (from −24 to +23.6 dB; at 0 dB it does
  nothing) and the meter of what goes into the chain, with that gain already applied.
- **OUTPUT**: where it goes (the master, another channel or a pair of physical outputs), the **volume**,
  the meter of what comes out, the pan, mute and solo.
- **SEND A / B**: which channel or pair of outputs it sends to, how much, and whether it is taken **PRE** or **POST**
  fader. PRE leaves before the volume and the pan (they do not change it; mute does silence it) and is drawn
  hanging from the node before the output; POST follows them and hangs from the output.
- **Effects**: `+` opens the menu to add one, another click on the chosen effect changes it and
  `×` removes it. Its knobs, switches and options are those of teletrack's FX page (the filter
  curve included), with a table that says what each parameter is.

The knobs are dragged or moved with the wheel; a double click returns them to 0 dB (the pan, to the
centre; those of an effect, to their initial value). The meters hold the peak for a moment. The two bars of each meter are left and right: the output meter (also the one on the mixer strip and the master's) is measured after the fader and the pan, so the pan shows there.

The **master** opens the same way (`Enter` on its strip, or a click on its header) and is one more
channel, with no sends: its INPUT is what the channels send to it (the list shows them, and choosing one
opens that channel), with its gain and its meter; then come up to four effects; and its OUTPUT
has the volume, the meter and the pair of interface outputs it leaves through (`OUT 1/2`,
`OUT 3/4`…). Channels are not offered the pair the master uses as a direct output.

| Key | Action |
|---|---|
| `Tab` / `Shift-Tab` | next / previous node |
| `↑` `↓` · `Enter` | choose in the node's list · confirm |
| `←` `→` (with `Shift`, in steps of 8) | the node's knob: gain, pan or send level |
| `f` (on a send) | PRE / POST |
| `⌫` | the knob returns to its starting point |
| `PgUp` `PgDn` · `m` · `s` | volume · mute · solo |
| `e` | add an effect |
| on an effect: `←` `→` · `↑` `↓` · `Enter` · `x` | choose a parameter · move it · change plugin · remove it |
| `Esc` | back to the mixer |

In the project, each channel saves only what departs from the default:

```toml
[[composer.channels]]
ch = 3
input = "in 2"          # inputs 3/4 of the interface (or the name of a machine or an external one)
gain = 80               # 0..127; 64 = 0 dB, each step 3/8 of a dB
eq_low = 0              # equalizer (eq_low, eq_mid, eq_high): 0..127; 64 = does nothing, 0 = without that band
eq_xlo = 64             # equalizer crossovers (eq_xlo, eq_xhi): 0..127; 64 = 250 Hz and 2.5 kHz
send_a = 100            # level of send A (100 = 0 dB)
send_a_to = "ch 15"     # "ch N", "out K" (output pair K) or "none"
send_a_pre = true       # PRE fader; without this, POST
output = "master"       # "master", "ch N", "out K" or "none"

[composer.main]         # the master: like a channel, with no input or sends
volume = 80
gain = 64
output = "out 2"        # leaves through outputs 3/4 (without this, through 1/2)

[[composer.main.fx]]
plugin = "tele.filter"
```

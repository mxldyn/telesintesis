---
title: MIDI
---

- **Controller**: CC 1 = crossfader; CC 70–77 = the first eight parameters of the current page (on a telefemme, a teledrumz or a teletaur, the eight knobs of its thumbnail).
- **teletrack receives** notes on channels 1–8: they trigger audio tracks 1–8
  (note relative to C4 as transposition, velocity as volume), except those forwarded by a MIDI track.
- **THRU**: a MIDI track with an input channel chosen (`I INPUT`, in the keyboard bar) forwards live, on its
  `CHAN`, the notes, controllers and pitch bend that reach it, without recording and also with the transport stopped. The
  `THRU` switch in that menu (or `t`) turns it off; it comes switched on and is saved with the part.
- **teledrumz receives** notes on channel 10 with the General MIDI drum map
  (36 bd, 38 sd, 37 rs, 39 cp, 41 bt, 45 lt, 47 mt, 50 ht, 42 ch, 46 oh, 49 cy, 56 cb, 70 sh, 75 cl, 80 sy, 58 sm), with their velocity. A program change on channel 11 chooses the pattern.
- **telefemme receives** each track on its own channel: out of the box track 1 on 1, track 2 on 2, and so on up to 16. Change it with `midi`, at the top right of the keyboard in its detail view (click for the list, or use the wheel): 1 to 16, or `off` so the track receives nothing. It holds for every pattern and is saved with the project. Two tracks on the same channel sound together. A program change on channel 11 chooses the pattern.
- **teletaur receives** notes and pitch bend on channel 12, or the one you choose at the top right of its detail (next to `midi`; `off` for none). Playing legato gives glide, and a very
  loud note (velocity above 110) is accented. A program change on channel 11 chooses the pattern.
- **MIDI tracks** M1–M8: chords of up to 4 notes, velocity, length, arpeggiator, two CCs and bank/program, on their
  channel (`CHAN`, OFF = silent).
- **MIDI over the network** (`telesintesis net`): one more port in every list of MIDI inputs and
  outputs, which joins the computers running telesintesis that use it. What one sends
  through it reaches the others through theirs: notes, CCs, program changes and clock, in both
  directions. They find each other on their own (Bonjour), with no addresses and no Audio MIDI Setup,
  over whatever network joins them: wifi, a network cable or a direct Thunderbolt/USB4 cable between
  the two (the macOS Thunderbolt Bridge). Next to the name it says how many are connected.
  Nothing goes out to the network until something uses it (a route, the clock), and a new project does not
  add it on its own. If the connection drops, it reconnects. For tempo, `LINK` is the better choice.
- **Clock**: the `clock` source in the routing sends 24 ppq + start/stop; the MIDI CLOCK OUT ports
  (in CONFIG) receive it in every project. With `EXT`, the transport follows the clock from
  MIDI CLOCK IN; and each machine can have its own clock (see teletrack's MIDI button).
- With no project, each MIDI port in the system appears as an external machine; the machines
  send to them and listen to them. External MIDI goes out with a delay buffer and jitter < 1 ms.

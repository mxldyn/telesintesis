---
title: APC40 mkII
---

With an Akai APC40 mkII plugged in, the composer takes it over on its own (there is no need to choose it anywhere, and it does not take up one of the project's MIDI ports) and drives its lights. On exit it leaves it as it was.

For the composer, always:

- **Faders 1-8 and MASTER**: the volume of mixer channels 1-8 and of the master.
- **Buttons 1-8 (ACTIVATOR) and SOLO**: mute and solo for those channels. The number lit = the channel sounds.
- **DEVICE ← →** (1 and 2): the previous and the next machine on the main screen, in the order you see them (row by row, left to right). Inside the detail of a teletrack they step through its tracks: the eight audio ones and then the eight MIDI ones, wrapping around; in that of a telefemme, its sixteen (in the other machines, they move to the neighbouring machine). With the PATTERNS view open, they move to the PATTERNS view of the neighbouring teletrack (machines that do not have that view are skipped).
- **DETAIL VIEW** (8): the next view of the mixer, like `Tab`.
- **SESSION**: goes to the PATTERNS view of the chosen teletrack, telefemme, teledrumz or teletaur (it enters the machine if needed), with the pads starting at the row of the pattern that is playing: the white `pads` frame marks them on screen. Pressed again, it returns to its main view. Lit = PATTERNS is showing.
- **PLAY**: play / stop.
- **The TEMPO knob**: the global tempo, in steps of 1 bpm; with **SHIFT** held, in steps of 0.1.
- **NUDGE −** and **NUDGE +**: like the `nudge −` `nudge +` keys of the small tempo window: while they are
  held, the transport runs 3% slower or faster (with **SHIFT**, 1%).
- **TRACK SELECTION 1-8**: chooses that mixer channel and the machine that comes in through it (with a detail open, it moves to that machine's). Lit = the chosen channel: pressing it again enters its machine's detail, and once more goes back to the composer. On a channel with no machine it chooses only the channel. If the machine is chosen some other way, the channel becomes that machine's.
- **The eight knobs at the top** (one above each channel): the chosen channel. 1, 2 and 3 are the low, mid and high of its equalizer, 4 is the pan, and 5 and 6 are sends A and B (the equalizer and the pan snap to the centre). 7 and 8 do nothing.
  **With the detail of a teletrack or a telefemme open** they are the level of its tracks, without changing the chosen one: the ← → arrows of BANK SELECT go from 1-8 to 9-16. On teletrack, 9-16 are the MIDI tracks M1-M8 and their level is the velocity.

For the chosen machine (the one on view or, on the main screen, the one with the focus; with the focus on the mixer, the last one that had it). With a teletrack:

- **The pads**: the patterns, one row per bank (the first at the top) and eight per row. Pressing one switches to that pattern, like `Enter` in the grid (if it is playing, according to its change rule). Each pad carries the colour of its pattern: dimmed for those that have something, lit for the chosen one, pulsing for the one that is playing and blinking for the one that is queued. The **BANK SELECT** arrows scroll the grid: ← → between patterns 1-8 and 9-16, ↑ ↓ one bank at a time.
- **The pads, with the detail open** (teletrack or telefemme): the sequence of the chosen track, audio or MIDI. The four rows at the top are 32 steps: lit for those with a trig (blue on audio tracks, purple on MIDI ones, pink on telefemme), yellow for those that only have p-locks, dark for the empty ones, and green for the one playing. Pressing one turns it on or off. The bottom row is the blocks of 32 steps: bright white for the one on view, pulsing for the one playing; pressing one (or the ↑ ↓ arrows of **BANK SELECT**) goes to it and stops following what is playing (`f` follows it again). **DEVICE ← →** change track. In the PATTERNS view (**SESSION**), and from the main screen, the pads are the patterns.
- **DEV. ON/OFF** (5), with the detail of a teletrack or a telefemme open: the pads are the **mutes** of its sixteen tracks, and pressing it again returns them to what they were. Lit = mutes. The top row is tracks 1-8 and the second one 9-16 (on teletrack, the MIDI ones M1-M8): lit for those that sound, dimmed red for the muted ones. On teletrack, with any track in solo, pressing a pad clears the solos and the mutes.
- **CLIP/DEV. VIEW** (7): in the composer, enters the detail of the chosen machine (to go back, TRACK SELECTION). With the detail of a teletrack open, the pads go from the sequence to the **slices** of the chosen track, and back. Lit = slices. The four rows at the top are 32 slices, in order from the top left: blue for those there are, green for the one playing (with no slices, the first plays the whole sample); the ↑ ↓ arrows of BANK SELECT go to 33-64. The bottom row is the eight audio tracks: pressing one chooses it; bright white for the chosen one, pulsing for those playing, dimmed for those with a sample. Triggered slices are not recorded in the sequence.
- **CLIP STOP 1-8**: trigger slices 1-8 of the chosen track's sample (with no slices, 1 plays the whole sample). Lit where there is a slice; the one that is sounding blinks. The ← → arrows of BANK SELECT move on to slices 9-16 and to those that follow (the same arrows scroll the patterns of the grid); with the detail open, hold **SHIFT**. **STOP ALL CLIPS** stops whatever is sounding on that track.
- **A|B** (one per channel, next to ACTIVATOR): presses the crossfader's `A` on the teletrack connected to that channel (yellow), once more its `B` (orange) and once more, neither. It is the same `A` or `B` of the thumbnail. With one pressed, **CLIP STOP 1-8** choose the scene of that side: the one it has blinks, and those that have something are lit; the ← → arrows of BANK SELECT go from scenes 1-8 to 9-16 (in the PATTERNS view they still scroll the patterns). If the teletrack was not the chosen machine, it chooses it too.
- **The eight DEVICE CONTROL knobs** (on the right): the eight of the thumbnail; the ring shows the value, and stays unlit on those that have nothing assigned.
- **The A-B slider**: the crossfader.
- **DEV. LOCK** (6): ties the A-B slider to the crossfader of the chosen machine. While lit it keeps moving that one, even if you go to another; everything else (pads, knobs, A|B) goes to the one you choose. Once more releases it. On a machine with no crossfader it does nothing. It is not saved with the project.

With a telefemme, the pads and the knobs do the same with its patterns and the eight assigned knobs of its thumbnail; **CLIP STOP 1-8** play the notes of the scale from the chosen octave, and in its detail **SHIFT** + the BANK SELECT ← → arrows change it. **STOP ALL CLIPS** silences everything.

With a teletaur it is the same as with a telefemme: with its detail open, the pads are its sequence, with the steps in red.

With a teledrumz, the pads are the patterns on the main screen and in PATTERNS. With its detail open:

- **The 4×4 at the bottom left**: the 16 pads, in the colour of their sound. In scene mode, the 16 scenes.
- **The 4×4 at the bottom right**: how hard they sound (the unit's pads don't measure it), from the softest at the bottom left to the hardest at the top right. **CLIP/DEV. VIEW** switches them for the 16 steps of the chosen pad.
- **The top row**: repeat the pad you press at 1/8, 1/16 or 1/32; triplets; accent; FILL; choose the pad without playing it; fixed level.
- **DEV. ON/OFF**: the 16 pads are the mutes. **A|B** presses the crossfader's `A` or `B`: the pads, or CLIP STOP 1-8, choose the scene of that side.
- **CLIP STOP 1-8** play pads 1-8. The BANK SELECT ← → arrows change pad (octave, in chromatic) and ↑ ↓ change page. The knobs at the top are the volume of the 16 pads, as on the others.

The colour of a pattern is chosen on its card (PATTERNS view, COLOR row; with several chosen it goes to all of them). It is saved with the project.

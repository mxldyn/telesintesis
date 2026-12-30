---
title: Recording (the red button on the teletrack thumbnail)
---

It records onto the **selected track**, and never over anything: the button is only enabled if the audio track **has no
sample** or if the MIDI track **has no trigs** in the pattern. While the take lasts, the thumbnail's screen is a
cassette deck (its reels turn while it records) with the time or the notes recorded so far.
The exception is a **take just recorded and not yet saved**: it can be recorded over again, and the new one takes its
place (the previous one's file is deleted). While it is unsaved, the waveform bar says `TAKE` and shows
`SAVE TAKE`: it opens a field with a suggested name (`t1-take-01`; the first thing typed replaces it), `Enter` gives
the file that name (it does not overwrite an existing one) and `Esc` cancels. Saving the project also counts it as saved,
under its provisional name.

- **Audio track**: records the audio interface input chosen in its `INPUT` (one = mono, two = stereo). When it ends,
  the take is left as a sample in the track's free slot: a WAV in the project's `samples/` (with no saved project,
  in `~/.telesintesis/recordings/`).
- **MIDI track**: records the notes arriving on the channel chosen in its `INPUT` (in the keyboard bar: `—`,
  `1` … `16` or `ALL`; the port is routed to the machine from the composer's MIDI menu). Each note turns on the trig of the
  nearest step with its note, velocity and length; several on the same step form the chord (up to four). What is
  played goes out on the track's channel, so it can be heard, if its `THRU` is on.
- **When it starts and ends** is set by `U QUANT` (the same menu as always; on a track with no sample and on MIDI tracks it is
  the recording wait, and it is saved with the project). In `FREE` it records **while the button is held down**. With a
  value (`16` = one bar, `PLEN` = the pattern) one click arms the take, which starts on the next mark, and another click
  ends it when the following one arrives: the button blinks while it waits. With the transport stopped there are no marks: it records
  as in `FREE`. The recorded sample inherits that wait.
- **CLEAR**: the one in the waveform bar frees the track's sample slot and the one in the sequencer bar erases
  all of the track's trigs in the pattern; both ask first (`Enter` confirms) and are undone with `⌘Z`.
  Erasing a sample's slices has moved to the `G GRID` menu (`CLEAR SLICES`, or `⌫` with the menu open).

---
title: Timecode vinyl (DVS)
---

Play tracks with turntables or CDJs: a timecode record or CD carries a
signal that openDJ reads to know how fast the record spins, in which
direction, and where the needle is. The deck follows it, so scratching,
backspins and needle drops work as on a real record.

Timecode vinyl is in **Beta**. It decodes the same records as xwax and Mixxx
(it is a port of the xwax decoder), but it has only been checked against
recorded timecode so far. Tell us how it works with your setup in
[Feedback](feedback.md). It isn't part of openDJ Lite.

## What you need

- A control record or CD for each deck. Serato (records and CD), Traktor
  Scratch (MK1, MK2 and CD), MixVibes, Pioneer rekordbox DVS and Algoriddim
  djay control records are supported, both sides.
- An audio interface with a stereo input per deck, either a DVS mixer with
  USB audio built in (Rane, Pioneer DJ DJM-S series, Allen & Heath Xone:24C)
  or a separate interface such as Traktor Audio 6 or 10.
- Outputs for each deck back into the mixer: see
  [External mixer](external-mixer.md).

## Set it up

1. Wire the decks out to the mixer as in [External mixer](external-mixer.md).
2. Open **Settings › Audio › Vinyl**.
3. With a mixer or interface from the list, pick it under **Set up for**.
   This sets each deck's input and level, turns vinyl control on, and shows
   what to set on the hardware itself (a rear switch or the maker's setting
   utility).
4. Otherwise, for each deck pick the **Deck**, then its **Input**: the pair
   of input channels its turntable or CDJ is on. Turn **Vinyl control** on.
5. Set **Timecode** to your record, **Record speed** to 33 or 45, and
   **Input level**: **Phono** when the turntable goes straight into the
   interface, **Line** for a CDJ or when a phono preamp is in between.
6. Play the record. The scope under the switch should show a round ring and
   the status line should say **Reading timecode**.

## Modes

**Mode** sets how the record drives the deck. The deck header shows it as
**ABS**, **REL** or **CONST**, lit while the timecode is read.

- **Absolute**: the deck plays where the needle is. Lift the needle and drop
  it further in, and the track jumps there. Starting a loop or jumping with a
  hot cue switches the deck to relative, since the record no longer matches
  the track.
- **Relative**: the deck follows the record's speed and direction only, so
  loops, hot cues and beat jumps work. With **Needle drop** on, dropping the
  needle jumps to the cue point or to the nearest hot cue.
- **Constant**: the deck keeps playing at the record's last speed, so the
  needle can be lifted. openDJ switches to it on its own near the end of
  the record, and back to relative when the needle is dropped again.

**Lead-in** leaves that many seconds of record before the track starts: the
needle there holds the deck at the start of the track.

## When it doesn't read

Use the scope: it draws the last moments of signal from the deck's input.

- **Flat or empty**: no signal. Check the cable, the input pair, and the
  mixer's switch or utility setting (it must send the turntable to USB).
- **Small ring**: too quiet. Set **Input level** to Phono, or raise
  **Input boost**.
- **Squashed or clipped ring**: too loud. Set Input level to Line, or lower
  the boost.
- **Ring that wobbles or turns into a line**: the two channels are swapped or
  one is missing. Check the left and right cables, and the cartridge.
- **Speed only** in the status line: openDJ reads the speed but not yet the
  position. This is normal for a moment after a needle drop and near the end
  of the record; if it stays, the record may be worn or the wrong
  **Timecode** is picked.

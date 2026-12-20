---
title: Recorded sets
---

openDJ records your sets into **Mixed Sets**. Each recording from openDJ
0.8 on comes with a control log: which track played on which deck, and
every fader, EQ and filter move you made. openDJ Studio, which comes with
openDJ, opens a recording from that log so you can rework the set.

Right-click a recording in **Mixed Sets** for:

- **Open in Studio**: opens the set in openDJ Studio's Arrangement.
- **Save Pair Mixes**: keeps how you mixed each pair of tracks, for
  Automix (below).
- **Export for Mixcloud…** and **Upload to Mixcloud**, as before.

With a recording picked, **File › Export › YouTube Chapters…** writes its
tracklist beside it as chapters for a video's description. A History
session can be exported the same way, timed from when each track was
played, for a set you streamed or filmed without recording it.

A History session's menu also has **Open in Studio**, for the recording
made during that session.

## The set in Studio

Studio lays the set out as you played it:

- **A track per deck**, each with a **DJ Mixer** device: openDJ's own
  trim, three-band EQ (a band turned fully down is killed), filter and
  channel fader, so the set sounds as it did.
- **The tracks you played**, from their original files, as clips on the
  deck they played on. Each clip is warped through every pitch fader move,
  so it plays where and how it played. A loop is one looped clip; a
  scratch or backspin is a clip of the recording itself.
- **Your moves as automation**: the trim, EQ, filter and channel fader
  on the DJ Mixer's lanes, and the crossfader, through its curve, on each
  track's volume.
- **Your effects**: each FX unit you used on a deck becomes a **DJ FX**
  device on its track, with openDJ's own effects. Switching an effect on
  and off, and turning its knobs, are on its lanes.
- **The recording**, muted, on the **Reference** track, to compare with.
- **A locator** where each track first plays.

The set runs at the tempo it started at. Tracks you played faster or
slower still land where they played; only the bar lines follow the first
track.

From there it's an arrangement like any other: move clips and their
fades, change a transition's lanes, drag another track over a clip in the
**Tracklist** to swap it, and undo any of it. Save it with **File › Save**
as a Studio set (`.odset`).

**File › Export Audio…** writes the Arrangement as a WAV file (24-bit,
48 kHz), from the start to the end of the last clip, with a few seconds
for echoes and reverbs to ring out. Muted tracks, such as the
Reference, are left out. Plug-ins play in the export as they do in the
window (they start first, so an export with many takes a moment to
begin).

**Freeze a track** with the ❄ button in its header on the Arrangement:
the track is rendered on its own (its clips, devices and plug-ins, with
its knob moves) to a file in a "Frozen" folder beside the set, then plays
that file and its plug-ins stop, which frees the processor for the rest
of the set. Its fader, pan, sends and mute still work while it is frozen,
but its clips and devices can't be changed. Press ❄ again to unfreeze it:
the track comes back as it was, plug-in sounds included.

**Take lanes** sit under a track and hold other versions of it to comp
from. A rebuilt set gets an "As played" take on each deck, so you can
always bring back what really happened after editing. Press **+ Take** in
a track's header to keep its Arrangement as it is now, then edit freely.
On a take lane, drag across a stretch to play that part of the take, or
click one of its clips to play all of it; the parts meet with short
fades so nothing clicks. Every pick undoes, takes save with the set, and
**×** lets a take go (the track keeps what it plays).

**File › Export DAWproject…** writes the Arrangement as a `.dawproject`
file, which Bitwig Studio, Studio One and Cubase open. The tracks, clips
(warped, looped and faded), volume and pan moves, tempo changes and
locators go in, with the audio files packed inside so the one file is all
you need to send. Plug-ins go in by name and load with their default
sound if the other program has them. Built-in sounds and devices, such as
the DJ Mixer's EQ and filter, can't go in; the status line lists what was
left out.

A recording without a control log (made before openDJ 0.8, or with its
log deleted) opens as the mix on one track, with a locator for each
track on its cue sheet.


## Pair mixes

**Save Pair Mixes** keeps each transition of the recording that you
mixed over 4 bars or more (not cuts), between two tracks in your
library. The next time Automix plays those two tracks in a row, it
mixes them the way you did, from the same points and over the same
length. Saving again replaces a pair's mix.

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

## A list as a mix

Right-click a playlist or crate and pick **Open in Studio** to start a mix
from it. A History session without a recording opens the same way. Studio
lays the tracks out in order on two decks, each warped to its beat grid so
they all play at the first track's tempo, each fading in over the end of
the one before, with a locator at each. How long they overlap is the
**Mix** choice at the top of the **Tracklist** (4, 8, 16 or 32 bars), which
also counts for songs you drag in later. You can also open an `.m3u` or
`.m3u8` playlist with **File › Open…**.

## The set in Studio

Studio lays the set out as you played it:

- **A track per deck**, each with a **DJ Mixer** device: openDJ's own
  trim, three-band EQ (a band turned fully down is killed), filter and
  channel fader, so the set sounds as it did.
- **The tracks you played**, from their original files, as clips on the
  deck they played on. Each clip is warped through every pitch fader move,
  so it plays where and how it played. A loop is one looped clip. A
  scratch or backspin plays from the track too, following your hand on
  the platter, in recordings from openDJ 0.9.8 on (in older ones it's a
  clip of the recording itself).
- **Your moves as automation**: the trim, EQ, filter and channel fader
  on the DJ Mixer's lanes, and the crossfader, through its curve, on each
  track's volume.
- **Your effects**: each FX unit you used on a deck becomes a **DJ FX**
  device on its track, with openDJ's own effects. Switching an effect on
  and off, and turning its knobs, are on its lanes.
- **Your mic and Aux inputs**, each on a track of its own (**Mic**,
  **Aux 1** and so on), in recordings from openDJ 0.9.8 on: openDJ keeps
  each input that made a sound in its own file beside the recording.
- **The recording**, muted, on the **Reference** track, to compare with.
- **A locator** where each track first plays.

The set runs at the tempo it started at. Tracks you played faster or
slower still land where they played; only the bar lines follow the first
track.

From there it's an arrangement like any other: move clips and their
fades, change a transition's lanes, drag another track over a clip in the
**Tracklist** to swap it, and undo any of it. Save it with **File › Save**
as a Studio set (`.odset`).

## Moving a set to another computer

A Studio set names its recordings and samples by where they are on your
disk, so the set file alone opens with files missing anywhere else.
**File › Collect All and Save…** copies every file the set plays into a
**Media** folder beside the set: clips, frozen tracks, Simpler and Drum
Rack samples, reverb rooms and guitar amp files. Studio first says how
many files that is and how much space they take.

- The same audio is copied once, even when several clips use it.
- Your original files stay where they are, untouched.
- A file that can't be found is named in the status line and left as it
  was; the rest are collected.
- The set is saved and opens again on the copies, so undo history is
  cleared and plug-ins reload.

Then copy the set file **and** its Media folder together, to a stick or
another computer, on macOS, Windows or Linux. A collected set needs this
version of Studio or newer. Plug-ins aren't collected: install them on
the other computer too.

**File › Export Audio…** writes the Arrangement as an audio file (a
24-bit WAV at 48 kHz unless you pick another format), from the start to
the end of the last clip, with a few seconds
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

Before it asks where to save, Export Audio asks for the loudness: **As
mixed**, or a target for where the mix is going (**Streaming −14**,
**Podcasts −16** or **Club −9** LUFS). With a target, Studio measures the
mix, brings it to that loudness and keeps its peaks under −1 dBTP; the
status line says if that took heavy limiting. The set's locators become
chapters beside the file: a `.cue` sheet, a tracklist to paste into
Mixcloud, and YouTube chapters for a video's description.

The same question asks what to write and in which format:

- **Mix**, **Stems** or **Mix and stems**. Stems are one file per track
  that plays, named after the file you pick and the track
  (`My Set - 01 Drums.wav`). Every stem starts where the mix starts and
  is as long as the mix, so they line up when you drop them into another
  app. A stem holds what its track adds to the mix, with its devices,
  fader and the Main fader; it is written as mixed, so a loudness
  target changes the mix file only. Muted tracks get no stem.
- **WAV 16**, **WAV 24**, **WAV 32 float** or **FLAC 16**, **FLAC 24**.
  FLAC is smaller and loses nothing. 32-bit float keeps peaks over full
  scale, for more work in another app.
- **Dither** adds a very quiet noise that hides the rounding to 16 or 24
  bits. It is on for 16-bit files; leave it off for a file that will be
  processed again.

Studio remembers these choices for the next export.

**File › Export Ableton Live Set…** writes the Arrangement as an `.als`
set that Ableton Live 11 and 12 open, so you can finish a mix there. Each
deck's track comes across with its clips (warped and looped as in
Studio), volume and pan automation, and its DJ Mixer as Utility, EQ Three
and two Auto Filters with their moves. The tempo, its changes and the
locators come along too, and note tracks arrive as MIDI tracks with their
clips. Things Live has no match for, such as DJ FX, plug-ins, scratches
and Studio's built-in sounds, are left out, and the status line names
them. Keep the set's
audio files where they are: the Live set points at them.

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


## Transitions

In the **Tracklist**, every song after the first shows how long it mixes in
from the one before, such as **⤳ 8 bars**. Click it to change the length
(4 to 32 bars; the songs after it move along) or to redraw the transition
in one of Automix's styles: **Smooth** fades the two songs across each
other, **Bass swap** brings the new song in without its bass and swaps
the basses halfway, **Filter** sweeps the old song out with the filter,
and **Cut** switches over in a beat halfway through. A style replaces your
own moves in that stretch, but Studio keeps how you played it: **↺ As
played** in the same menu brings your moves back, even after you've
saved and reopened the set.

## Check my mix

The **Check** tab beside the Tracklist listens through the Arrangement for
you. Press **Check my mix** and Studio plays the set through silently,
then lists anything worth a second listen: clipping, silences, a song much
louder or quieter than the one before it, and clips whose file is missing.
Click a finding to jump there.

## Recording the Session into the Arrangement

Turn on **● Arr** in Studio's transport and play: every clip you launch
in the Session is written into the Arrangement where it played, on its
track, looped for as long as it ran. When you turn **● Arr** off or stop
the song, the takes land together, and one undo takes them all back out.
Press **Back to Arrangement** to hear what you recorded.

## If Studio closes unexpectedly

While a set has changes you haven't saved, Studio keeps a recovery copy up to date in the background, a few seconds behind your edits. After a crash or a power cut, the next start asks **Recover** or **Discard** for each set left that way.

- **Recover** opens the copy with everything marked as unsaved. Save it to keep it; nothing is written over your saved set until you do.
- **Discard** opens Studio as usual. The copy is kept for 7 more days in `Recovery/Discarded` in openDJ's settings folder, then deleted.

Saving, or closing with **Don't Save**, removes the copy. A plug-in's sound is recovered as it was when the set was last saved or opened, not with tweaks made since.

## Pair mixes

**Save Pair Mixes** keeps each transition of the recording that you
mixed over 4 bars or more (not cuts), between two tracks in your
library. The next time Automix plays those two tracks in a row, it
mixes them the way you did, from the same points and over the same
length. Saving again replaces a pair's mix.

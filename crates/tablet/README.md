# openDJ Mobile

openDJ Mobile is one touch app for tablets and phones, with a Tablet and
a Phone layout, on iOS/iPadOS and Android. They are versions of the same
app: shared code is in `src` and `ui`, platform code in `ios` (and
`android`, coming from an Android port). The plan is the OpenSpec change
`add-tablet-app`; the umbrella issue is #867. The crate keeps the name
`crates/tablet` for now.

## What's in it

A small openDJ on the same engine as the desktop app, in its look
(the same theme, fonts, logo and waveform colours): two decks, the tracks
in one folder, a crossfader and waveforms. The decks are laid out as the
desktop 2-Deck's, for the 11" iPad, and reuse its control-bound parts
(`crates/app/ui/controls.slint` and `deck.slint`): play, cue, SYNC,
headphone cue, hot cues in banks A and B, beat loop, beat jump and loop
roll pads, the loop unit, the tempo fader with key lock and the phrase
counter. Hot cues are kept between launches in `tablet-cues.json` in the
config folder; beat grids are kept with the analysis. The screen stays
awake while the app is open, and the sound comes back after a call.
The desktop's mixer sits between the two decks (gain, EQ, filter,
faders with meters, headphone cue, crossfader). Under the decks, Library
and FX switch the panel. Library is the desktop's library parts: the rail,
a tree of All Tracks and the music folder's folders, the track list, and
the side panel with Automix. A double tap loads a track on a deck that
isn't playing; + Automix puts the picked track on Automix's list. FX has
each deck's three effects under it as cards, and the Beat FX and both
decks' Color FX under the mixer. A Pad FX page on the pads plays an effect
while a pad is held.
Stems: a track has instant stems a moment after it loads, and
high-quality stems made on the iPad's GPU (or asked for with + HQ beside
the Stems pad page); NI STEM files play their own. The models are
downloaded the first time a deck needs them (`src/models.rs`). The
Stems page on the pads mutes stems, as the desktop's stem pads do.
Automix is the desktop's own (`crates/app/src/automix.rs`, shared as
it is), in the side panel. It keeps mixing while the app is in the
background.
Audio plugins: on iPadOS, the AUv3 effects and instruments installed from
the App Store. Effects are listed in the FX slots after the built-in ones,
with an EDIT key that opens the plugin's own screen as a sheet (swipe it
down to close). Synth, beside Library and FX, is a channel of its own for
one instrument (openDJ FM is built in): ON to the master, CUE to the
headphones, gain, level and EDIT. The instrument is told the decks' tempo
and beat and whether they play, and it gets every block even while
silent, so one that plays by itself keeps sounding: RemoteFM1 plays what
an M-VAVE FM-1's own keys play, through openDJ. Each plugin's sound is
kept in `tablet-plugin-sounds` in the config folder, and the Synth pick
in `tablet-automix.json`. iPadOS starts no helper programs, so plugins
run inside the app (an AUv3 runs in its own process anyway), through the
desktop's plugin host (`src/plugins.rs`). On the desktop,
`OPENDJ_PLUGINS_IN_PROCESS=1` does the same with the plugin host's test
effects.
Without a controller: hold a waveform and drag to scrub through the track,
as on the desktop (it plays on from there when let go, or stays paused);
hold − or + under a tempo fader to slow the deck down or speed it up and
line up the beats; ✕ beside the hot cue pads deletes the next cue pressed.
The Wave menu picks the waveforms' look as the desktop's Wave panel does
(RGB in either palette, 3-Band or Mono), drawn on the CPU as the
desktop's shader draws it (`src/wave.rs`).

The AUDIO pill opens where the sound goes: the output iPadOS plays
through and its channels, the master's and the headphones' channel pairs
(1-2 and 3-4 on a controller's own sound card, at first) and the buffer
size. High-quality stems are made only when asked for (+ HQ), on the GPU
through wgpu (Core ML is used on Macs only).

Your Mac's library comes along in its backups. The desktop app backs the
library up once a day (Settings › Library › Backups); put that backup
folder on the SD card with your music, or in iCloud Drive inside your
music folder. When the iPad reads the music folder, it looks for the
newest `.opendjbackup` in it (three folders deep) or in openDJ's own
folder, copies the library out of it (`tablet-library.sqlite` in the
config folder) and lists it: the tree gets the Mac's crates, playlists,
smart lists and imported lists above the folders, and the tracks bring
their beat grids, keys, hot cues, loops and phrases. Tracks are matched to
the iPad's files by the end of their path, so the card's `Collection`
folder can be iCloud's `DB`. The library is read-only on the iPad; hot
cues set there are kept in `tablet-cues.json` and win over the Mac's. The
refresh button by Library reads the newest backup again (`src/shared.rs`).

Controllers, for now: the **Pioneer DDJ-FLX4** (Mixxx's mapping) and the
**Allen & Heath Xone:K2** (openDJ's two-deck mapping). Their browse knobs
and LOAD buttons pick and load tracks. Add another by listing its files in
`controllers.txt` (the device files version 2 mappings name are all
bundled). The CONTROLLER pill opens a menu of the MIDI devices the iPad
sees, the mapping each runs (or why it doesn't), and Reload mappings.

Left out on purpose: changing the library (crates, playlists, grids)
on the iPad, history, recording, add-ons and HID controllers.

This build is for personal use, installed from Xcode. It is not for the
App Store: openDJ is GPL and contains Mixxx code, and the App Store's terms
conflict with the GPL.

## Try it on the desktop

```sh
OPENDJ_MUSIC=~/Music/some-folder cargo run -p opendj-tablet
```

## On iPad: install from Xcode

On a Mac with Xcode, an Apple ID (a free one installs for 7 days, a paid
developer account for a year) and the iPad plugged in:

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
brew install xcodegen
cd crates/tablet/ios
xcodegen
open openDJ.xcodeproj
```

In Xcode: pick the **openDJ** target › **Signing & Capabilities** › your
**Team**, choose the iPad as the run destination, and press **Run**. The
first build takes a while (Skia and the engine). On the iPad, allow the
developer in **Settings › General › VPN & Device Management** and turn on
**Settings › Privacy & Security › Developer Mode** if asked.

For an App Store or TestFlight build, set `OPENDJ_STORE=1` in the
scheme's build environment: it builds with `--features store` and bundles
only openDJ's own controller mappings (`controllers-store.txt`: openDJ
Lite's DDJ-FLX4 mapping and the Xone:K2's), none from Mixxx.

After pulling changes to `ios/project.yml` (or `ios/Assets.xcassets`), run
`xcodegen` again in `crates/tablet/ios`, then **Run**.

## Music

On first launch a welcome walks through the music folder, the Mac's
library and the controller; later it's all in **Settings** (top right).
In it, tap **Choose folder** and pick the folder your music is in: in iCloud Drive, On
My iPad, or a USB drive. openDJ remembers it. Subfolders are read too.
Tracks in iCloud Drive that aren't on the iPad yet show **iCloud** as their
length and download in the background; they load once they're here. Pick
a smaller folder if the iPad is short of space.

Or copy tracks into **Files › On My iPad › openDJ** (from a Mac: Finder ›
the iPad › Files › openDJ), then press **Rescan** in Settings.

## Controllers and audio

Plug the DDJ-FLX4 into the iPad's USB-C port (through a hub with power if
the iPad can't power it). It is class compliant: the iPad uses it as its
sound card, and openDJ finds its MIDI within a few seconds. With its four
output channels the master plays on 1-2 (the FLX4's master out) and the
headphones on 3-4; openDJ follows when it is plugged in or out, and the
AUDIO pill at the top shows the routing. Without it, only the master plays
(on the iPad's speakers or whatever is connected).

The Xone:K2 is MIDI only: use it with the FLX4 or another sound card
through a USB hub. Set it to its factory settings (Latching Layers off,
MIDI channel 15). On the desktop, `OPENDJ_CHANNELS=4` tries the
four-channel routing.

## Known gaps

- No Phone layout yet (iPhone, Android phones); it runs there, cramped.
  It will be designed with mockups first.

## On Android

The Android version is being brought upstream from an outside port in
small steps: build guards in the shared crates, a pull-mode engine output,
then the Gradle + cargo-ndk project in `android` with USB audio, Android
MIDI and the Storage Access Framework. Google Play and F-Droid come after
that. See the Android sub-issue of #867.

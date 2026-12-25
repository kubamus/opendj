# Tasks

openDJ Mobile: one touch app with Tablet and Phone layouts, on iOS/iPadOS and Android. The code is `crates/tablet`.

## 1. Shared (every platform)

- [x] 1.1 `crates/tablet`: two decks, the music folder, play, cue, sync, seek, crossfader, stacked waveforms with beat ticks, overviews
- [x] 1.2 Controllers through Mixxx mappings: browse knob and LOAD buttons pick and load tracks; headphones on a four-channel controller
- [x] 1.3 The desktop look: shared theme and fonts, logo, deck headers with cover or initials, the desktop's RGB waveform colours and bar lines, library headings and rows
- [x] 1.4 Audio routing: master 1-2, headphones 3-4 on a four-channel controller, re-routed when it is plugged in or out; headphone cue buttons; an AUDIO pill
- [x] 1.5 Controllers limited to the DDJ-FLX4 and the Xone:K2 two-deck mapping (`controllers.txt`), bundled by the Xcode build; a CONTROLLER pill
- [x] 1.6 Decks laid out as the desktop 2-Deck's for the 11" iPad, from the desktop's control-bound parts (`Controls` bound as on the desktop): header with the phrase counter, BPM and key; tempo fader with tempo and key lock; hot cue pads in banks A/B, beat loop, beat jump and loop roll pages; loop unit; slim SYNC
- [x] 1.7 Hot cues and saved loops kept between launches, by file path, in `tablet-cues.json` in the config folder
- [x] 1.8 Library from the SD card or iCloud, read-only, from the newest desktop backup in the music folder: tracks matched by path, with the desktop's grids, keys, cues, loops and phrases; crates, playlists, smart lists and imported lists in the tree
- [x] 1.9 The desktop's waveform looks from a Wave menu (RGB in both palettes, 3-Band, Mono), with headroom, RGB's grey fade and white attacks, edge shading, the peak overview and the grid behind
- [x] 1.10 The desktop's mixer between the decks; an FX panel under them (each deck's three effects as cards, Beat FX and Color FX under the mixer); a Pad FX pad page
- [x] 1.11 Stems: instant stems on load and high-quality stems on the iPad's GPU (models downloaded on first use), or NI STEM files; a Stems page on the pads, whose side column makes high-quality stems
- [x] 1.12 Automix: the desktop's Automix (shared code) mixing decks A and B, in the desktop's side panel (Automix tab) beside the track list; + Automix adds the picked track
- [x] 1.13 The library under the decks in the desktop's parts: the source rail, the folder tree (All Tracks and the music folder's folders), the track list with its columns and deck marks, and the side panel; a double tap loads on a deck that isn't playing
- [x] 1.14 An AUDIO menu on the AUDIO pill: the output and its channels, the master's and headphones' channel pairs, and the buffer size, kept between launches
- [x] 1.15 A welcome on first launch (music folder, the Mac's library, controller and sound) and a Settings page with the same and About; Choose folder and Rescan moved there from the top bar
- [x] 1.16 Play without a controller: hold the waveform to scrub (as the desktop), nudge keys under the tempo faders, and a delete key for hot cues on the pads

## 2. iOS and iPadOS

- [x] 2.1 Audio session: Playback category, short buffers, every output channel
- [x] 2.2 Shared crates build for iPadOS: Whisper optional, no HID, QuickJS bindgen, plain wgpu stems, Apple thread priority, folders and MIDI device watching
- [x] 2.3 Xcode project (XcodeGen) and Rust build script; README with install steps
- [x] 2.4 Screen kept awake while the app is open; outputs reopened when a call or Siri interruption ends
- [x] 2.5 Build with Xcode on a Mac and install on an iPad
- [ ] 2.6 Play a set with the DDJ-FLX4: sound, headphone cue, browse and load, jogs and pitch
- [x] 2.7 Pick a folder anywhere (iCloud Drive, USB drives) with security-scoped bookmarks; download iCloud files before loading
- [x] 2.8 AUv3 plugins: effects in the FX slots and instruments on their own channel, the plugin's view in a sheet, openDJ's tempo and transport, state kept; RemoteFM1 first (#1783)
- [ ] 2.9 Check AUv3 hosting on an iPad: RemoteFM1 with an FM-1 in time with a deck, an AUv3 effect in an FX slot, both views

## 3. Android

- [x] 3.1 Android build guards in the shared crates (`cfg(target_os = "android")`)
- [ ] 3.2 Engine pull-mode output for a platform audio thread
- [ ] 3.3 Android project in `crates/tablet/android`: entry point, APK, USB audio with master and headphones, Android MIDI, Storage Access Framework; a CI check for `aarch64-linux-android`
- [ ] 3.4 Play a set on an Android tablet with a controller

## 4. Phone layout

- [ ] 4.1 Phone layout in landscape and portrait for iPhone and Android phones, designed with mockups first

## 5. Later

- [ ] 5.1 Google Play and F-Droid listings for Android

# Proposal

Planned for: **v0.9 · In the club**

## openDJ Mobile

This change is openDJ Mobile: one touch app for tablets and phones, built on openDJ's shared engine and the desktop's UI parts. It has two layouts, Tablet and Phone, and runs on two platforms, iOS/iPadOS and Android, which are versions of the same app rather than separate ones. Shared code lives in `crates/tablet/src` and `crates/tablet/ui`; platform code stays behind `cfg(target_os = ...)` and in `crates/tablet/ios` and `crates/tablet/android`. The iPad version came first and is described below; the Android version and the Phone layout are planned in `tasks.md`. The crate keeps the name `crates/tablet` for now.

## Why

A DJ with an iPad and a class-compliant controller such as the DDJ-FLX4 has everything needed to play a set except software that runs there. The research in 2026-11 (iPad and iPhone review; Pi, Engine hardware and tablets review) found the engine, decoding, analysis and Mixxx controller scripts port to iPadOS with little change, and that the hard parts are a touch UI and the App Store's terms, which conflict with the GPL. A very small app installed from Xcode for personal use sidesteps the licence question and tests the port before any larger tablet work. Android tablets can reuse the same crate later.

## What Changes

- **A new crate, `crates/tablet` (`opendj-tablet`)**: its own small Slint window on openDJ's engine. Two decks, each with title, artist, BPM, remaining time, a whole-track overview (tap to jump) and CUE, PLAY and SYNC; both decks' waveforms stacked full width with beat ticks, scrolling around a centre playhead; a crossfader; and the tracks of one folder in a list with Load A and Load B. Touch targets are at least 44 px.
- **The desktop look**: the desktop's theme, fonts, logo, buttons and RGB waveform colours, imported from `crates/app/ui` rather than copied.
- **Controllers**: for now the DDJ-FLX4 (Mixxx's mapping) and the Xone:K2 (openDJ's two-deck mapping), listed in `crates/tablet/controllers.txt` and bundled in the app; the browse knob and LOAD buttons pick and load tracks from the list. With a sound card that has four output channels (as on the FLX4) the master plays on 1-2 and the headphones on 3-4, following when it is plugged in or out.
- **Music**: the app's Documents folder, which the Files app shows as On My iPad › openDJ; Rescan reads it again.
- **Audio session**: Playback category (plays with the screen locked and the ringer off), about 5 ms buffers, every output channel the route has.
- **Waveforms drawn on the CPU** into images, since Slint's wgpu interop is not known to work with the Skia renderer Slint uses on iOS.
- **Xcode project** made with XcodeGen (`crates/tablet/ios/project.yml`) and a build script that builds the Rust binary for the device or simulator.
- **Shared crates build for iPadOS**: Whisper word timing becomes an engine feature (`word-timing`, on by default) the tablet leaves out; HID controllers are off on iPadOS (no HID access for apps); QuickJS makes its bindings at build time there; stems use plain wgpu (cubecl's Metal path is macOS only); thread priority, MIDI device watching and the settings and cache folders follow macOS.
- It also runs on the desktop (`cargo run -p opendj-tablet`) to try changes without an iPad.

Not in the first iPad version: changing the library on the device, recording, add-ons, the plugin host, and App Store or TestFlight distribution. The Phone layout (iPhone and Android phones), the Android version (built with an outside contributor's Android port) and Google Play and F-Droid listings are later steps in `tasks.md`.

## Impact

- New crate `crates/tablet`; `crates/engine` (optional Whisper, Apple thread priority and folders), `crates/controllers` (HID off and QuickJS bindgen on iOS, run loop for MIDI devices), `crates/separation` (no Vulkan on iOS).
- The desktop app is unchanged: it keeps Whisper through the engine's default features.

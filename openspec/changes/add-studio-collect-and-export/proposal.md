# Proposal

Planned for: **v2.0** with openDJ Studio (add-opendj-studio). A user request after a comparison with another open DAW, 2026-12-24.

## Why

A Studio set names its samples and recordings by where they sit on this computer. Move the set to a stick, another computer or a collaborator and it opens with files missing; tidy the sample folder and an old set breaks. Finishing a track has gaps too: Export Audio writes one 24-bit WAV of the whole mix and nothing else, so stems for a remix or a mastering engineer, a 16-bit file for a CD or a FLAC for a store upload all need another app.

## What Changes

- **Collect All and Save:** File › Collect All and Save copies every file the set plays into a `Media` folder beside the set, unless it is there already: audio clips (Session, Arrangement and take lanes), frozen tracks' renders, Simpler and Drum Rack samples, reverb rooms, amp captures and cabinet responses. The same audio is copied once, however many clips or paths name it; two different files with the same name both keep their content. Each copy is checked against its source before the set points at it, the sources are never touched, and a file that can't be found is named and left as it was. The set is saved and opens again on the copies, which clears its undo history and reloads its plug-ins; the question before copying says so, with the number of files and their size.
- **A set that travels:** a set file names what is in its `Media` folder by its place there (marked, so a path from another operating system is never mistaken for one), so the set and its `Media` folder can be moved, renamed or copied to another computer and still open whole. Everything else keeps its full path, so a set that was never collected behaves as it does now.
- **Export options:** Export Audio asks what to write and how: the mix, each track on its own (stems), or both; WAV at 16-bit, 24-bit or 32-bit float, or FLAC at 16 or 24-bit; dither when the file has fewer bits than the mix. Stems line up with the mix and with each other, start at bar 1, and each carries its own track's devices, sends and automation.

## Capabilities

### Modified Capabilities

- `studio`: collecting a set's files, sets that travel, export options

## Out of Scope

- MP3 export (openDJ's own encoder build is LGPL and would join Studio's downloads; later if asked for).
- Collecting plug-ins, plug-in presets held outside the set, or the files a plug-in loads itself.
- Relinking missing files by search; a missing file stays named as it was.
- Sample-rate choice on export (stays 48 kHz).
- Loudness targets, which come with the Live export work (add-opendj-studio 6.6).

## Impact

- `crates/studio-engine`: a `collect` module (every file a set names, the copy plan, the copies) and set files written with marked `Media` paths; a file with such paths is format 2, which builds before this refuse to open, and every other file stays format 1 so older builds open it. The file writer picks the number.
- `crates/studio`: the File menu item and its question, and Export Audio's options and writers.
- openDJ's Session deck reads and writes the same set files, so its sets travel the same way.

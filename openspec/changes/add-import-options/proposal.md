# Proposal

Planned for: **v1.0 · Ready for any DJ switching over** (a user request after a review of the import flow, issue #1571, 2026-12-10)

## Why

openDJ imports six apps today (VirtualDJ, rekordbox, Mixxx, Traktor, djay Pro, the Music app) with Serato on the way, but every import is all or nothing per track. Only list groups can be switched off: cues, loops, grids, colours and ratings always come in. An import always re-syncs at launch, and one switch decides whose tags win for everything. A DJ moving over can't say "just my lists" or "just my prep". A DJ who still uses both apps can't keep their own cues while taking the other app's grids. Tracks whose files are gone are dropped without a word, and nothing shows what an import will do before it does it.

## What Changes

- **One page per app** in Settings › Library › Import: the apps listed at the top (set-up ones first, each with its state), and the chosen app's options below. The same page sets up an import and changes it later. It replaces the three-step wizard; the list picker stays as the Lists › Choose… dialog.
- **Parts.** Each importer says which parts its app has: new tracks, hot cues, memory cues, saved loops, beat grids, phrases, colours, ratings and plays. Each can be switched off; a part switched off leaves what already came in alone.
- **Presets:** Everything, Tracks and lists (no cues, loops, grids or phrases), Prep only (cues, loops, grids and phrases onto tracks already here; no new tracks, no lists). Custom shows when the ticks match none.
- **Keep in sync or Import once.** Once reads the library when it is set up and when the DJ presses Import again, not when the app's file changes.
- **Who wins, per part:** tags (the app or openDJ, as today), cues (Merge as today, the app's, or openDJ's: only onto tracks with none), grid (the app's unless edited here, as today, or openDJ's: only onto tracks with none).
- **Later steps:** Preview (a dry run and report), backup and Undo import, missing files kept, folder remap and relink; then converters (MP3 cue offset, key, colour snap, pads 9 to 16, loops, phrases), app order and review of unsure matches.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `library-import`: per-app options page, parts, presets, import once, who wins per part; later preview, fixes and converters

## Out of Scope

- Writing back to the other app (exports stay under File › Export).
- Engine DJ library import (its own change later).

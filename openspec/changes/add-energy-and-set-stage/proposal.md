# Proposal

Planned for: **v0.9.9 · More test releases before 1.0** (a user request after a review of Euphoria, an open key/energy analyser, 2026-12-15)

## Why

Key and tempo say whether two tracks fit together, not where a track belongs in a set. Harmonic-mixing tools rate energy from 1 to 10 and suggest a set stage, and DJs sort and filter by them. Euphoria (GPL-3.0, github.com/lvndry/euphoria) publishes both methods in full: its measurements, anchors, weights and cut points, with how well they agree with listeners. openDJ already measures loudness, onsets and the spectrum during analysis but shows none of it as a number a DJ can sort, filter or plan with.

Both are computed columns of their own. The DJ's star rating and their own tag groups (such as a "Trip Stage" group) stay as they are: nothing here reads, writes or replaces them.

## What Changes

- **Energy, 1 to 10**, measured as Euphoria's energy model 4 describes it, written from its documentation (no code copied). Every 4 s an 8 s window of the mono mix is measured: integrated loudness and loudness range (EBU R128), onsets per second, spectral flux and low-frequency share. Each scores 0 to 1 between fixed anchors (flux 0.0045-0.0105, loudness -14 to -6.5 LUFS, onsets 2.5-7 /s, range 12-1.5 LU), weighted 0.65 / 0.40 / 0.10 / 0.05 (low share 0), stretched from 0.1-0.9 and cut into ten steps. A track rates the mean score of its body: windows at most 6 LU below the loudness its loudest tenth reaches. The window ratings are kept as an energy curve.
- **Energy scale setting.** The anchors spread dance music over the scale, so calm, ambient and journey music lands mostly at 1-2 (measured: 57% of one such library at 1). Settings › Analysis › Energy: **Off** (the default: nothing measured, both columns empty, no extra analysis time), **Fixed** (the same as Euphoria, a track never changes when others are added) or **My library** (the same score ranked among the library's tracks and cut into tenths, so a calm library spreads over 1-10).
- **Set Stage: Warm-up, Build or Peak**, as Euphoria's set stage describes it, relative to the library: the track's percentile of tempo (weight 0.7), integrated loudness (0.2) and narrowness of loudness range (0.1) among the library's tracks; below 0.145 Warm-up, from 0.46 Peak, else Build. Unlike Euphoria it uses openDJ's tempo (edited and imported grids included), not one forced into 90-180 BPM, so slow tracks aren't doubled into Peak. Without a tempo, or with fewer than 10 tracks with one, a track has no stage; without a loudness range, tempo and loudness are scaled up to fill the score. Derived, never stored: it moves as the library changes.
- **In the library.** Energy and Set Stage columns, sortable; `energy:` (a value, comparison or range) and `setstage:warmup|build|peak` searches (`stage:peak` too; `stage:` already searches the Inbox stages), which also work as smart-list rules; both in the Info panel. Stored per track: the energy score, integrated loudness and loudness range.
- **Older analyses.** Tracks analysed before this get their energy in a quiet background pass once Energy is turned on (the same pass that finds keys again), from their cached analysis and their audio; it rests while a deck plays.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `track-analysis`: energy rating and curve, loudness range.
- `track-browser`: Energy and Set Stage columns and Info panel lines; Energy scale setting.
- `library-search`: `energy:` and `setstage:` (and `stage:warmup|build|peak`).

## Out of Scope

- Writing energy into tags or exports, and reading other apps' energy ratings on import.
- Energy-aware Automix, set builder or track suggestions. The curve is kept for them.
- A Closing stage (Euphoria doesn't offer one either: closing is chosen by when a track plays).
- Changing the set builder's use of stars as intensity.

## Impact

Engine analysis (energy meter, cache format extended at the end so older entries still load), library schema (`tracks.energy`, `tracks.lufs`, `tracks.loudness_range`), browser columns, search, Info panel, Settings › Analysis, docs (a "How energy is rated" page crediting Euphoria's method).

# Proposal

Planned for: **v0.9.7** (issue #1387)

## Why

Setting hot cues by hand on every track is the slowest part of getting a collection ready, and openDJ already knows where each track's intro, drops, breaks and outro are from its phrases. The Prep layout planned "suggested cues from phrases" (add-prep-layout 4.1) but only inside Prep, so pads on a deck, controller pads and exported hot cues gain nothing until a track has been prepped by hand.

## What Changes

- **Smart Cues.** Hot cues placed from the track's phrases when it loads, each on a bar line of the grid. A Smart Cues button under each deck's hot cue pads shows them for the track on that deck; a switch in Settings (On every track, off by default) shows them on every track as it loads.
- **Phrases set (Automatic).** Eight fixed slots, so the same pad means the same thing on every track: 1 Start (first downbeat with music), 2 Intro end (first phrase after the Intro), 3 All in (first Chorus, Verse or Drop phrase, skipped when it is the first Drop), 4 Build (the phrase right before the first Drop, whatever its label), 5 Drop (first Drop), 6 Break (longest Breakdown after the first Drop), 7 Drop 2 (the Drop after that Break), 8 Outro (start of the Outro, else 16 bars before the music ends). A slot whose section is missing stays empty. Colours follow the phrase colours.
- **Names say where the cue sits:** the section, plus a bar offset when it is not on the section's start ("Build + 4", "Drop − 8").
- **Settings › Decks › Smart Cues:** On every track; Number of cues (8 by default, follows the pad count of a connected controller with fewer pads); Bank A or B (B by default, so they sit beside the DJ's own 1–8); Hide own cues (shows only the Smart set, own cues hidden, never deleted).
- **The DJ's cues come first.** Smart Cues never delete, move or rename the DJ's own or imported cues. In Bank A, a pad that holds an own cue keeps it.
- **Kept only when kept.** The Smart set is made on load and not stored. Editing any one Smart cue (move, rename, recolour, delete) or Bank › Save stores the whole set as the DJ's own cues. Kept cues are exported like any hot cue.
- **Bank menu** on the hot cue pads: Save, Fill (Smart cues only on empty pads), Sort (cues in track order, no gaps), Clear.
- **Many tracks at once:** right-click a list, crate or selection › Save Smart Cues.
- **Prep:** the 2-Deck phrase bar under Prep's overview, with a dashed flag at each Smart cue; click a flag to keep the set, K keeps it and moves on.
- **Custom rules (step 2).** Settings › Decks › Smart Cues › Rules: Automatic | Custom. Custom shows a grid of pads, each a rule: phrase kind, which one (1st, 2nd, 3rd, last), offset in bars, an optional loop length, colour, and Otherwise (a fallback rule when the section is missing); a pin keeps a rule's pad even when it is empty. Presets: Phrases (the Automatic set) and Mix Points (Automix mix-in and mix-out points); add, rename and share presets as files.

## Out of scope

- Rules learned from cues already set in a list (a later step).
- Conditions on a rule (genre, BPM, length).
- Vocal-entry cues (they need vocal stems on every track).

## Capabilities

### Modified Capabilities

- `performance-pads`: Smart Cues on the hot cue pads, the Bank menu.

## Impact

- Engine: new `smart_cues.rs` (rules over `phrases.rs` and the grid, with tests; placement partly from ClubCraft `analysis/cues.rs`, MIT, notice kept), Smart set on the loaded track beside its hot cues.
- Library: kept cues saved with `cues.source = 'user'`; presets in settings.
- App: SMART button and Bank menu on the hot cue pads, Settings › Decks › Smart Cues, Save Smart Cues in the browser menus, Prep phrase bar flags.

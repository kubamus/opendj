# Proposal

Planned for: **v0.9.7 · More test releases before 1.0** (a user request, issue #1234, 2026-11-30)

## Why

Most DJs who want openDJ to look like their own only want a different accent colour. Today the accent, Electric Lilac, is about 30 separate shades in `theme.slint` (selections, lit pills, hover, the deeper text lilac in Light, key marks, the dark ink on lilac fills), so there is no single value to change. File-based colour schemes (add-skin-format, v1.0) are a bigger job; an accent choice gives most of the benefit first and is the base those schemes build on.

## What Changes

- `Theme.accent` becomes a value Rust sets. Every lilac shade derives from it in OKLCH: its lightness stays (so text and fills keep their contrast), its chroma scales with the accent's and its hue turns by the angle from lilac to the accent. With the accent at lilac every shade is exactly what it was.
- Settings › Appearance gets an Accent color row: eight swatches at lilac's lightness, lilac first, and + opening a picker for any colour. The list waveforms' Lilac shades become Accent shades and follow it. The choice is saved and applies at once in Dark and Light.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `app-layout`: an accent colour picked in Settings

## Out of Scope

- The logo artwork, which stays lilac.
- Waveform colours, which keep their own setting; cue, track and crate colour palettes.
- openDJ Studio's own theme, which gets its own skins in the same format (add-skin-format).
- Colour scheme files (add-skin-format).

## Difficulty

**Small: two PRs.** The derived shades touch only `theme.slint`; the Settings row and saving the setting are small.

## Performance

Nothing per frame. Changing the accent recomputes about 30 colours once.

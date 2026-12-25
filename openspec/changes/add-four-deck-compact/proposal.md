# Proposal

Planned for: **v0.9.9 · More test releases before 1.0** (a user request after a review of 4-deck layouts, issue #1744, 2026-12-15)

## Why

4-Deck shows four equal strips, so decks 1 and 2, the ones most DJs play on, lose their jogs, tempo faders and big pads. Many four-deck sets keep two main decks and use decks 3 and 4 for an acapella, a loop, a tool track or a Session track. Those need a deck on screen but not a full one.

## What Changes

- A new layout, **4-Deck Compact** (layout number 5), in the layout menu next to 4-Deck (off until the DJ switches it on in the menu's chooser).
- Decks 1 and 2 are the 2-Deck decks either side of the mixer, with the deck number on the cover on hover.
- Decks 3 and 4 are slim decks (92 px) under them: the cover on the outer side with SYNC under it, title and artist, then BPM over the key and the remaining time at the inner end, a thin overview, and the 2-Deck deck bar (Smart Cues, loop, Instrumental | Acapella) with PLAY and CUE at its inner end, by the mixer.
- The four large waveforms in lanes over the decks, in the order 3, 1, 2, 4, at 4-Deck's lane heights.
- Two mixers, both 254 px wide like the 2-Deck mixer, picked from the crossfader's right-click menu and saved (`compact_mixer`):
  - **2+2**: the 2-Deck mixer by decks 1 and 2, then a short part by decks 3 and 4 with their GAIN, fader, headphone cue and meters.
  - **4**: four equal channel strips, 3 1 | 2 4 (deck colour, GAIN, HIGH, MID, LOW, FILTER, fader, headphone cue), the knob mode and the four meters in the middle.
  In both, the crossfader runs the mixer's width with the decks on each side as outlined chips at its ends; its right-click menu also sets each deck's side.
- The FX bar keeps the 2-Deck widths with a 24 px header line over each unit: FX 1 and FX 2 with their send-to menu, D/W, AUTO | TAP and routed deck chips, and Beat FX.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `app-layout`: a new 4-Deck Compact layout.

## Out of Scope

- Tempo for decks 3 and 4 on screen (SYNC and controllers cover them).
- An instrument or Session track face on the slim decks (they show the track view).
- 4-Deck Grid (designed, a later change).
- Group/Single mode, presets and Trails in the FX unit menu.

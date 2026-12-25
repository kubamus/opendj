# Proposal

Planned for: **v0.9.9 · More test releases before 1.0** (a user request after a review of 4-deck layouts, issue #1760, 2026-12-15)

## Why

With four decks playing at once, every deck needs its own scrolling waveform beside its controls: matching beats across four lanes stacked away from the decks is hard. 4-Deck and 4-Deck Compact keep the waveforms in lanes over the decks. A grid of four equal decks, each with its own waveform and a mixer for each row, suits DJs who play all four decks the same way.

## What Changes

- A new layout, **4-Deck Grid** (layout number 6), in the layout menu (off until the DJ switches it on in the menu's chooser).
- Four equal decks in two rows, decks 1 | 2 over decks 3 | 4. No waveform lanes over the decks: each deck shows its own scrolling waveform (62 px) over its overview, and the phase strip above them while the phase meter is on.
- A deck's header shows its cover, title and artist, the remaining time, the BPM over ‹ KEY › and the key, and its number large in the deck's colour.
- A tempo column on the right of every deck: the tempo ▾ (key lock, quantize, reset, range), the tempo fader and the key lock padlock.
- A foot row: PLAY, CUE, IN, OUT, ‹ length ›, Instrumental | Acapella, four hot cues and SYNC under the tempo column.
- A mixer for each row between its two decks, 254 px wide like the 2-Deck mixer: per channel the knob mode, GAIN, FILTER and the meter on the outer side, HIGH, MID, LOW, the fader and the headphone cue on the inner side.
- A 32 px bar between the rows with the crossfader and the decks on each side as chips at its ends; its right-click menu sets each deck's side.
- An empty deck shows an outlined cover, "Empty / No track loaded" and an outlined drop area in place of the waveforms; its foot row dims while the number, tempo and SYNC stay.
- The FX bar keeps the 2-Deck widths with a header line over FX 1, Beat FX and FX 2.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `app-layout`: a new 4-Deck Grid layout.

## Out of Scope

- Phrase bars on the overviews as a Grid-only option (the overviews follow the app's phrase setting).
- Instrument, Groove Box and Session track faces on grid decks (they show the track view).

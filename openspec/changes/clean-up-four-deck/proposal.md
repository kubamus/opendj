# Proposal

Planned for: **v0.9.9 · More test releases before 1.0** (a user request after a review of 4-deck layouts, issue #1739, 2026-12-15)

## Why

The 4-Deck strips grew one control at a time: a number box and a small cover crowd the header, the channel row has a mode button, the transport row has its own boxed buttons with IN/OUT squeezed in, and the bar under the strips repeats each deck's crossfader side (L T R), SYNC and BPM around a crossfader box that does not line up with the strips. At 1440x875 the strips leave about four library rows and the level fader is short.

## What Changes

- **Header**: a bigger cover (76 px) with no number box; the deck number shows as a band in the deck's colour along the cover's foot on hover (and while a two-deck controller's side plays that deck), and a click on it moves the controller side there. The time sits top right with ‹ KEY › and the key under it; the overview runs the header's full width under them. No beat counter in the strips.
- **Channel row** (110 px): GAIN, HIGH, MID, LOW and FILTER spread evenly over a flush bar along the row's foot, as the 2-Deck deck's bar: PLAY (green tint), CUE, the headphone cue, the auto loop (‹ length ›) and Instrumental | Acapella. No EQ mode button: a right-click on HIGH, MID or LOW picks EQ, Stems or Sculpt (the filter knob's right-click keeps its Color FX list). The meter sits over the bar's last cell; the level fader runs the row's full height at the strip's edge. IN/OUT leave the strip (manual loops stay on controllers and in 2-Deck).
- **Crossfader bar** (32 px, under the strips): each deck's SYNC, BPM, tempo readout ▾ (key lock, quantize, reset, range) and a thin tempo fader on its strip's outer side, mirrored for decks 2 and 4; the 2-Deck crossfader in the middle with each side's decks as outlined chips at its ends. A right-click on it switches it off and on and puts each deck on a side (L | T | R), replacing the L T R buttons.
- **Pads** under the crossfader bar, one block per strip, as on 2-Deck; a deck playing a live input or Session track shows its strip there instead.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `app-layout`: the 4-Deck strip contents and the bar under them.

## Out of Scope

- The FX bar lined up with the strips and a slim Beat FX line (a follow-up step of this change).
- 4-Deck Compact and 4-Deck Grid arrangements (designed, not part of this change).

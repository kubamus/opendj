## MODIFIED Requirements

### Requirement: Layouts
The layout menu at the top left SHALL offer Simple (decks 1 and 2 as one row each, library gets most of the screen), 2-Deck (full decks with pads and FX, mixer between) and 4-Deck (djay style, strips in the order 3, 1, 2, 4, each with EQ, filter, gain, fader, transport, loop, tempo, pads and FX). The choice SHALL be saved (`layout`).

In 4-Deck each strip SHALL show its header (cover, title, time, key and overview), then a channel row with GAIN, HIGH, MID, LOW and FILTER over a flush bar (PLAY, CUE, headphone cue, auto loop, Instrumental | Acapella) and a level fader the row's full height. A bar under the strips SHALL hold each deck's SYNC, BPM, tempo and a tempo fader on its strip's outer side, with the crossfader in the middle; the pads SHALL follow under it.

#### Scenario: 4-Deck order
- **WHEN** 4-Deck is chosen
- **THEN** four strips show left to right as decks 3, 1, 2, 4

#### Scenario: Deck number on hover
- **WHEN** the pointer is over a 4-Deck strip's cover
- **THEN** the deck number shows as a band in the deck's colour along the cover's foot

#### Scenario: Crossfader sides
- **WHEN** the DJ right-clicks the 4-Deck crossfader and picks R for deck 3
- **THEN** deck 3 is on the crossfader's right side and its chip shows at the crossfader's right end

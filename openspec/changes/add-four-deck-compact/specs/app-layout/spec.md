## ADDED Requirements

### Requirement: 4-Deck Compact layout
The layout menu SHALL offer 4-Deck Compact (layout number 5): decks 1 and 2 as the 2-Deck decks either side of the mixer, slim decks 3 and 4 under them, and the four large waveforms in lanes over the decks in the order 3, 1, 2, 4. A slim deck SHALL show its cover with SYNC under it on the outer side, the title, artist, BPM, key and time, a thin overview, and the 2-Deck deck bar with PLAY and CUE at its inner end. The mixer SHALL be one of "2+2" (the 2-Deck mixer by decks 1 and 2 and a short GAIN, fader and headphone cue part by decks 3 and 4) or "4" (four channel strips in the order 3, 1, 2, 4), picked from the crossfader's right-click menu and saved (`compact_mixer`).

#### Scenario: Compact order
- **WHEN** 4-Deck Compact is chosen
- **THEN** decks 1 and 2 show as full decks either side of the mixer, deck 3 under deck 1 and deck 4 under deck 2

#### Scenario: Mixer choice
- **WHEN** the DJ right-clicks the crossfader in 4-Deck Compact and picks "4"
- **THEN** the mixer shows four channel strips the full height of the decks, and the choice comes back on the next start

#### Scenario: Deck number on hover
- **WHEN** the pointer is over a deck's cover in 4-Deck Compact
- **THEN** the deck number shows as a band in the deck's colour along the cover's foot

## ADDED Requirements

### Requirement: 4-Deck Grid layout
The layout menu SHALL offer 4-Deck Grid (layout number 6): four equal decks in two rows, decks 1 and 2 over decks 3 and 4, with each row's two channels in a mixer between its decks and the crossfader in a bar between the rows. Each deck SHALL show its own scrolling waveform over its overview, its header (cover, title, artist, time, BPM, key and its number in its colour), a tempo column on its right (tempo menu, tempo fader, key lock) and a foot row (PLAY, CUE, IN, OUT, loop length, Instrumental | Acapella, four hot cues, SYNC). No waveform lanes SHALL show over the decks.

#### Scenario: Grid order
- **WHEN** 4-Deck Grid is chosen
- **THEN** decks 1 and 2 show in the top row and decks 3 and 4 in the bottom row, each with its own waveform

#### Scenario: Row mixers
- **WHEN** the DJ moves the fader beside deck 3 in 4-Deck Grid
- **THEN** deck 3's channel level changes, from the mixer between decks 3 and 4

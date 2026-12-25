## ADDED Requirements

### Requirement: Effects on one stem
An effect slot SHALL be able to work on one stem (Drums, Bass, Melody or
Vocal) of the decks its unit is sent to, with the rest of each deck passing
by dry. With the effect off or its unit at dry, the deck SHALL sound as
without it. On a track without stems the slot SHALL work on the whole deck.

#### Scenario: Echo on the vocal
- **WHEN** an Echo slot is set to Vocal and switched on
- **THEN** only the vocal echoes, and the drums, bass and melody play on dry

#### Scenario: Solo on a stem
- **WHEN** a Solo slot is set to Vocal and switched on
- **THEN** only the vocal plays

#### Scenario: Unchanged at dry
- **WHEN** a slot is on a stem with its unit at dry
- **THEN** the deck sounds as it does without the slot

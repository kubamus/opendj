## ADDED Requirements

### Requirement: PLAY brake and spin-up
Each deck SHALL have a brake time and a spin-up time in seconds (`brake_time`, `spinup_time`; 0 by default, meaning instant), set for every deck by the "PLAY brake" and "PLAY spin-up" settings. With a brake time, PLAY on a playing deck SHALL slow it evenly to a stop over that time, the pitch falling with the speed whatever key lock says. With a spin-up time, PLAY on a stopped deck SHALL bring it evenly up to speed over that time. CUE, hot cues, jumps, loading and the track's end SHALL still stop and start at once, CUE during a brake SHALL return to the cue point without moving it, a synced deck (or any deck with sync on PLAY) SHALL start at full speed, and scratching, the vinyl record, fast search or a held seek SHALL end a brake or spin-up.

#### Scenario: PLAY brakes
- **WHEN** the brake time is 1 s and PLAY is pressed on a playing deck
- **THEN** the deck slows to a stop over 1 s, its pitch falling, and is paused

#### Scenario: CUE stays instant
- **WHEN** the brake time is 1 s and CUE is pressed on a playing deck
- **THEN** the deck stops at once at the cue point

#### Scenario: PLAY during a brake
- **WHEN** PLAY is pressed again while the deck is still slowing down
- **THEN** the deck speeds up from its current speed, over the spin-up time if one is set

#### Scenario: A synced deck starts on the beat
- **WHEN** the spin-up time is 1 s and PLAY is pressed on a synced deck
- **THEN** the deck starts at full speed, in phase with the deck it follows

#### Scenario: Off by default
- **WHEN** neither time is set
- **THEN** PLAY starts and stops the deck at once, as before

## ADDED Requirements

### Requirement: Trails (post-fader FX units)
Each FX unit SHALL have a Trails switch. With it on, the unit SHALL process
its decks after their channel fader and the crossfader, so echo and reverb
tails keep sounding in the main mix after the fader or crossfader closes.
With it off, the unit SHALL stay before the fader. With an external mixer
the unit SHALL stay on the deck outputs either way. The switch SHALL be
remembered between sessions.

#### Scenario: Tail after a fader cut
- **WHEN** a unit with Trails on plays an echo on deck 1 and deck 1's channel fader closes
- **THEN** the echoes keep sounding in the main mix and die away

#### Scenario: Pre-fader cut
- **WHEN** the same unit has Trails off and the fader closes
- **THEN** the echoes stop with the deck

#### Scenario: No change at full fader
- **WHEN** the fader is fully up and the crossfader is open
- **THEN** switching Trails does not change what is heard

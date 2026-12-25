## ADDED Requirements

### Requirement: Timecode control
A deck set to timecode SHALL follow the speed, direction and position of the vinyl on its input, in absolute or relative mode.

#### Scenario: Needle drop
- **WHEN** the needle drops halfway in absolute mode
- **THEN** the deck jumps halfway through the track

#### Scenario: Lead-in
- **WHEN** the needle sits in the record's lead-in
- **THEN** the deck waits at the track's start and plays from there once the needle passes the lead-in

#### Scenario: Relative cueing
- **WHEN** the needle drops in relative mode with cueing set to hot cue
- **THEN** the deck jumps to the hot cue nearest to where the needle landed

#### Scenario: Needle lifted
- **WHEN** the needle is lifted
- **THEN** the deck stops where it is

#### Scenario: Record end
- **WHEN** the needle nears the end of the record in absolute mode
- **THEN** the deck keeps playing at the same speed, and follows in relative mode once the needle is put back on the record

#### Scenario: Passthrough
- **WHEN** passthrough is on for a deck
- **THEN** the deck plays its timecode input's audio and the record drives nothing

#### Scenario: Mixer preset
- **WHEN** a DVS mixer from the list is connected and picked under Set up for
- **THEN** each deck it has takes its timecode from that mixer's input pair for that deck, with vinyl control on

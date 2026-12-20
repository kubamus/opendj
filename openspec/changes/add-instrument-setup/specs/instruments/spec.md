## ADDED Requirements

### Requirement: Instruments added in Settings
Settings SHALL have an Instruments page listing the hardware synths and other MIDI instruments the user owns. The user SHALL add one from the bundled synth profiles or as an Other MIDI instrument with a name of their own, set it up there (MIDI output, channel, audio interface and input, gain and limiter, latency, clock) and remove it. The deck's SETUP panel and the Settings page SHALL edit the same setup.

#### Scenario: Add a synth
- **WHEN** the user picks + Add instrument › Moog Messenger in Settings › Instruments
- **THEN** the Messenger shows in the page's list and in the Jam list's Hardware synths

#### Scenario: A synth plugged in but not added
- **WHEN** a MicroFreak's MIDI port appears and the MicroFreak is not added
- **THEN** Settings › Instruments offers to add it in one line

#### Scenario: A synth with no profile
- **WHEN** the user adds an Other MIDI instrument named "Juno-106" on a MIDI interface's port
- **THEN** it loads on the instrument deck and plays notes and clock on that port and channel

### Requirement: Jam list shows added instruments only
The Jam list's Hardware synths section SHALL list only added instruments. Synths set up before this requirement SHALL count as added.

#### Scenario: Nothing added
- **WHEN** no instrument is added
- **THEN** the Jam list lists no hardware synth; they are added in Settings › Instruments

### Requirement: Jam list favorites
The Jam list SHALL have Favorites and All tabs. Favorites SHALL list the starred items, opening first when any is starred. It SHALL start with Groove Box, Looper and every added instrument, and a reset SHALL put those back.

#### Scenario: A new instrument is a favorite
- **WHEN** the user adds the MicroFreak
- **THEN** it is starred and listed under Favorites

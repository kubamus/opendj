## ADDED Requirements

### Requirement: Guitar on the instrument deck
The instrument deck SHALL be able to play a guitar instead of a plugin or a hardware synth. The guitar's sound SHALL come from the chosen audio input, summed to mono, through input drive, a noise gate, the Amp and Cab blocks and an output level, and SHALL play in stereo through the deck's scope, effects and mixer channel.

#### Scenario: Play a guitar through the deck
- **WHEN** a guitar is loaded on the instrument deck and the player strums
- **THEN** the guitar is heard through the instrument's channel and the deck's effects

#### Scenario: Gate between phrases
- **WHEN** the player stops playing and only hum stays on the input, below the gate's threshold
- **THEN** the guitar's sound fades to silence until the player plays again

### Requirement: Amp captures
The guitar SHALL run a neural amp capture (`.nam`) loaded from disk, built off the audio thread, with nothing allocated or freed on the audio thread. A capture made at another sample rate than the engine's SHALL be run at its own rate.

#### Scenario: Load a capture
- **WHEN** the player loads a `.nam` capture while playing
- **THEN** the next buffers play through it, with no dropout

#### Scenario: Capture at another rate
- **WHEN** the engine runs at 44.1 kHz and the capture was made at 48 kHz
- **THEN** the capture hears its input at 48 kHz and its output comes back at 44.1 kHz

### Requirement: Cabinet impulse response
The guitar SHALL convolve its sound with a loaded cabinet impulse response, resampled to the engine's rate and cut to 200 ms. The Cab block SHALL start off when the loaded capture says it already includes a cab.

#### Scenario: A capture with a cab
- **WHEN** the player loads a capture whose details say it includes a cab
- **THEN** the Cab block turns off

### Requirement: Guitar tuner
The deck SHALL show the guitar input's pitch as a note and cents from 40 Hz up, and SHALL be able to mute the guitar while tuning.

#### Scenario: Tune the low string
- **WHEN** the tuner is on and the player plays an open low E 10 cents flat
- **THEN** the tuner shows E and about -10 cents

### Requirement: Guitar latency readout
The deck SHALL show about how long the guitar takes from the input to the outputs, in milliseconds, from the input and output buffers, the input queue and any resampling.

#### Scenario: Smaller buffer
- **WHEN** the player lowers the audio buffer from 512 to 128 frames
- **THEN** the latency shown drops

### Requirement: Guitar tone and octave
The guitar SHALL have a Bass, Middle and Treble tone stack after the amp (flat at the middle position, switchable with EQ), a low cut and a high cut after the cab, and an octave pedal before the amp that adds the guitar one octave down or up, mixed with the dry sound.

#### Scenario: Octave down
- **WHEN** the player turns on OCT at -1 and plays an A at 220 Hz
- **THEN** the guitar sounds at 220 Hz and 110 Hz

### Requirement: Guitar rigs
The deck SHALL save the amp capture, the cabinet and the knobs as a named rig, step through the rigs from the title, mark the rig as changed once a knob or file moves, and load the last rig again with the guitar. The title's picker SHALL list rigs, and amp captures and cabinets from folders the player adds (a loaded file's folder joins them).

#### Scenario: Recall a rig
- **WHEN** the player saves a rig "Lead", turns the drive, then picks "Lead" again
- **THEN** the drive returns to where "Lead" kept it and the name no longer shows as changed

### Requirement: Guitar looper
The guitar deck SHALL have a LOOP page with two loops, A and B, that record the guitar after its rig and play under it. Each loop SHALL keep its overdubs as layers that can be undone and redone, and SHALL play at half, normal or double speed, backwards, or over its first half only. A loop SHALL record a free length (until tapped again) or a number of bars at the mix's tempo, starting at once, on the next bar line (optionally after a bar of clicks), or on the first note heard. The looper SHALL capture the last bars heard into an empty loop and save a loop as a WAV file.

#### Scenario: Overdub and undo
- **WHEN** the player records a one-bar loop, overdubs a pass and taps UNDO
- **THEN** the loop plays as first recorded, and REDO brings the overdub back

#### Scenario: Second loop in time
- **WHEN** loop A plays and the player picks B and taps record with Start on the next bar
- **THEN** B starts recording on the next bar line and both loops play together

### Requirement: Amp and Cab devices
Session and Studio tracks SHALL offer Amp (a `.nam` capture with input, bass, middle, treble and output) and Cab (an impulse response with low cut, high cut and output) as built-in devices, playing through the same amp and cabinet engine as the guitar deck. The device card SHALL show the file it plays and open a file picker when clicked, keep the knobs when the file changes, and refuse a file it can't play without changing the sound. A set SHALL keep each device's file path and knobs and read the file again on open.

#### Scenario: Amp on a Session track
- **WHEN** the player adds Amp to a Session track and picks a capture from its card
- **THEN** the card shows the capture's name and the track plays through it

#### Scenario: A file that isn't a capture
- **WHEN** the player picks a text file that isn't a `.nam` capture for an Amp
- **THEN** the card says it can't play that file and the device keeps its last capture

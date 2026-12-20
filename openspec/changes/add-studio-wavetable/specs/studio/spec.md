## ADDED Requirements

### Requirement: Wavetable device
openDJ Studio SHALL include a built-in Wavetable instrument with two wavetable oscillators, each with a choice of table, a position that blends through the table's waves, pitch, detune and gain; a sine sub oscillator; one low-, high- or band-pass filter with an envelope amount; an amplitude envelope; unison; volume, velocity and polyphony. Its tables SHALL come from Adventure Kid Waveforms (CC0) and SHALL be band-limited so high notes don't alias. Picking a table while notes play SHALL NOT interrupt the audio.

#### Scenario: Sweeping the position
- **WHEN** a note is held on Wavetable and Osc 1 Pos is turned from 0 % to 100 %
- **THEN** the tone changes smoothly through the table's waves without clicks

#### Scenario: High notes
- **WHEN** C8 is played on the Saw table
- **THEN** it sounds without aliasing tones

### Requirement: Live's Wavetable in a set
When a Live set is opened, a track whose instrument is Live's Wavetable SHALL play on the built-in Wavetable device with the set's oscillator, sub, filter, amplitude envelope, unison and volume settings. Each oscillator SHALL use the table nearest the Live wavetable's category and name; settings the device lacks SHALL be left out.

#### Scenario: Opening a set
- **WHEN** a set whose Bass track uses Wavetable with Osc 1 on a Basics saw, transposed down an octave, with a 900 Hz low-pass is opened
- **THEN** the Bass track shows Wavetable on the Saw table, -12 st, with the filter at 900 Hz, and plays its clips

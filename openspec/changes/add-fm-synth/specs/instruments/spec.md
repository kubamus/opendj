## ADDED Requirements

### Requirement: Built-in FM synth
openDJ SHALL include an FM instrument, openDJ FM, that plays DX7-format 6-operator patches polyphonically (8 voices) with velocity, pitch bend, mod wheel vibrato and sustain pedal. It SHALL offer eight macros (Brightness, Envelope, Attack, Release, Vibrato, Spread, Tone, Velocity) and no per-operator editor. It SHALL come with factory presets and SHALL import DX7 .syx cartridges and single voices.

#### Scenario: Factory preset
- **WHEN** the DJ loads openDJ FM on an instrument deck and picks the factory preset "E.PIANO 1"
- **THEN** notes play that electric piano sound

#### Scenario: Macros
- **WHEN** the DJ turns Brightness up
- **THEN** the sound gets brighter on held and new notes

#### Scenario: Cartridge import
- **WHEN** the DJ imports a 32-voice .syx cartridge
- **THEN** its 32 voices appear in My presets under the cartridge's name

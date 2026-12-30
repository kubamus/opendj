# Tasks

## 1. The API and mono bend

- [x] 1.1 `Controls::note_expression` with a per-track expression table read each block (not the command ring); with MPE off, channel bend (±2), CC74 and pressure while the track holds one source key (test: through a Chord device)
- [ ] 1.2 The phone remote's note.move calls `note_expression` (the iPad Session page thread)

## 2. Plug-in delivery spike

- [x] 2.1 CLAP: read the plug-in's note dialects; CLAP dialect gets member-channel bend, CC74 and pressure as Tuning, Brightness and Pressure with no raw copy, others raw MPE MIDI; `MIDI_MPE` offered (reporting it back is part of 3.2) (test: `mpe::Held`)
- [x] 2.2 VST3: noteId table; note expression Tuning and Brightness plus poly pressure when the controller has `INoteExpressionController`, else per-channel `IMidiMapping` on channels 1-15 (tests: table, normalisation, mapping)
- [ ] 2.3 Mac check by ear with one CLAP and one JUCE VST3 MPE synth (for example Surge XT and Vital), once 3.1 sends member channels

## 3. MPE voices

- [x] 3.1 Voice table for live keys with member channels 2-16, rotation and stealing, clean channel start, MPE Configuration Message (again when the plug-in restarts, and with 0 members when MPE turns off), changed values only, room kept for notes ahead of expression; All Notes Off and MIDI To per voice. Clip notes stay on channel 1; a track with MIDI effects stays on the one-key bend until 3.3 (tests: rotation and stealing, zone on and off)
- [x] 3.2 `mpe` on `DeviceInfo`, saved in `.odset`; `Controls::device_mpe` and `set_device_mpe` (test: round trip, old files off)
- [ ] 3.5 `.als`: read and write Live's MPE switch for a plug-in device (needs a real Live set to confirm the tag); a CLAP plug-in reporting MIDI-MPE turns it on when added
- [ ] 3.3 Source tags through every MIDI effect and the rack (`NoteEvent.src`, `Voices.src`, `Kind::On`); echoes after release carry none (tests per effect)
- [ ] 3.4 MIDI To keeps member channels with MPE on, counted from the track's channel (test)

## 4. App

- [x] 4.1 The MPE pill on the instrument's device card (switches it) and an MPE badge on the Session deck face's title

## 5. Built-in instruments

- [ ] 5.1 Simpler: bend and pressure per voice
- [ ] 5.2 The Analog synth: bend, slide (filter) and pressure per voice

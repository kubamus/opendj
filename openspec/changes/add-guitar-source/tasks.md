# Tasks

## 1. Engine

- [x] 1.1 Guitar source on the instrument slot: Instrument input summed to mono, drive, noise gate, output level, out in stereo through the deck's scope and effects
- [x] 1.2 Amp block: `.nam` captures through `nam-rs`, loaded off the audio thread, resampled when the rates differ
- [x] 1.3 Cab block: impulse response by partitioned FFT convolution, off when the capture includes a cab
- [x] 1.4 Tuner (note and cents, mute while tuning) and the latency readout
- [x] 1.5 Tone stack (Bass, Middle, Treble), low and high cut, octave pedal (-1/+1 with mix)

## 2. App

- [x] 2.1 Guitar in the Jam list; the input picked as for a hardware synth
- [x] 2.2 Deck controls for the guitar after mockups; load a capture and an impulse response, kept between sessions
- [x] 2.3 Docs page for playing a guitar through openDJ
- [x] 2.4 Deck as an instrument rack: 8 macro knobs, GATE / AMP / CAB / OCT row, PLAY and TUNE pages
- [x] 2.5 Rigs in the title (save, step, changed mark) and the RIGS / AMPS / CABS picker with folders
- [x] 2.6 LOOP page: loops A and B with layers, undo and redo, speed, reverse and half, free or bar length, start now, next bar or on the first note, click and count-in, capture and SAVE WAV

## 3. Session and Studio

- [x] 3.1 Amp and Cab as built-in devices on Session and Studio tracks (capture or impulse response picked from the device card, saved in the set, the same engine as the deck)

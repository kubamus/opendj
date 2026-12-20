# Proposal

Planned for: **v2.0** with openDJ Studio (add-opendj-studio). A user request after a review of a sample pack holding Adventure Kid Waveforms, issue #1514, 2026-12-08.

## Why

Ableton Live sets often use Live's Wavetable. openDJ Studio opens those tracks with Vital standing in, which only plays if Vital is installed and starts from Vital's first sound, not the set's. Studio has no wavetable instrument of its own. Adventure Kid Waveforms (AKWF) is a large CC0 library of single-cycle waves, so a built-in wavetable device with a good set of tables can ship with Studio (and openDJ Lite) without licence questions.

## What Changes

- **Wavetable device:** a built-in Studio instrument, listed as Wavetable with the other instruments. Two wavetable oscillators (wave, position, pitch, detune, gain), a sine sub (one or two octaves down), one filter (low-, high- or band-pass, cutoff, resonance, envelope amount), an ADSR, unison (1-8 voices, amount spreads detune and pan), volume, velocity and polyphony (up to 32 voices).
- **Tables:** 44 tables from AKWF's main `AKWF/` folder (the folders named after other products are left out), up to 16 waves each, grouped as Basics, Harmonics, Complex, Vowels, Retro and Instruments. `scripts/akwf_pack.py` packs them into `crates/studio-engine/data/akwf.bin` (~790 KB) with the CC0 licence beside it. Each wave is band-limited per octave when its table is first used, off the audio thread.
- **Live sets:** a set's Wavetable (`InstrumentVector`) opens on this device with its oscillators' on state, position, pitch and gain, the sub, the first filter, the amp envelope, unison and volume. Each oscillator's table is the AKWF table nearest its Live category and name. Vital no longer stands in.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `studio`: the Wavetable device

## Out of Scope

- Live's modulation matrix, LFOs and second/third envelopes; the second filter and filter routing; oscillator effects (FM, Classic, Modern); MPE.
- Loading Live's own wavetables or user wavetables from audio files.
- Writing the device back to a Live set on export.

## Impact

- `crates/studio-engine`: `wavetable.rs`, `akwf_tables.rs`, `data/akwf.bin`, `data/AKWF-LICENSE.md`; `devices.rs` (catalog, settings, device); `als.rs` (`InstrumentVector`).
- `crates/studio`: the panel shows the wave lists as knobs.
- `scripts/akwf_pack.py`.

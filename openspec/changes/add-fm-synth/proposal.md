# Proposal

Planned for: **v0.9.7 · More test releases before 1.0** (a user request after a review of custom firmwares for a small FM synth, issue #1257, 2026-12-01)

## Why

DX7-style FM sounds (electric pianos, bells, basses, brass) are a staple, but the only way to get them in openDJ today is installing a plugin such as Dexed, whose full operator editor is more than a DJ wants on a deck. It is also unavailable in builds without plugins (openDJ Lite, the iPad). `mi-plaits-dsp`, already a dependency for the Groove Box kits, contains Plaits 1.2's DX7-compatible 6-operator voice and three banks of 32 DX7-format patches, all MIT. That makes a built-in FM synth with a good factory set mostly glue.

## What Changes

- A built-in instrument, **openDJ FM**, listed with the instruments in the Jam tree. It runs in the plugin-host helper as a built-in format beside Pd, so presets, the plugin panel, deck presets and Studio treat it like any instrument plugin.
- 8 polyphonic voices of `mi_plaits_dsp::engine2::six_op_engine::FmVoice`, with oldest-voice stealing, velocity, pitch bend (±2 semitones), mod wheel to vibrato and the sustain pedal. Notes start on 32-frame sub-blocks.
- Eight macros on one page: Brightness, Envelope, Attack, Release, Vibrato, Spread, Tone, Velocity. No operator editor.
- The 96 factory patches as the synth's own presets, grouped by sound type, and DX7 .syx import (a 32-voice cartridge or a single voice) into the user's presets.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `instruments`: the built-in FM synth

## Out of Scope

- Editing operators, algorithms or envelopes one by one.
- MPE and microtuning.

## Difficulty

**Medium: two or three PRs.** Engine and format first, then presets and import, then any panel polish.

## Performance

About 6 operators per voice per sample while a voice sounds; idle voices cost nothing. Eight voices are well under a core's percent at 48 kHz.

# Proposal

Planned for: **v0.9.8**. Issue #1414, a user request (2026-12-06) after a review of open-source and commercial guitar amp and effects rigs.

## Why

Guitar is common in hybrid DJ sets. Today a guitar can only come in on an Aux strip with a third-party amp plugin on an effect slot: no tuner, no gate, no latency figure, and no tone without finding and installing a plugin. Neural amp captures (`.nam` files) have become the open standard for amp tone, with hundreds of thousands shared for free, and `nam-rs` (MIT, pure Rust, real-time safe) runs them without a plugin. The instrument deck already plays a hardware synth's sound from an audio input with scope, effects, level and its mixer channel; a guitar fits the same place.

## What Changes

- **Guitar source**: the instrument slot (`[Instrument1]`) plays a guitar instead of a plugin or a hardware synth, one at a time. Its sound comes from the `Instrument` input route (the interface input picked as for a hardware synth), summed to mono, then input drive, a noise gate, the Amp and Cab blocks and an output level, then out in stereo through the deck's scope, effects, level and mixer channel.
- **Amp block**: a `.nam` amp capture loaded from disk and run in-process with `nam-rs`. A capture made at another rate than the engine's is run at its own rate through a short cubic resampler both ways. Loading and building happen off the audio thread; the old model is handed back to be dropped off it.
- **Cab block**: a cabinet impulse response (WAV, FLAC, AIFF), resampled to the engine's rate once on load, cut to 200 ms and run by uniformly partitioned FFT convolution. Off by default when the capture says it already includes a cab.
- **Tuner**: the dry input's pitch (YIN on a 12 kHz copy, 40 Hz up), shown as note and cents; the guitar can be muted while tuning.
- **Latency readout**: about how long from string to ear (input and output buffers, the input queue and the resampler), so the player can pick a smaller buffer.
- **Deck**: the instrument deck shows the guitar's controls (drive, gate, amp, cab, level, tuner) after mockups.

## Out of scope

- An online capture browser inside the app (the in-app text never names other apps or services).
- LV2 hosting, bundling any third-party amp plugin. Amp plugins, open or closed, keep working on effect slots as today.
- A pedalboard deck in the Jam layout (pedal tiles, footswitches): a design talk later.
- Two guitars at once: needs `add-instrument-per-deck`.

## Capabilities

### Modified Capabilities

- `instruments`: the instrument deck can play a guitar from an audio input through a built-in amp, cab, gate and tuner.

## Impact

- Engine: `guitar.rs` (gate, Amp, Cab, tuner, resampler, controls); the Instrument input's render runs it for the guitar source.
- Dependencies: `nam-rs` (MIT).
- App: Jam list entry, the deck's guitar controls, loading captures and impulse responses.

# Proposal

Planned for: **v1.0 · Ready for any DJ switching over** (a user request, issue #1962, 2026-12-30)

## Why

On a turntable, PLAY switches the motor off and the record slows to a stop with its pitch falling; pressing it again brings the record up to speed. Some DJs use that brake as a transition or a drop. VirtualDJ offers it as two global settings (stop and start ramp time, 0 = instant) that apply to play and pause only, and Serato has a Braking section in DJ Preferences. openDJ only has the Brake effect in the FX bar, which needs an FX slot and a separate press.

## What Changes

- **Settings › Decks gets a "PLAY brake" row: Off, 0.5 s, 1 s or 2 s.** Off is the default. With a time set, PLAY on a playing deck slows it to a stop over that time, its pitch falling with the speed as a record's does, key lock or not.
- **A "PLAY spin-up" row: Off, 0.25 s, 0.5 s or 1 s.** Off is the default. With a time set, PLAY on a stopped deck brings it up to speed over that time.
- Only PLAY brakes and spins up. CUE, hot cues, a jump, loading a track and the track's end stop at once, and a CUE preview or hot cue starts at once, as today. CUE during a brake goes back to the cue point without moving it.
- A synced deck, or any deck while sync on PLAY is on, starts at full speed so it lands on the beat.
- Pressing PLAY while the deck is still slowing down picks the speed up from where it is. Scratching, the vinyl record, fast search or a held seek end a brake or spin-up at once.
- Two per-deck controls, `[ChannelN],brake_time` and `[ChannelN],spinup_time` in seconds (0 = instant), so mappings and scripts can set them per deck; the setting sets them on every deck.
- The user guide's deck page explains both rows.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `deck-transport`: PLAY may brake and spin up over a set time

## Out of Scope

- A brake curve (the speed falls in a straight line, as VirtualDJ's does).
- Per-deck times in Settings: mappings can set the controls per deck.
- Changing the Brake and Spinback effects in the FX bar.
- Controller mappings that bind the times to a knob.

## Difficulty

**Small: one PR.**
- Engine: the two controls, a ramp on the deck's speed while PLAY brakes or spins up, the time-stretcher bypassed while the ramp runs, and no stop fade while braking (the brake itself fades the sound out).
- App: two Settings rows, saved and applied to every deck at start.

## Performance

One multiply and a few comparisons per deck per audio buffer. Nothing per sample.

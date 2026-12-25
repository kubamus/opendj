# Proposal

Planned for: **v2.0** with openDJ Studio (add-opendj-studio). From a comparison with SoundCraft (an MIT/Apache Rust DAW), 2026-12-24: four pieces of DAW plumbing it has and Studio lacks. Nothing is copied or depended on; its files are a reference for behaviour and tests.

## Why

Studio is used live and for long edits, but a crash or power cut loses everything since the last save. Devices that look ahead or oversample (Limiter, Saturator, Cab, plug-ins) put their track late against the others, because the latency they report is not used (add-opendj-studio task 2.44). Recorded takes are moved back by one buffer only, so they land late by whatever the sound card adds. And plug-in problems are found one user report at a time, with no way to check a machine's plug-ins in one go.

## What Changes

- **Crash recovery:** while a set has unsaved changes, Studio keeps a recovery copy up to date in the background. After a crash, the next start offers to recover each set left behind or to discard it.
- **Delay compensation:** every track is delayed by the difference between its own device latency and the largest, so all tracks line up again. Returns, sidechains, racks' chains, automation, the metronome and exports follow. Tracks being monitored live skip the added delay.
- **Recording latency:** Studio reads the input and output latency the driver reports and places takes by it, shows both figures in Settings › Audio, and offers a per-device offset and a loopback Measure for interfaces that report wrongly. openDJ's Session deck and looper use the same figures.
- **Plug-in check:** `opendj plugins check` runs every scanned plug-in through load, play, save and reload, each step in its own helper with a time limit, and writes a table a tester can attach to a report.

## Capabilities

### Modified Capabilities

- `studio`: crash recovery, delay compensation, recording latency
- `effects`: plug-in check command

## Out of Scope

- Versioned backups or a history browser for sets (recovery keeps only the newest copy).
- Compensating hardware inserts, and ARA.
- Running the plug-in check in CI on third-party plug-ins (most need a licence); CI runs it on the repository's test plug-ins only.
- Clicking through plug-in windows; the check never opens an editor.

## Impact

- `crates/studio-engine`: a recovery module, delay lines in the engine's track mix, take placement.
- `crates/studio`: recovery prompt, Settings › Audio latency row, Measure.
- `crates/engine`: the reported-latency reading shared with the Session deck and looper.
- `crates/plugin-host`, `crates/mcp`: the check steps and the `opendj plugins check` command.
- Docs: Studio guide (recovery, latency), plug-in troubleshooting page.

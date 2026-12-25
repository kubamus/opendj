# Tasks

Steps marked (after Live export) wait for the open pull request that adds audio recording into slots, Arrangement Record and the compressor's sidechain.

## 1. Crash recovery

- [x] 1.1 Recovery module in `opendj-studio-engine`, handed its folder: layout, operating-system file lock, removal on save and on Don't Save; tests for a free lock, a held lock and a changed original
- [x] 1.2 Background writer in Studio driven by `controls.version()`, one write per 5 seconds at most; plug-ins' sounds in the copy are those of the last save or open
- [ ] 1.8 Plug-ins' sounds in the copy: fetched only after edits, on the recovery thread; dropouts measured while it runs under playback
- [x] 1.3 Start-up prompt: Recover or Discard per set, discarded copies kept 7 days; closing the window with unsaved changes asks first
- [ ] 1.4 An unsaved set's recordings go to its recovery folder and move on first save; a take cut off by a crash gets its WAV header repaired (after Live export)
- [ ] 1.5 Kill Studio mid-edit on macOS, Windows and Linux and recover; mid-recording too (after Live export)
- [ ] 1.6 Recovery copy for openDJ's Session deck
- [x] 1.7 User guide: what is recovered and where the copies live

## 2. Delay compensation (add-opendj-studio 2.44)

- [x] 2.1 The plug-in helper reports latency changes (CLAP, VST3, Audio Units) to the client (`Helper::latency()`; a plug-in that needs a restart to change keeps its figure until loaded again)
- [ ] 2.2 A track's latency: devices, plug-ins and racks (shorter rack chains delayed inside the rack); shown in the device bar
- [x] 2.3 Alignment delay per track before the mix (and the metronome), delay lines built off the audio thread, up to 2^14 frames; on in Studio's window only; test: a Limiter with lookahead on one of two identical tracks nulls against the other
- [ ] 2.4 Returns and sends, the cue bus, deck lanes and Ext outputs aligned; mixer lanes read late by the largest latency; tests: a send nulls, a drawn mute lands on its frame
- [x] 2.5 Monitored tracks and their sends skip the delay
- [ ] 2.6 Latency changes crossfade without clicks (device kit click test)
- [ ] 2.7 MIDI clock, Push lights, Link phase and the place of recorded audio takes moved to match (the metronome, the playhead and recorded notes already are); export, freeze and `--render` drop the leading frames
- [ ] 2.8 Sidechain keys aligned (after Live export)
- [ ] 2.9 Session deck: tracks aligned with each other; compare leaving the total against the decks with delaying the decks' monitor path, then build the pick
- [ ] 2.10 Bench in the device kit: cost per compensated track against the budget, no allocation
- [ ] 2.12 Lines up to 2^18 frames, handed over when a chain changes; a plug-in past the limit marked in its device bar
- [ ] 2.11 Listen on macOS: a set with Limiter, Saturator and a latent plug-in stays tight against the metronome

## 3. Recording latency

- [x] 3.1 Loopback tool: `opendj-studio --latency-check` plays a sweep through a cable and prints the measured round trip beside the reported latency, with the queue between Studio's two streams counted
- [x] 3.2 `ReportedLatency` in `opendj-engine` with a steady figure; tests with an uneven report sequence
- [ ] 3.3 Studio's callbacks feed it; takes and recorded notes placed by it in place of the one-buffer shift (after Live export)
- [ ] 3.4 Settings › Audio: In and Out figures and a per-device Offset
- [ ] 3.5 Measure: sweep out, cross-correlate the return, fill Offset
- [ ] 3.6 openDJ's Session deck inputs use the same figures
- [ ] 3.7 openDJ's looper uses the same figures
- [ ] 3.8 Loopback check on macOS, Windows (WASAPI and ASIO) and Linux: a recorded click lands within 1 ms of the grid
- [ ] 3.9 Run 3.1's tool on Core Audio, WASAPI, ASIO and PipeWire; design.md updated with the numbers, and report sequences it shows added to 3.2's tests (before 3.3)

## 4. Plug-in check

- [x] 4.1 The scan-list reader moves from `crates/studio` to `opendj-plugin-host`; `opendj-mcp` depends on it
- [x] 4.2 Check steps in `opendj-plugin-host`: load, play, save and reload, latency, every wait bounded
- [x] 4.3 `opendj plugins check` with `--only`, `--out`, `--timeout` and `--json`; `results.md` and `results.json`
- [x] 4.4 CI runs it on the repository's test plug-in
- [x] 4.5 Command line guide: how to run it and attach the table; the bug report template asks for it on plug-in reports
- [ ] 4.6 Run it on a Mac with real plug-ins and file what fails

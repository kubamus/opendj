# Tasks

## 1. Test app: a Session grid of MIDI clips

- [x] 1.1 `crates/studio` app: 4 tracks x 8 scenes of demo MIDI clips, clip, scene and stop buttons, transport, tempo
- [x] 1.2 Launches quantised to the bar (or beat, or immediately), sample-accurate in the audio callback, with tests
- [x] 1.3 Built-in sounds: a Groove Box kit for drums and a small polyphonic synth for bass, chords and lead
- [x] 1.4 Ableton Link: join the session, follow its tempo and phase, change the session's tempo
- [x] 1.5 Offline render and a timing and CPU check (`opendj-studio --check`)
- [ ] 1.6 Try it on macOS next to openDJ over Link
- [x] 1.7 Window laid out like a Session view: browser, thinner tracks with mixer strips (volume and meters work), returns A and B and Main, and a device row for the selected track (sends, returns, browser and effects are not connected yet)

## 2. Instruments and sets

- [x] 2.1 Plugin instruments on tracks through `opendj-plugin-host`
- [x] 2.2 Save and open a set
- [x] 2.3 Ableton Push 2 without Live: User mode, pads launch clips (Session) or play the selected instrument (Note), scene, stop and track buttons, transport, lights in track colours kept in time by MIDI clock, encoders on the instrument knobs or the mixer, and the screen over USB (`opendj-studio --push-preview`)
- [x] 2.4 Instrument knobs and pan work, shared by the window and Push
- [x] 2.5 Try Push 2 on hardware (macOS)
- [ ] 2.6 Novation Launchpad X in Programmer mode
- [x] 2.7 Push screen drawn with Slint's software renderer on the Push thread: knob arcs, track tabs with clip progress, page toasts, animated
- [ ] 2.8 Try the Slint-drawn Push screen on hardware (macOS)
- [x] 2.9 Steps pad mode on Push: stage clips (pitch, octave, velocity, gate, chance, lock amount) with parameter locks
- [ ] 2.10 Try Steps mode on hardware (macOS)
- [x] 2.11 Open an Ableton Live set (.als): tracks with colours, volume and pan, return names, MIDI clips, audio clips following their warp markers (key kept), device lists shown; Push pages tracks in banks of 8
- [ ] 2.12 Open a real Live set with its recordings on hardware (macOS)
- [x] 2.13 Push views (pads) and modes (encoders, screen buttons) apart; buttons report press, release and hold; held Session, Note or Scale only peek
- [x] 2.14 Scales mode on Push: 32 scales, root, five pad layouts, in key or chromatic; stage clips follow the key
- [ ] 2.15 Try Scales mode and peeking on hardware (macOS)
- [x] 2.16 Drum sequencer on Push (Note view on drum tracks): 32 steps, sound pads, clip pages and length, step length on the scene buttons, long notes, note velocity, length and chance on the encoders while steps are held
- [ ] 2.17 Try the drum sequencer on hardware (macOS)
- [x] 2.18 A chain of plug-in slots per track: a Live set's Audio Units and VST3s start in helpers with the sound the set saved, found by id or name; Vital plays in place of Wavetable; devices switch on and off and open their windows
- [ ] 2.19 Open the set with its plug-ins on macOS
- [x] 2.20 Audio inputs per track: Audio From with channel, Monitor In/Auto/Off, Audio To
- [x] 2.21 MIDI From and To per MIDI track, with channel
- [ ] 2.22 Play the set's live inputs and keyboards through their tracks on macOS
- [x] 2.23 Settings with an Audio page: output and input devices, sample rate and buffer, starting from openDJ's audio settings; devices change without closing the set
- [x] 2.24 Drum Racks play their own samples (Live's Core Library or the set's), with each pad's volume, pan, tuning and choke; Push's drum pads follow the rack
- [x] 2.25 The studio's own Utility, EQ Eight and Compressor, with the set's settings, in each track's chain with the plug-ins
- [x] 2.26 The studio's own Echo, Delay, Reverb, Gate and Overdrive with the set's settings; approximations of Hybrid Reverb and Roar
- [ ] 2.27 Hear the set's 808 and 606 kits and its EQ, Utility, Compressor, Delay, Echo, reverbs, Overdrive and Roar on macOS
- [x] 2.28 Panels for the studio's own devices: their settings as knobs and switches, editable while playing; EQ Eight's curve with draggable bands; filter curves for Delay, Overdrive and the reverbs
- [x] 2.29 Hybrid Reverb's convolution: the set's room from Live's app, blended with the plate in its routing
- [x] 2.30 Chord and Scale MIDI effects, and a Wavetable instrument read from the set (add-studio-wavetable)
- [x] 2.31 External Instrument: a MIDI track's notes out to a hardware synth and its sound back from an input, sent early by the hardware's latency, read from the set
- [x] 2.32 Plug-ins' MIDI out passed back from the helper (CLAP and VST3), to a track's MIDI To
- [ ] 2.34 MIDI out from Audio Units and Pd patches
- [ ] 2.33 Play a hardware synth through an External Instrument on macOS
- [x] 2.35 Devices dragged from the browser onto a track or a place in its device bar, moved along the chain or to another track, copied with Option, removed with ×; effects stay after the instrument and an instrument replaces the track's; edits fade so they don't click (design.md, Device chains)
- [x] 2.36 Built-in synths and plug-ins dragged from the browser; dropping on empty space makes a track (a MIDI track for an instrument, a MIDI effect or a sample, named after it; an audio track for an audio effect); the whole track column takes a drop, and an instrument dropped on an audio track gets a MIDI track beside it
- [x] 2.37 Audio Effect and Instrument Racks: branches, zones and macros, read from the set (design.md, Racks)
- [ ] 2.38 Drag, reorder and copy devices on macOS
- [x] 2.39 Device kit: knobs that glide, LFO, envelope follower and 4x oversampling shared by devices; every device checked for no allocation, no runaway, silent tails, a clean bypass and no clicks, and benched against a budget (design.md, Devices)
- [x] 2.40 Limiter, Auto Filter (FunDSP filters) and Saturator (4x oversampled), read from the set
- [x] 2.41 MIDI effects: Arpeggiator, Chord, Scale, Note Length, Velocity, Random, Pitch, Note Echo, in the chain before the instrument, on clip notes and live keys (their own clock runs while stopped), read from the set
- [x] 2.42 Simpler: a sample played across the keys (Classic and One-Shot, loop, envelope, filter), from the browser's Samples or read from the set
- [ ] 2.43 Modulators (LFO, envelope, envelope follower) that drive any knob of any device, as in Bitwig
- [ ] 2.44 Delay compensation for devices that look ahead or oversample (Limiter, Saturator), so tracks stay in time
- [x] 2.45 One analog-style synth with Bass, Pad and Lead as its presets (Drift: two oscillators, noise, two filters, two envelopes, LFO, three modulation slots, Poly/Mono/Stereo/Unison), with a set's Drift opened on it
- [ ] 2.46 Hear Limiter, Auto Filter, Saturator, the MIDI effects and Simpler on macOS
- [x] 2.47 Drum Rack on the rack engine: each pad a Simpler with its own chain, choke groups; samples dropped on its pads
- [x] 2.48 Racks in the window: open a chain beside its rack, drag devices into a chain (and move them, take them out), new chains by dropping on the chain list, map knobs inside to a macro (Map)
- [x] 2.49 MIDI effects inside rack chains: they lead their chain, before its instrument, and follow the song's beat
- [x] 2.50 Plug-ins inside rack chains: each in its own helper, joining its place once it's up
- [x] 2.51 Plug-ins in the browser (openDJ's scanned list), to drag onto tracks and into chains
- [x] 2.52 Racks, next: Live's macro mappings, macros on Push's encoders, macro ranges, keeping plug-ins running through a rack edit
- [x] 2.53 Track activators and solos (window and Push); Push's Mute, Solo, Metronome, Tap Tempo, New, Duplicate and Double Loop
- [x] 2.54 Push's Record, Fixed Length and Undo (on recording into slots and the set's undo)
- [ ] 2.55 Push's Automate, once clips carry knob automation
- [x] 2.56 Compressor sidechain (any track drives it; sidechain sources play first in each block, so no added latency) and Glue Compressor (stepped ratio, attack and release with Auto, Range, Soft Clip), read from the set
- [x] 2.57 Chorus-Ensemble, Phaser-Flanger and Redux on openDJ's Chorus, Phaser, Flanger and Bitcrusher; Auto Pan and Beat Repeat on the song's beat; read from the set
- [x] 2.58 FM: openDJ FM (six operators, the DX7's 32 algorithms, 96 factory sounds, eight macros) as a built-in instrument, and Live's Operator opened on it (oscillators, envelopes, tuning, feedback and algorithm carried over)
- [ ] 2.59 Hear the sidechain, Glue Compressor, the effects above, FM and opened Operator sets on macOS
- [x] 2.60 MIDI Effect Racks (the fourth rack, beside Audio Effect, Instrument and Drum): chains of MIDI effects side by side, their notes merged, eight macros, read from the set; a ready-made Scale · Chord · Arp rack in the browser
- [ ] 2.61 Hear Drift and its presets on macOS
- [x] 2.62 Sampler: Simpler's engine with zones (each sample with its own root, keys, velocities, span, loop, level, pan and tune), Round Robin in turn or at random, samples dropped on it added as zones on the key their name names, and Live's Sampler opened on it
- [ ] 2.63 Hear a multi-sampled instrument and a round-robin kit opened from Live sets on macOS
- [x] 2.64 Drums: DS drum synths (Kick, Snare, Clap, HH, Cymbal, Tom, FM, Clang, Sub) and a Drum Sampler (one-shot sample with a playback effect) in the browser; Live's Impulse opens as a Drum Rack of eight one-shot pads, its Drum Sampler and DS devices on ours
- [ ] 2.65 Hear the drum synths and Drum Sampler on macOS, and open a real set with a Drum Sampler and DS devices (their names in the set are guessed)
- [x] 2.66 Analog: two chains of oscillator (sine, saw, rectangle, noise; sub, pulse width, pitch envelope), filter (nine types, envelope, key and LFO) and amp (envelope, pan), an LFO per chain, noise, filters in series or parallel, glide, unison and vibrato; Analog, Bass, Brass and Pad in the browser and Live's Analog opened on it
- [ ] 2.67 Hear Analog on macOS and open a real set with Analog (its value curves are guessed)

## 3. Clip editing

- [ ] 3.1 New and duplicate clips, clip length
- [ ] 3.2 Piano roll
- [x] 3.3 Record MIDI into a slot
- [x] 3.4 The Session grid grows: up to 128 scenes and 32 tracks, rows scroll by whole rows; scenes inserted, duplicated, deleted, renamed and coloured (playing clips move with their row; every edit undoes), named and coloured scenes read from Live sets and saved with the set; tracks inserted, duplicated, deleted, renamed and coloured from the track header
- [x] 3.5 Clips edited with the mouse: right-click menu (cut, copy, paste, duplicate, delete, rename, colour, double loop, insert scene), the same keys (⌘C/X/V/D/I, Delete), a clip dragged to another slot (Option copies), clip colours read from Live sets
- [x] 3.6 Clip launch settings in the clip panel's Launch tab: Trigger, Gate, Toggle and Repeat modes (Gate and Repeat stop when the button or Push pad is let go), the clip's own launch quantization, legato, and follow actions (after loops or bars, actions A and B by chance: stop, play again, previous, next, first, last, any, other, jump), read from Live sets
- [ ] 3.7 On macOS: grow and edit a set's scenes, tracks and clips, play Gate, Repeat and follow-action clips from the mouse and Push, and open a Live set that uses them (its follow-action numbering is read as Live 11's)

## 4. Audio clips

- [ ] 4.1 Audio clips warped to the tempo from beatgrids
- [ ] 4.2 Drag from openDJ's library; stems to tracks
- [x] 4.3 Record an audio track's input into an empty Session slot: from the launch point to Fixed Length or the stop, written as a WAV to a Recorded folder beside the set, warped to the song's tempo; Auto monitoring keeps listening while it records
- [ ] 4.4 Record into an audio slot on macOS with a real input, and check the recording lands on the beat
- [x] 4.5 The sample editor, an audio clip's Clip View laid out as Live's: double-click (or Tab) opens it in the bottom panel; Start, End, Loop, Position and Length as bars.beats.sixteenths boxes to drag; the file's BPM with ÷2 and ×2, Gain and Pitch (semitones and cents); the waveform under a bar ruler with the loop brace and the start marker to drag (snapped to a grid that follows the zoom, Alt for free), scroll and zoom; a clip with its loop off plays once; the start marker, loop switch and pitch read from and written to Live sets
- [ ] 4.6 In the sample editor: the Warp switch, warp markers to move, Reverse, and a clip with its loop off stopping its slot at its end
- [x] 4.7 The sample editor in openDJ's Session deck (`add-session-view` 2.14), on one view model shared by both apps (`opendj_studio_engine::sample_view`)

## 5. Shared transport

- [ ] 5.1 Link, MIDI clock and transport split out of `opendj-engine` into a crate both apps use
- [x] 5.2 The Studio engine in its own crate with no sound card or UI (`opendj-studio-engine`), able to follow a leader's beat and tempo
- [ ] 5.3 openDJ's Session deck: a Studio set on a fifth deck (its own mixer channel, labelled Session), on its own real-time thread a block ahead, following openDJ's master tempo
- [ ] 5.4 Recording MIDI and audio (a deck or the master) into clips, and capturing the last bars, from the Session deck

## 6. Arrangement

Recorded DJ sets open here in place of openDJ's Mixed Set Editor, and export to Live from here (add-set-view's and add-ableton-set-export's open steps moved in, 2026-11-29). Plan: design.md, Arrangement.

- [x] 6.1 Arrangement engine: clips placed in song time on each track (MIDI, and audio with warp markers, gain and fades), automation lanes for mixer and device settings, a tempo lane, locators and a loop brace, all in the set file; tracks follow the Session or the Arrangement; long audio streamed from disk
- [x] 6.2 Arrangement view: ruler in bars and time, locators, an overview of the whole set, tracks with clips and folding lanes; move, trim, slip, split, fade, ripple delete, snap to beat and phrase; Session and Arrangement switch with Back to Arrangement; every edit undoes
- [x] 6.3 DJ Mixer device: openDJ's gain, 3-band EQ or isolator, filter and channel fader with openDJ's DSP, so a rebuilt set sounds like the recording
- [x] 6.4 Open a recording (from openDJ's Recordings and History sets): a track per deck with a DJ Mixer, clips from the original files cut at jumps, loops as looped clips, the log's lanes as automation (crossfader folded into each track's volume through its curve), FX on and off, the recording on a muted Reference track, a locator per track, scratches as clips of the recording (Keep) or left out (Bypass); a recording without a log opens as the mix on one track with locators from its cue sheet
- [x] 6.5 The Mixed Set Editor removed from openDJ: Recordings and History sets get Open in Studio; pair mixes are still saved from a recording's transitions
- [x] 6.6 Mixed-set tools: a Tracklist tab beside the Browser with a Collection pane (drag a track between rows to add it, onto a row or clip to swap it, rows to reorder), Check my mix panel (a click jumps there), a transition as one object (both clips, fades and moves) with the Automix styles as presets, the as-played version kept in a take lane, loudness target and chapters (Mixcloud, YouTube, .cue) from locators on export
- [ ] 6.7 Export to Ableton Live: an .als writer for the Live 11.0 schema from the arrangement (audio and MIDI tracks, warped and looped clips, tempo, locators, volume and pan automation, the DJ Mixer as EQ Three and Auto Filter); golden-file test; opens in Live 11 and Live 12
- [x] 6.8 A History set, playlist or crate opens as an arrangement: tracks alternating on two tracks, warped, overlapping by a chosen number of bars, a locator each
- [ ] 6.9 Closer rebuilds: control changes stamped with their audio frame, plug-in settings and instrument notes in the log, Mic and Aux to their own files, the deck's place every block during a scratch; a rebuilt unedited set nulls against its recording
- [x] 6.10 Recording the Session into the Arrangement
- [ ] 6.11 User guide page: opening and editing a recorded set, exporting it
- [x] 6.12 Export DAWproject (File › Export DAWproject… and `--export-dawproject`): tracks, returns and main with volume, pan, mute, solo and sends; note and warped audio clips with loops, offsets and fades; volume and pan lanes, the tempo lane and locators; plug-ins by id; the audio packed inside; what the format can't hold listed after the export
- [x] 6.13 Freeze a track: its Arrangement rendered with its devices and plug-ins to a file in the set's folder, the track then plays that file and its plug-ins unload; unfreeze brings the track back as it was; a frozen track's clips and devices can't be edited until it is unfrozen
- [x] 6.14 Take lanes and comping: take lanes under a track (the comp kept as a take with + Take, and the as-played version of a rebuilt set); a drag across a take picks that part, a click picks its clip, the parts join with short crossfades and the track plays the comp; takes save with the set and every pick undoes
- [ ] 6.15 Arrangement Record keeps each pass over bars that already hold a recording as a new take instead of replacing it

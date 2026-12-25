# openDJ Studio: design notes

## Device chains

A track's devices run left to right, and moving one changes the sound: a
synth into Delay then Reverb smears the repeats; Reverb then Delay repeats
the reverb's tail.

- **Zones, as in Live.** A chain is MIDI effects, then the instrument, then
  audio effects. A device dropped anywhere snaps into its zone: an effect
  never lands before the instrument. A track plays one instrument; dropping
  another replaces it. Audio tracks take no instrument.
- **Places, not ids.** The audio thread keeps each device's place in the
  chain (`PluginSlot::device`). `Insert`, `Remove`, `Move` and `Transfer`
  (to another track) renumber the devices after the change. Devices not
  playing yet (a plug-in still starting) still hold their place, so a
  plug-in that comes up later is attached where its device is by then.
- **One order everywhere.** `Controls` keeps the chains; every edit changes
  the list and sends its command while the list is locked, so the audio
  thread sees edits in the order they were made. `Plugins` keeps each
  helper's place in step, under its own lock taken first.
- **No clicks.** An edit waits for the end of the block: its tracks fade out
  over the last 128 frames, the edit lands between blocks, and they fade
  back in over the next 128. Removed devices go back to the UI thread to be
  dropped (`Trash::Device`), so the audio thread never frees.
- **Copies.** Option-drag copies a device with its settings now. A copied
  plug-in starts a new helper from the sound the set saved it with (its
  own state can't yet be read back from the helper).

## Devices

Where each device lives, and the bar it has to clear.

- **Native, Pure Data or plug-in.** Devices on most tracks, MIDI effects,
  racks, modulators, the sampler and our synths are native Rust. Pure Data
  holds experimental and community devices. Large synths (Surge XT, Vital,
  Dexed) stay plug-ins, out of process.
- **Order.** The kit, then Limiter, Auto Filter and Saturator, then the MIDI
  effects, then Simpler and Drum Rack. Bass, Pad and Lead become presets of
  one analog-style synth.
- **Modulation, as in Bitwig.** A modulator (LFO, envelope, follower) can
  drive any knob of any device. A modulated knob moves its target; the
  knob's glide (`kit::Smooth`) does the smoothing, so modulation never
  clicks.
- **FunDSP as a toolbox.** Devices use FunDSP's parts inside our own device
  code (Auto Filter's state-variable and ladder filters), not its graph as
  the engine. Dynamics, EQ and the sampler stay hand-written.
- **The bar.** `quality.rs` runs every device in the catalog through the
  same checks: no allocation while it plays or its knobs turn, no runaway
  at its extremes, a tail that dies to true zero with denormals flushed, no
  change at neutral settings, and no click when a gliding knob jumps. The
  bench (`device_bench`) holds each device to a cost per frame.
- **Oversampling.** Devices that bend the sound run their curve at 4x
  through two linear-phase half-band stages (65 taps each, polyphase):
  more than 70 dB less aliasing than without for the rounded curves, at
  1 ms of latency. Lookahead and oversampling report their latency; delay
  compensation across tracks is still to come.
- **Instruments in the chain.** A built-in instrument (Simpler first) takes
  the instrument's place, as a plug-in instrument does: the track's notes
  reach it with their frame offsets and the built-in sound stays quiet.
  Simpler reads its sample with 4-point Hermite interpolation; a stolen
  voice fades out over 3 ms in a spare voice, and a trimmed end fades over
  2 ms, so neither clicks. Instruments pass their own checks (no
  allocation while chords play and steal, finite at the extremes, silent
  after all-notes-off, no clicks on steal or end) and `instrument_bench`
  (Simpler: about 160 ns per frame with eight notes and the filter on).
- **Sidechain.** A Compressor (or Glue Compressor) can listen to another
  track: each block the engine plays the tracks that key a sidechain
  first, keeps their sound, and hands it to the compressor as its level
  source, so ducking adds no latency. A loop of sidechains falls back to
  track order.
- **openDJ's effects as devices.** Chorus-Ensemble, Phaser-Flanger and
  Redux run openDJ's deck effects (`SoloEffect`) with their knobs and a
  Dry/Wet; Live sets open them with their Dry/Wet and mode, the other
  knobs starting where openDJ's do. Auto Pan and Beat Repeat are the
  studio's own and follow the song's beat (`Device::at_beat`); stopped,
  Beat Repeat doesn't catch.
- **FM.** openDJ FM, the synth decks play, runs in the engine as a
  built-in instrument (it is our own code, so no helper). A Live
  Operator opens on it: its four oscillators go on four of the six
  operators, in the DX7 algorithm wired like Operator's (found by search
  over the 32), with the other two silent; coarse and fine tuning, fixed
  frequency, level, envelope times and levels, velocity and the strongest
  feedback carry over. Operator's other waveforms, filter and LFO don't:
  the DX7 has sine operators only.
- **Drift.** Our own analog-style synth in the shape of Live's Drift
  (`drift.rs`): two oscillators (seven waves, the first with a Shape
  knob and its own modulation), noise, a resonant low-pass and a
  high-pass, two envelopes (the second can cycle), an LFO, three
  modulation slots, Poly, Mono (glide), Stereo and Unison voices, and a
  Drift knob that lets each voice wander. The browser holds it plain and
  as Bass, Pad and Lead. A set's Drift opens on it by the names Live 12
  saves (checked on a real set: times in seconds, gains linear, waves in
  Live's own order). Left behind: filter type II, the filter's
  per-oscillator switches, the LFO's own modulation, synced and ratio
  rates, the cycling envelope's tilt and hold, and Live's second pitch
  modulation (the stronger one is kept).
- **Sampler.** Simpler's engine with zones: each zone a sample with its
  root, key and velocity range, span, loop, level, pan and tune. A note
  plays every zone it falls in, or with Round Robin one of them, in turn
  (each key keeps its own turn) or at random. A sample dropped on a
  Sampler becomes a zone on the key its file name names ("Piano C3",
  "F#1"), else on the root, and the zones' keys spread halfway to the
  next root. A set's Sampler opens with a zone for each sample part;
  parts on the same keys and velocities that split Live's selector were
  the usual way to take turns, so they play in turn.
- **Drums.** The drum synths (`drum_synth.rs`) are our own small models
  in the shape of Live's DS devices, all with the same knobs (Tune,
  Decay, Tone, Snap, Drive, Env); they play at their own pitch on any
  key, to their end. A set's DS device (a Max for Live instrument named
  "DS Kick" …) opens on them, its knobs matched by name and by where each
  sits in its own range. The Drum Sampler (`drum_sampler.rs`) plays one
  hit with start, length, an attack-hold-decay envelope, a filter and one
  playback effect (Loop, Pitch Env, Punch, 8-Bit, FM, Ring Mod, Sub Osc,
  Noise; Live's Stretch has no match yet); Live's Drum Sampler (saved as
  `DrumCell`) opens on it by guessed names. Impulse opens as a Drum Rack:
  its eight slots become one-shot Simpler pads on C3 to C4's white keys,
  with a Saturator where its saturation is on.
- **Analog.** `analog.rs` is our own two-chain synth in the shape of
  Live's Analog: each chain an oscillator, a filter and an amp with their
  own envelopes and an LFO, plus noise that feeds either filter. Filters
  are state-variable; 24 dB types run a second, plain stage so they ring
  no louder than 12 dB ones. Pitch, LFOs, cutoffs and the filter
  envelopes step every 16 frames. A set's Analog (saved as `UltraAnalog`)
  opens on it by Live's parameter names; Live keeps most values as 0..1
  positions, and the curves onto times, cutoffs and levels are guesses
  until checked on a real set.
- **Samples.** The browser's Samples list holds the audio files in the
  set's folder, `~/Music/openDJ/Samples` and a Live User Library's
  Samples. Dropping one on a MIDI track
  plays it on a Simpler named after it; a track that has a Simpler keeps
  its settings and swaps the sample.

## Racks

A rack is a device in the chain that holds several chains side by side
(`rack.rs`).

- **Built so far.** Audio Effect, Instrument and Drum Racks run built-in
  devices in up to 128 chains, each with volume, pan, on, solo and (for
  instruments) key and velocity zones; a note-off follows its note-on to
  the chains that took it. Eight macros turn settings inside, each between
  a low and a high value; a setting inside has an index of its own
  (`rack::inner`), so `DeviceParam` reaches it. A Drum Rack's pad takes
  one note and plays it as its own note (C3), and a pad in a choke group
  stops the others with all-sound-off, which Simpler fades over 3 ms.
  Chains render in 512-frame chunks into their own buffers.
- **In the window.** The chains (on, solo) or a Drum Rack's 16 pads (they
  play on click and take a sample dropped on them) sit beside the macros.
  A click on a chain (or a pad) opens it:
  its devices show beside the rack in a frame, with a place at the end to
  drop more. Devices dragged in from the browser, from the track's chain or
  from another chain land where they're let go; a device dropped on the
  chain list makes a new chain; one dragged out goes onto the track. An
  instrument takes its chain's first place; an Audio Effect Rack takes no
  instrument. Map (on the rack's title) then a macro, then knobs inside:
  each click maps that setting over its whole range or unmaps it; a
  setting follows one macro, and its knob shows the macro's number. Each
  edit swaps the rack for the edited one, with a short fade.
- **MIDI effects in chains.** In an instrument or drum rack a chain can
  hold MIDI effects; they always lead it, before its instrument, as on a
  track. Each chain turns its notes into beats (the song's, from the
  transport), runs them through its effects in order and back into frames,
  so an Arpeggiator inside steps on the song's grid. Switching one off
  ends the notes it held.
- **Plug-ins in chains.** A plug-in inside a chain runs in its own
  helper, as on a track. Its place waits in the rack (an effect passes
  the sound, an instrument is quiet) until the helper is up and joins it;
  the rack runs it chunk by chunk with the song's transport and what is
  left of the block's time. Racks never load plug-ins in the studio's own
  process. A rack edit rebuilds the rack, but its running plug-ins keep
  going: each plug-in in the new rack takes over the first one of the same
  plug-in in the old rack, wherever its chain or place moved to, and the
  audio thread hands its slot across as the rack swaps (no allocation
  there). Only plug-ins that were added start a helper, and only those
  that were taken out stop.
- **Plug-ins in the browser.** The browser's Plug-ins list is what
  openDJ's scan found (Settings › Plugins keeps it in `audio-plugins.json`),
  instruments then effects, each with its format and maker. The studio
  never scans itself. A plug-in dragged onto a track or into a chain starts
  in its own helper, from the file and id the scan recorded.
- **Not yet.** Racks inside racks, Live's macro mappings, macros on Push, a range per mapping.
- **Kinds.** An *Audio Effect Rack* sits with the audio effects: its input
  goes to every branch and the branches are summed. An *Instrument Rack*
  sits in the instrument place: each branch has its own MIDI effects,
  instrument and audio effects, with a key range and a velocity range for
  splits and layers. A *MIDI Effect Rack* comes later. A Live set's Drum
  Rack plays on the rack engine (one Simpler per pad, sharing the kit's
  decoded samples); `KitPlayer` still plays the built-in kits.
- **Branches.** Each branch has volume, pan, on and solo. Branches render
  into their own preallocated buffers (`MAX_BLOCK` frames each), so a rack
  adds no allocation on the audio thread. Up to 16 branches.
- **Macros.** Eight knobs on the rack, each turning any settings inside it
  between a low and a high value. Push's encoders show the macros when the
  rack is selected.
- **Addressing.** Commands name a device by a path: its track, then
  (rack place, branch) pairs, then its place. Racks nest up to three deep.
  `Insert`, `Remove`, `Move` and `Transfer` take paths, so devices drag into
  and out of branches the way they do along a chain.
- **In the window.** A rack shows its macros, with a branch list on its
  left. Selecting a branch opens its devices in the device bar, after the
  rack. Dropping on the branch list makes a new branch; dropping into the
  branch's devices puts the device there.
- **Live sets.** `AudioEffectGroupDevice`, `InstrumentGroupDevice` and
  `DrumGroupDevice` are read with their branches, zones and macros
  (`MacroControls.N`, `MacroDisplayNames.N`).
- **Order.** Audio Effect Rack with branches and macros first, then
  Instrument Rack with zones, then reading Live's racks, then Drum Rack on
  the rack engine.

## Sets

The studio saves its own set file, `.odset`: JSON, so a set can be read
and compared as text. It holds the tracks with their clips (notes, stage
clips, audio clips' files and warp markers), each track's devices as they
are now (built-in settings, racks with their chains and macros, plug-ins
with the sound they have when saved, as base64), I/O, mixer (volume, pan,
sends), the built-in sound's knobs, and the tempo, key, Main fader and
returns. Samples, recordings and reverb rooms stay where they are: the file
names them and they load again on open. A `format` number guards against a
file from a newer studio, which is refused rather than half read.

File › Open… takes one of these or a Live set, and Save on a Live set (or
the demo) asks for a name, so a Live set is never written over. Opening a
set restarts the studio with it, so the sound card, Push and plug-ins start
clean; with unsaved changes it asks first. Changes are told apart by
comparing the set's text with the text last saved or opened.

### Macro mappings and Push

A Live set's macro mappings come in with it: Live marks a setting a macro
turns with a `KeyMidi` on channel 16 whose controller is the macro, and
keeps the range on it (`MidiControllerRange`, in the setting's units).
Which of our settings it is shows by reading the device again with that
setting moved, which also gives the range's ends in our units. In map mode
the rack shows what the picked macro turns, each with Min and Max knobs;
a range edit is a setting of the rack (`rack::range`), so it reaches the
audio thread without rebuilding the rack.

On Push, Device mode works as in Live: the buttons under the screen pick
the track's sound or a device on it, the encoders turn eight settings at a
time (pages over the screen, or Page left and right). A rack's first page
is its macros, and the buttons over the screen go into its chains; the
first button under the screen comes back out. Stop Clip held with a
track's button stops that track, on its own the selected one, with Shift
all of them; Mute and Solo work the same way, and while one is held the
buttons under the screen show the tracks' state.

The other buttons Live gives Push, as far as the studio has what they
drive: Metronome (a click on each beat while the song plays, higher on the
bar, mixed after the tracks), Tap Tempo (the last few taps, a two-second
pause starts again), New (the next empty slot on the selected track),
Duplicate (the selected clip to the next empty slot; held, clip then
slots) and Double Loop (a note clip's loop and its notes twice over).
Automate waits for clips to carry knob automation; Convert has nothing to
convert to yet.

### Recording and undo

Record works on a slot as in Live's Session view. On an empty slot of a
note track the clip starts at the next launch point (the song starts on
bar 1 if it was stopped) and grows while it records; notes played on the
track before then aren't kept. Pressing Record again stops it: the clip
takes the bars recorded (at least one) and loops on, playing what was
recorded. With Fixed Length on (1 to 128 bars) recording stops by itself
at that length. On a note clip, Record overdubs: notes played land where
the clip is as it loops. Recording happens on the UI side from the notes
the track gets (from Push, the window or a MIDI input), timed by the beat
the audio thread last reported, so a note lands within a block of where it
was played. Stopping the clip or the song stops recording.

The set keeps undo steps (64) of its clips, mute and solo: each step is
the set as it was before an edit. Edits to the same clip, or to the mixer,
less than 1.2 s apart are one step, so drawing notes or a recording undoes
in one go. Device chain edits aren't in it yet. Ctrl/⌘+Z undoes (Shift
redoes) when the piano roll isn't open (it keeps its own), as do Undo and
Shift + Undo on Push.

On an empty slot of an audio track Record takes the track's input: the
audio thread gets a ring with the record's start beat and copies the
track's input channels into it from that beat on; the UI side drains it
every tick. When recording stops the clip takes whole bars (or Fixed
Length), the take is written as a 32-bit float WAV to a Recorded folder
beside the set (openDJ Studio's own folder for an unsaved set), and the
clip plays it warped from two markers at the song's tempo. While a slot
records, Auto monitoring still lets the input through.

### Growing the grid and launching clips

A set has as many scenes as it needs (up to 128; new sets start with 8)
and up to 32 tracks; the grid scrolls by whole rows. Scenes have a name
and a colour, saved with the set and read from a Live set's scenes. A
scene put in or taken out shifts every row below it, so the audio thread
gets the edit as its own command: it moves the playing and pending clips
with their rows (a clip whose scene was taken out stops at the next launch
point) before swapping in the new program. Undo replays the inverse.

Each clip carries Live's launch settings: Trigger, Gate (plays while
held), Toggle (a second press stops it) and Repeat (starts again on each
launch point while held); its own launch quantization (None to 8 bars,
straight and triplet) or the set's; legato, where a clip that takes over
starts from the place of the one it replaces; and a follow action: after
some loops of the clip or a number of bars, action A or B by chance (stop,
play again, previous, next, first, last, any, other, jump to a scene).
The audio thread runs follow actions on the exact beat, not the launch
grid, and only on clips in the Session (not the Arrangement).

Tracks have an activator and a solo, saved in the set and read from a
Live set's mixer. While any track is soloed only soloed ones sound; the
audio thread gets the tracks that sound as one mask and fades each track
over 128 frames when it changes.

## Arrangement

Recorded DJ sets move here from openDJ's Mixed Set Editor: editing a set
after playing it is production work. Research and decisions:
https://claude.ai/artifact/APBnGUCygEqYYnbLzvmDbY

- **Model.** Each track gets an arrangement list beside its Session slots:
  clips with a start in beats, a length and an offset into their source
  (MIDI notes, or audio with warp markers, gain and fades). Automation
  lanes name a target (mixer volume or pan, any device setting) and hold
  (beat, value, curve) points. The set holds a tempo lane, locators and a
  loop brace. Like Live, a track plays its Session clip or the Arrangement.
- **Engine.** A timeline player per track finds the clips under the
  playhead each block and plays them through the existing audio clip
  player and note scheduler. Automation goes through the same setting
  paths knobs use, smoothed across the block. Long audio streams from a
  read-ahead thread, a few seconds per clip, so only clips near the
  playhead are decoded.
- **How it plays (built).** The audio thread plays a track's Arrangement
  clip `k` as if it were scene `ARRANGED + k` launched on the beat its
  clip beat 0 falls on, so notes, stage locks, audio warping and clip
  switches reuse the Session's code. Each block, a track on the
  Arrangement looks up the clip under the playhead and queues a switch
  where it ends or the next one starts. A clip placed once plays its
  content from its first beat; a looped one plays its loop round. A clip
  placed over another cuts the earlier one short. A jump (locate or the
  loop brace) restarts the clips under the new place; the brace splits a
  block so the loop lands on its frame. The tempo lane sets the own
  clock's tempo each block (with Link or a leader their tempo wins). A
  track's fader now glides across each block, so automation and fader
  moves don't step. Stopping goes back to where play started.
- **Streaming (built).** An Arrangement audio clip whose file is over a
  minute plays from disk (`stream.rs`): the file is cut into chunks of
  65,536 frames and eight buffers per file hold the chunk under the
  playhead, one behind, four ahead and two where the clip comes in. A
  loader thread decodes the nearest missing chunk across all files,
  reading on without seeking while playback runs forward. Buffers are
  atomics and a read checks its buffer still holds its chunk, so the
  audio thread never waits; a chunk not loaded yet (just after a jump)
  plays as silence. About 4 MB a file instead of the whole decode.
- **The view (built).** The top bar holds the browser switch, Link,
  tempo, Tap, 4/4, Click, launch quantize and the key on the left, the
  transport and song time in the middle, the set, CPU and the Session /
  Arrangement switch on the right. The Arrangement shows an overview of
  the whole song (the view's box in it; click or drag to go there), the
  ruler (bars, the time under them; click to locate), locators (◀ ▶ step,
  + Add at the song position, right-click removes), then a row per track
  with the track headers on the right as in Live: activator, solo, arm,
  volume, and a fold arrow for its lanes. A lane shows only when its
  value changes. The app lays out only what is in view and draws the
  waveforms (from a background overview, 100 peaks a second), notes and
  lane curves at screen resolution, so a two-hour set stays light.
  Dragging a clip moves it (its lane points go with it), its edges trim,
  Alt or Cmd-drag slips its content, the dots at its top corners set the
  fades; all snap to the grid picked (Off, 1/16, 1/4, 1 Bar, 8 Bars).
  Delete removes a clip, Shift+Delete also takes its time out of the
  whole song (a song in the tracklist comes out of it instead, the songs
  after it laid out again); Cmd+E splits the selected clip (or every clip) at the song
  position. Each edit is one undo step, locators included. The view
  follows the song while it plays; a track playing a Session clip greys
  its clips and Back to Arrangement shows.
- **Tracklist (built).** A Tracklist tab beside the Browser: a row per
  song (cover, title and artist, when it comes in and its length, BPM,
  key), a click selects its clip and jumps there. A song is every audio
  clip on a track other than the Reference, in the order they come in.
  Under it a Collection pane, styled like openDJ's Sidelist, reads
  openDJ's library on a thread of its own, with filter chips: BPM (within
  3 of the selected song, else the last), Key (keys that mix with it,
  by openDJ's mixing rule) and Genre. Songs are dragged in: between rows
  adds one, onto a row or a clip swaps it, and rows drag to reorder. A
  song dropped in is warped to its beat grid from its first beat, and
  read (streamed from disk when long) before it goes in. Every change
  lays the set out again: each song keeps its length and how long it
  overlaps the one before (the Mix length for one added, with a crossfade on
  its volume lane), the decks take turns in order, and its lane points
  and locator go with it. A swap plays on the same beat, as long as the
  old song or the new one if shorter, and pulls the rest in. Every
  change is one undo step. The style each song mixes in with and Check
  my mix's warnings join the rows with Check my mix.
- **Recordings (built).** `opendj-engine`'s `set_timeline`
  reads the control log into deck clips, lanes, transitions, loops and
  hard moves; the studio turns those into tracks (File › Open on the
  recording's audio file). The song runs at one tempo, the one the set
  starts at, so song time is the recording's time: each clip is warped,
  with a marker wherever the pitch fader moved, to play where and as its
  deck played it. A loop is one looped clip; a scratch is a clip of the
  recording on its deck (or, logged densely enough, of the track: see
  Closer rebuilds); a stretch played backwards is left out. A
  setting's log changes become lane points, thinned to 10 ms, with a
  point holding the old value before a jump. Clips use the original files (the default
  chosen), the recording sits muted on a Reference track. The DJ Mixer
  device runs openDJ's own EQ, isolator and filter code, one per deck
  track. The crossfader is not a device: its position goes through the
  crossfader curve into each track's volume lane, which keeps each track
  self-contained and maps straight onto Live. Each effect unit that
  was on, sent to a deck, with a slot on, becomes a DJ FX device on that
  deck's track: three slots of openDJ's own effects (`SoloEffect`, the
  rack's effect code outside the rack) with each slot's effect, on/off
  (the unit on, sent to the deck and the slot on) and four parameters,
  then the unit's dry/wet, all as the log's values, so its moves become
  lanes like the mixer's.
- **Export Audio (built).** File › Export Audio renders the Arrangement
  offline to a 24-bit 48 kHz WAV, from bar 1 to the end of the last
  clip that sounds plus a 3 s tail, with the window's mutes, solos,
  automation, tempo lane and main volume; the loop brace is ignored.
  Long files stream from disk with their own streams, and the render
  waits for each stream's chunks before every block, so it never reads
  a hole. Plug-ins run in helpers the window owns, so their tracks are
  silent in an export for now. `opendj-studio --export-audio <set>
  <file.wav>` does the same without the window. Before asking where,
  Export Audio asks the loudness: as mixed, or one of openDJ's presets
  (streaming −14, podcasts −16, club −9 LUFS, true peaks under −1 dBTP;
  `--lufs <n>` on the command line). With a target the song renders
  twice, once to measure it with openDJ's BS.1770 meter, then with the
  gain that reaches it through openDJ's true-peak limiter; the status
  line gives the loudness and warns past 3 dB of limiting. Beside the
  file go its chapters from the locators (a locator's name split into
  artist and title at " – "): `<name>.cue`, `<name> tracklist.txt` (the
  Mixcloud form) and, when there are enough for YouTube,
  `<name> YouTube chapters.txt`, all from `opendj_engine::set_chapters`.
- **Export to Ableton Live (built).** File › Export Ableton
  Live Set writes the Arrangement as a gzipped Live 11 set (Live 11 and
  12 open it). Live checks sets strictly, so the writer starts from a set
  Live 11.3 saved (the MIT AudioLab template, cut into head, track,
  returns and tail parts under `als_write/`) and fills in placeholders,
  handing out fresh automation and pointee ids above the template's and
  raising `NextPointeeId` past them. Each audio track becomes an
  AudioTrack with its name, nearest Live colour, volume, pan, mute and
  clips (warp markers, loop or not, fades, gain); volume and pan lanes
  become envelopes, the tempo lane the master's tempo envelope, and
  locators Live locators. A DJ Mixer becomes Utility (trim × fader), EQ
  Three (a killed band at its floor) and two Auto Filters, the low-pass
  and high-pass halves of the filter knob on openDJ's sweep curve, each
  with its lanes. Device XML follows Live's parameter lists as DawVert
  documents them. Note tracks become MidiTracks (from an MIT Live 11.3
  test set, given the audio track's mixer and clip slots) with MIDI clips:
  notes by key with velocity, chance and deactivation, and the loop. The
  built-in sounds, DJ FX, plug-ins and the other devices are left out and
  named in the status line. A golden file (`als_write/golden.xml`) holds
  the clips and devices written for the test set.
  `opendj-studio --export-als <set> <file.als>` does the same without the
  window.
- **Lists as mixes (built).** A playlist or crate's menu in openDJ has
  Open in Studio, as does a History session without a recording: openDJ
  writes the list's files to an `.m3u8` in the temporary folder and opens
  Studio with it (Studio also opens any `.m3u`/`.m3u8`). Studio finds each
  file in the collection (moved ones by name) for its beat grid, sets the
  tempo to the first song's BPM, and lays the songs out with
  `tracklist::add_list` on two decks, each overlapping the one before by
  the Tracklist's Mix length (4, 8, 16 or 32 bars, in `studio.json`
  `mix_bars`, 8 by default; dragged songs use it too), a locator at each
  song. Files outside the collection come in unwarped.
- **Arrangement Record (built).** "● Arr" in the transport, beside the
  slot Record. While it is on and the song plays, each Session clip a
  track plays becomes an Arrangement clip where it played: from the beat
  it launched (or recording started) to the beat the track switched or
  stopped, looped, its offset where the clip was in its loop. The audio
  thread publishes each track's Session clip anchor and the beat it last
  switched on (`Monitor::session_clip`, `switched`), so the takes land on
  their launch points, not when the window noticed. Takes clear what was
  under them and land as one undo step when Arrangement Record goes off
  or the song stops. Mixer and device moves aren't recorded yet.
- **Check my mix (built).** A Check tab beside the Browser and Tracklist.
  Its button renders the Arrangement as Export Audio does (without
  writing it) on a thread and runs openDJ's set checks over it: clipping,
  silences over 2 s, and level jumps over 3 LU between the stretches where
  one song plays alone (from the tracklist), plus clips whose file is
  missing. Each finding lists its time, kind and text; a click locates
  there and scrolls the Arrangement to it. The log-only checks (drift,
  effects left on, mid-phrase jumps) don't apply to a rebuilt set, whose
  clips are warped onto the beat.
- **Transitions (built).** Each Tracklist row after the first shows how
  long it mixes in from the song before ("⤳ 8 bars ▾"); a click opens its
  transition: the length (4, 8, 16 or 32 bars; the songs after it move
  with it) and a style from Automix's (Smooth, Bass swap, Filter, Cut).
  A style redraws both songs' moves over the overlap
  (`tracklist::Edit::Transition`): their volumes, and with the decks' DJ
  Mixer their low EQ (Bass swap kills the incoming bass until halfway,
  then swaps) and filter (Filter high-passes the outgoing song away),
  keeping each song's own EQ and filter level either side. One undo
  step. The first time a style redraws a transition, the song coming in
  keeps how it was played (`Placed::as_played`: the overlap and both
  songs' lane points over it, saved in the set); "↺ As played" in the
  same menu puts it back. A song that follows a different one after a
  reorder, insert or swap drops it.
- **Closer rebuilds (part built).** The recorder takes each deck's place
  from the audio thread, stamped with the recorded frame at the end of
  the block that moved it (a sequence lock per deck in the record tap),
  and logs it every block while the deck strays more than 10 ms from
  where its last two places said it would be (a scratch, a backspin, a
  brake, a nudge), plus once a second and on jumps as before. A hard
  move keeps its path of places (`HardMove::path`); one with a place at
  least every 50 ms, whose track file is there, opens as a clip of the
  track that plays as a record (`AudioClip::vinyl`: the file's place at
  every frame from the warp markers, backwards too, Catmull-Rom
  interpolated) instead of a stretch of the recording. The Live export
  leaves those out (Live's warp can't run backwards) and says so. The
  microphone and the eight Aux inputs are recorded as they join the mix
  (after their level) to their own FLAC files in a hidden
  `.openDJ inputs` folder beside the recording (hidden so the library
  doesn't list them), each from the moment it first makes a sound with
  silence before, so it lines up; Studio opens each as a track of its own
  ("Mic", "Aux 1"), outside the tracklist. Still to come: plug-in
  settings and instrument notes in the log, and a null test of a rebuilt
  unedited set against its recording.
- **Shipping (built).** openDJ Studio ships inside openDJ's downloads
  (beside `opendj` in the Mac app, the Windows folder and setup, and the
  Linux packages) and the Mixed Set Editor is gone: a recording in Mixed
  Sets, or a History session's, has Open in Studio (openDJ runs the
  `opendj-studio` beside it with the recording's file) and Save Pair
  Mixes (each transition mixed over 4 bars or more, not a cut).
- **What replaces the Mixed Set Editor's tools.** Mix it again and Swap a
  track become plain edits (move a fade, drop another file on the lane);
  quick fixes become clip gain, fades, ripple delete and a loudness step
  on export; chapters and tracklists come from locators. Pair mixes stay
  in openDJ's Automix.
- **Export.** The .als writer saves what the arrangement holds, in the
  Live 11.0 schema, with device XML copied from sets Live saved.
  DAWproject can follow from the same model.

### DAWproject, freeze and take lanes (2026-12-08)

From a review of Suhina's DAW (GPL-3, used as a reference only, no code
taken); the format is Bitwig's DAWproject (MIT).

- **DAWproject export (built).** `studio-engine/src/dawproject.rs` writes
  `project.xml` and `metadata.xml` by hand (no new XML crate) and packs
  every audio file the Arrangement plays under `audio/`, stored without
  compression. Times are in beats; an audio clip is `Warps` (beats to file
  seconds, our warp markers as they are) around its `Audio`; a looped clip
  sets `loopStart`/`loopEnd` and `playStart`. Volume is linear gain
  (`fader_gain`), pan normalized, sends linear. Plug-ins go in by id
  (`Vst3Plugin` class id, `ClapPlugin` id, `AuPlugin` codes) without their
  saved sound: our packed VST3 component+controller state is not a
  `.vstpreset`. Built-in sounds and devices (the DJ Mixer included),
  their lanes, clip gain and curve shapes are listed as left out. The
  tests check the XML links up; the output validates against the
  format's `Project.xsd`.
- **Freeze (built).** The ❄ button in an Arrangement header renders the
  track alone (its clips, devices, plug-ins and knob lanes; at unity,
  centred, no sends) through Export Audio's offline render, to a WAV in
  a `Frozen` folder beside the set (`~/Music/openDJ/Studio/Frozen` for an
  unsaved set). Offline renders now start the tracks' plug-ins in helpers
  of their own, wait for them, and give each block as long as it needs
  (`Studio::patient`), so Export Audio plays plug-ins too. The frozen
  track (`freeze.rs`) is an audio track playing one clip of the render,
  warped a bar at a time to the song's seconds; it keeps the original in
  `Track::frozen`, which the set file saves. Volume and pan (and their
  lanes), sends, mute and solo stay live. Its Arrangement can't be edited
  or recorded on. `Controls::replace_track` / `Plugins::replace_track`
  swap the track in place while the set plays (undo starts over, as for
  adding a track); unfreezing puts the original back, its mixer as moved
  while frozen, and its plug-ins start again with their kept sounds.
- **Take lanes (built).** `Track::takes` holds up to 8 `takes::Take`s
  (a name and placed clips) under the track; the track's own clips are
  the comp, what plays, so playback, export and freeze need nothing new.
  Picking take k from beat a to b (`takes::pick`) cuts the comp's clips
  out of a..b and puts the take's clips cut to a..b there, with 1/16-beat
  fades on audio at both joins, as one undo step (`Controls::pick_take`).
  Takes come from "+ Take" (the comp as it is now) and from a rebuilt
  recorded set ("As played", each deck as the log has it). A frozen
  track's takes stay with the original and come back on unfreeze.
  `als::decode_audio` shares the comp's decoded audio with take clips of
  the same file. Next (6.15): Arrangement Record keeps a pass over bars
  that already hold a recording as a new take.


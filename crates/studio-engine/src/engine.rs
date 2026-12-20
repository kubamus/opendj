//! The studio's audio engine: the Session grid as the audio thread plays it.
//!
//! Layers, after the architecture review in the add-opendj-studio change:
//!
//! - The UI holds the model ([`crate::clip::Track`]) and compiles it into a
//!   [`Program`]: plain clips, no sample rate, immutable once sent.
//! - The audio thread owns the [`Engine`]: the program, each track's
//!   instrument, and each track's playing state (playing clip, pending
//!   launch, sounding notes). Programs arrive over a wait-free queue and the
//!   old one goes back over a second queue to be dropped off the audio
//!   thread; playing state carries over.
//! - Launches, scenes and stops are small `Copy` commands on the same queue.
//!   They never touch undo.
//! - The engine reports to the UI through [`Monitor`]'s atomics only.
//!
//! Time is in beats (`f64`) on the shared clock: Ableton Link's session
//! beat when Link is on, else the studio's own clock, which computes each
//! block's beat from a frame count since its last tempo change rather than
//! adding block lengths up, so it never drifts. Launches wait for the next
//! launch point (bar, beat or none) and happen on the exact frame: a block
//! is split there.
//!
//! The callback never allocates, locks or does I/O, except for the plug-in
//! slots' hand-over to their helper processes (shared memory and one byte
//! down a pipe per block, as openDJ does).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use opendj_plugin_host::{Connection, Midi, Transport};

use crate::arrangement::{Arranged, Lane, Target, Timeline};
#[cfg(test)]
use crate::clip::TRACKS;
use crate::clip::{AudioTo, Clip, Io, Lock, Monitoring, Sound, Track, MAX_TRACKS, SCENES};
use crate::sound::{self, Drums, Instrument, Synth, PARAMS};
use opendj_engine::keyshift::KeyShifter;

/// Beats in a bar; also the Link quantum, so bars line up with openDJ's.
pub const QUANTUM: f64 = 4.0;

/// Where launches wait for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantize {
    Bar,
    Beat,
    Off,
}

impl Quantize {
    pub fn label(self) -> &'static str {
        match self {
            Quantize::Bar => "1 Bar",
            Quantize::Beat => "1/4",
            Quantize::Off => "None",
        }
    }

    pub fn next(self) -> Quantize {
        match self {
            Quantize::Bar => Quantize::Beat,
            Quantize::Beat => Quantize::Off,
            Quantize::Off => Quantize::Bar,
        }
    }

    fn grid(self) -> f64 {
        match self {
            Quantize::Bar => QUANTUM,
            Quantize::Beat => 1.0,
            Quantize::Off => 0.0,
        }
    }
}

/// The first launch point at or after `beat`.
pub fn next_launch(beat: f64, q: Quantize) -> f64 {
    let grid = q.grid();
    if grid <= 0.0 {
        return beat;
    }
    // A beat a hair past a grid line (from float rounding) counts as on it.
    let n = ((beat - 1e-9) / grid).ceil();
    n * grid
}

/// The clips the audio thread plays, compiled from the model.
pub struct Program {
    pub tracks: Vec<Vec<Option<Clip>>>,
    /// Each track's Arrangement clips, sorted, as they play.
    pub arranged: Vec<Vec<(Arranged, Clip)>>,
    /// Each track's automation lanes.
    pub lanes: Vec<Vec<Lane>>,
}

/// Arrangement clips play as scenes from here on, so the audio thread
/// treats them like launched clips: clip `k` of a track's Arrangement is
/// scene `ARRANGED + k`.
pub const ARRANGED: usize = 0x8000;

impl Program {
    pub fn compile(tracks: &[Track]) -> Box<Program> {
        Box::new(Program {
            tracks: tracks
                .iter()
                .map(|t| {
                    t.slots
                        .iter()
                        .map(|s| s.as_ref().map(Clip::playable))
                        .collect()
                })
                .collect(),
            arranged: tracks
                .iter()
                .map(|t| {
                    let mut placed = t.arrangement.clone();
                    crate::arrangement::tidy(&mut placed);
                    placed
                        .iter()
                        .take(ARRANGED)
                        .map(crate::arrangement::compile)
                        .collect()
                })
                .collect(),
            lanes: tracks
                .iter()
                .map(|t| {
                    let mut lanes = t.automation.clone();
                    for l in &mut lanes {
                        l.points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
                    }
                    lanes.retain(|l| !l.points.is_empty());
                    lanes
                })
                .collect(),
        })
    }

    fn clip(&self, track: usize, scene: usize) -> Option<&Clip> {
        if scene >= ARRANGED {
            return self
                .arranged
                .get(track)?
                .get(scene - ARRANGED)
                .map(|(_, c)| c);
        }
        self.tracks.get(track)?.get(scene)?.as_ref()
    }

    /// Where Arrangement clip `scene` sits, for an Arrangement scene.
    fn placed(&self, track: usize, scene: usize) -> Option<&Arranged> {
        let k = scene.checked_sub(ARRANGED)?;
        self.arranged.get(track)?.get(k).map(|(a, _)| a)
    }
}

/// From the UI to the audio thread.
pub enum Command {
    Launch {
        track: usize,
        scene: usize,
    },
    Scene(usize),
    Stop(usize),
    StopAll,
    Play(bool),
    Tempo(f64),
    Quantize(Quantize),
    /// A track's fader, as a linear gain.
    Volume {
        track: usize,
        gain: f32,
    },
    /// The main fader, as a linear gain.
    MainVolume(f32),
    /// How much of a track goes to return `bus` (0 A, 1 B), 0..1, after
    /// its fader.
    Send {
        track: usize,
        bus: usize,
        level: f32,
    },
    /// A return's fader, as a linear gain.
    ReturnVolume {
        bus: usize,
        gain: f32,
    },
    /// The tracks that sound (by bit), after their activators and solos.
    Audible(u32),
    /// The metronome clicks on each beat while the song plays.
    Metronome(bool),
    /// A track's pan knob, 0 (left) to 1 (right).
    Pan {
        track: usize,
        pan: f32,
    },
    /// The main mix's pan, 0 (left) to 1 (right).
    MainPan(f32),
    /// Return `bus`'s pan, 0 (left) to 1 (right).
    ReturnPan {
        bus: usize,
        pan: f32,
    },
    /// A track heard in the headphones (see [`Engine::cue`]).
    Cue {
        track: usize,
        on: bool,
    },
    /// An instrument knob, 0..1 (see `sound::params`).
    Param {
        track: usize,
        index: usize,
        value: f32,
    },
    /// A note played live on a track's instrument; velocity 0 ends it.
    Note {
        track: usize,
        pitch: u8,
        velocity: f32,
    },
    /// A recompiled set, after an edit (clip editing comes in step 3).
    #[allow(dead_code)]
    Program(Box<Program>),
    /// A new track at `at` (the ones from there on move up one), with the
    /// clips compiled for the new list.
    AddTrack {
        at: usize,
        track: NewTrack,
        program: Box<Program>,
    },
    /// Takes track `at` out (the ones after move down one), with the clips
    /// compiled for the new list.
    RemoveTrack {
        at: usize,
        program: Box<Program>,
    },
    /// A plug-in came up: it joins the track's chain.
    Attach {
        track: usize,
        slot: Box<PluginSlot>,
    },
    /// A device goes into a track's chain at `at`; the devices from there
    /// on move one place right. `slot` is None for a device that doesn't
    /// play yet (a plug-in still starting, which comes later with
    /// [`Command::Attach`] at `at`).
    Insert {
        track: usize,
        at: usize,
        slot: Option<Box<PluginSlot>>,
    },
    /// The device at `at` leaves the track's chain.
    Remove {
        track: usize,
        at: usize,
    },
    /// The device at `at` is swapped for another in the same place (a
    /// rack whose chains changed). A rack takes over the running plug-ins
    /// it was told to keep (see [`crate::rack::Rack::keep`]).
    Replace {
        track: usize,
        at: usize,
        slot: Option<Box<PluginSlot>>,
    },
    /// A device moves along its chain: it ends up at `to`, the others
    /// keep their order.
    Move {
        track: usize,
        from: usize,
        to: usize,
    },
    /// A plug-in inside a rack came up: it takes its place in chain
    /// `branch` (at `inner`) of the rack at `device` on `track`.
    AttachInner {
        track: usize,
        device: usize,
        branch: usize,
        inner: usize,
        slot: Box<PluginSlot>,
    },
    /// A device moves to another track's chain, at `to` there. Its sound
    /// (and a plug-in's helper) goes with it.
    Transfer {
        from_track: usize,
        from: usize,
        to_track: usize,
        to: usize,
    },
    /// Switches a track's device (by its place in the chain) on or off.
    Bypass {
        track: usize,
        device: usize,
        on: bool,
    },
    /// One setting of a built-in device (see `devices::Settings::params`).
    DeviceParam {
        track: usize,
        device: usize,
        index: usize,
        value: f32,
    },
    /// A track's inputs and outputs.
    Route {
        track: usize,
        routing: Routing,
    },
    /// A MIDI message from a controller (not a note) for a track's
    /// plug-in instrument.
    Midi {
        track: usize,
        data: [u8; 3],
    },
    /// Every track goes back to playing the Arrangement.
    BackToArrangement,
    /// The song's tempo lane, locators and loop brace.
    Timeline(Box<Timeline>),
    /// Moves the song position to `beat`: at once while playing, else
    /// where the next play starts. The own clock only; Link and a leader
    /// keep their beat.
    Locate(f64),
}

/// A track's I/O as the audio thread uses it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Routing {
    pub audio_in: Option<(u16, bool)>,
    pub monitor: Monitoring,
    pub armed: bool,
    pub audio_to: AudioTo,
    /// Notes go out over MIDI in place of the track's own sound.
    pub midi_out: bool,
}

impl From<&Io> for Routing {
    fn from(io: &Io) -> Routing {
        Routing {
            audio_in: io.audio_in,
            monitor: io.monitor,
            armed: io.armed,
            audio_to: io.audio_to,
            midi_out: io.midi_to.is_some(),
        }
    }
}

/// A note (or all-notes-off) a track sends to its MIDI To port, on channel
/// 1: the port's thread puts it on the track's channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiOut {
    pub track: usize,
    pub data: [u8; 3],
}

/// The most sound card channels the studio takes in or sends out.
pub const MAX_CHANNELS: usize = 32;

/// A device in a track's chain, as the audio thread runs it: a plug-in or
/// one of the studio's own devices.
pub struct PluginSlot {
    /// Its place in the track's device chain.
    device: usize,
    /// Plays the track's notes in place of the built-in sound.
    instrument: bool,
    on: bool,
    kind: SlotKind,
}

enum SlotKind {
    Plugin(Connection),
    Builtin(crate::devices::Device),
}

impl PluginSlot {
    pub fn new(device: usize, instrument: bool, on: bool, conn: Connection) -> PluginSlot {
        PluginSlot {
            device,
            instrument,
            on,
            kind: SlotKind::Plugin(conn),
        }
    }

    /// Its plug-in's connection, if it is a plug-in.
    pub(crate) fn conn_mut(&mut self) -> Option<&mut Connection> {
        match &mut self.kind {
            SlotKind::Plugin(c) => Some(c),
            SlotKind::Builtin(_) => None,
        }
    }

    /// One of the studio's own devices, at `device` in the chain.
    pub fn device(device: usize, on: bool, d: crate::devices::Device) -> PluginSlot {
        PluginSlot::builtin(device, on, d)
    }

    fn builtin(device: usize, on: bool, d: crate::devices::Device) -> PluginSlot {
        PluginSlot {
            device,
            instrument: d.plays_notes(),
            on,
            kind: SlotKind::Builtin(d),
        }
    }
}

/// What the audio thread is done with, on its way back to the UI thread
/// to be dropped there.
pub enum Trash {
    Program(Box<Program>),
    /// A track taken out of the set.
    Track(NewTrack),
    Device(Box<PluginSlot>),
    Timeline(Box<Timeline>),
}

/// A chain edit, waiting for its track to fade out.
enum Edit {
    Insert {
        track: usize,
        at: usize,
        slot: Option<Box<PluginSlot>>,
    },
    Remove {
        track: usize,
        at: usize,
    },
    Replace {
        track: usize,
        at: usize,
        slot: Option<Box<PluginSlot>>,
    },
    Move {
        track: usize,
        from: usize,
        to: usize,
    },
    Transfer {
        from_track: usize,
        from: usize,
        to_track: usize,
        to: usize,
    },
}

/// Chain edits that can wait for one block.
const MAX_EDITS: usize = 32;

/// Plug-ins a track can hold.
const MAX_SLOTS: usize = 16;
/// Note events a plug-in instrument gets per block.
const MAX_MIDI: usize = 256;

/// A slot as the UI shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SlotState {
    Empty = 0,
    Stopped = 1,
    Queued = 2,
    Playing = 3,
}

/// What the audio thread tells the UI.
pub struct Monitor {
    beat: AtomicU64,
    tempo: AtomicU64,
    playing: AtomicBool,
    /// The tracks playing the Arrangement, by bit.
    arranged: AtomicU32,
    slots: [AtomicU8; MAX_TRACKS * SCENES],
    progress: [AtomicU32; MAX_TRACKS],
    stopping: [AtomicBool; MAX_TRACKS],
    /// The stage each track's stage clip is on, 255 for none.
    stages: [AtomicU8; MAX_TRACKS],
    /// Each track's left and right peaks since the UI last read them,
    /// after its fader.
    peaks: [[AtomicU32; 2]; MAX_TRACKS],
    /// The main output's left and right peaks since the UI last read them.
    main_peak: [AtomicU32; 2],
    /// Each return's peak since the UI last read it.
    return_peaks: [AtomicU32; RETURNS],
    /// The same peaks, left and right, for a control surface's meters
    /// (Push's Mix screen), read apart from the window's.
    surface_peaks: [[AtomicU32; 2]; MAX_TRACKS],
    surface_main_peaks: [AtomicU32; 2],
    /// Time spent rendering over the block's length, smoothed.
    load: AtomicU32,
}

/// A peak, starting a new one.
fn take(a: &AtomicU32) -> f32 {
    f32::from_bits(a.swap(0, Ordering::Relaxed))
}

impl Monitor {
    pub(crate) fn new() -> Monitor {
        Monitor {
            beat: AtomicU64::new(0),
            tempo: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            arranged: AtomicU32::new(u32::MAX),
            slots: std::array::from_fn(|_| AtomicU8::new(0)),
            progress: std::array::from_fn(|_| AtomicU32::new((-1f32).to_bits())),
            stopping: std::array::from_fn(|_| AtomicBool::new(false)),
            stages: std::array::from_fn(|_| AtomicU8::new(255)),
            peaks: std::array::from_fn(|_| [AtomicU32::new(0), AtomicU32::new(0)]),
            main_peak: [AtomicU32::new(0), AtomicU32::new(0)],
            return_peaks: std::array::from_fn(|_| AtomicU32::new(0)),
            surface_peaks: std::array::from_fn(|_| [AtomicU32::new(0), AtomicU32::new(0)]),
            surface_main_peaks: [AtomicU32::new(0), AtomicU32::new(0)],
            load: AtomicU32::new(0),
        }
    }

    pub fn beat(&self) -> f64 {
        f64::from_bits(self.beat.load(Ordering::Relaxed))
    }

    pub fn tempo(&self) -> f64 {
        f64::from_bits(self.tempo.load(Ordering::Relaxed))
    }

    pub fn playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }

    /// Whether `track` plays the Arrangement (rather than the Session).
    pub fn arranged(&self, track: usize) -> bool {
        self.arranged.load(Ordering::Relaxed) & bit(track) != 0
    }

    /// Whether every track plays the Arrangement: Back to Arrangement
    /// has nothing to do.
    pub fn all_arranged(&self, tracks: usize) -> bool {
        (0..tracks).all(|t| self.arranged(t))
    }

    pub fn slot(&self, track: usize, scene: usize) -> SlotState {
        match self.slots[scene * MAX_TRACKS + track].load(Ordering::Relaxed) {
            1 => SlotState::Stopped,
            2 => SlotState::Queued,
            3 => SlotState::Playing,
            _ => SlotState::Empty,
        }
    }

    /// How far through its clip `track` is (0..1), or -1 when stopped.
    pub fn progress(&self, track: usize) -> f32 {
        f32::from_bits(self.progress[track].load(Ordering::Relaxed))
    }

    pub fn stopping(&self, track: usize) -> bool {
        self.stopping[track].load(Ordering::Relaxed)
    }

    /// The stage `track`'s stage clip is playing.
    pub fn stage(&self, track: usize) -> Option<usize> {
        match self.stages.get(track)?.load(Ordering::Relaxed) {
            255 => None,
            s => Some(s as usize),
        }
    }

    /// `track`'s peak since the last call, and starts a new one.
    pub fn take_peak(&self, track: usize) -> f32 {
        let [l, r] = self.take_peaks(track);
        l.max(r)
    }

    /// `track`'s left and right peaks since the last call (as
    /// [`Monitor::take_peak`]).
    pub fn take_peaks(&self, track: usize) -> [f32; 2] {
        self.peaks
            .get(track)
            .map_or([0.0; 2], |p| p.each_ref().map(take))
    }

    /// The main output's peak since the last call.
    pub fn take_main_peak(&self) -> f32 {
        let [l, r] = self.take_main_peaks();
        l.max(r)
    }

    /// The main output's left and right peaks since the last call.
    pub fn take_main_peaks(&self) -> [f32; 2] {
        self.main_peak.each_ref().map(take)
    }

    /// Return `bus`'s peak since the last call.
    pub fn take_return_peak(&self, bus: usize) -> f32 {
        self.return_peaks
            .get(bus)
            .map_or(0.0, |p| f32::from_bits(p.swap(0, Ordering::Relaxed)))
    }

    /// `track`'s left and right peaks since a control surface last asked,
    /// apart from [`Monitor::take_peak`], so the window's meters and the
    /// surface's both see every peak.
    pub fn take_surface_peaks(&self, track: usize) -> [f32; 2] {
        self.surface_peaks
            .get(track)
            .map_or([0.0; 2], |p| p.each_ref().map(take))
    }

    /// The main output's left and right peaks since a control surface last
    /// asked.
    pub fn take_surface_main_peaks(&self) -> [f32; 2] {
        self.surface_main_peaks.each_ref().map(take)
    }

    pub fn load(&self) -> f32 {
        f32::from_bits(self.load.load(Ordering::Relaxed))
    }

    pub fn set_load(&self, load: f32) {
        self.load.store(load.to_bits(), Ordering::Relaxed);
    }
}

/// One block of the shared clock: its beat range and tempo.
#[derive(Clone, Copy, Debug)]
pub struct Span {
    pub start: f64,
    pub end: f64,
    pub tempo: f64,
}

/// The studio's own clock, for when Link is off. A block's beat comes from
/// the frames since the last tempo change, so it never drifts.
pub struct Clock {
    rate: f64,
    tempo: f64,
    anchor_beat: f64,
    anchor_frame: u64,
    frame: u64,
}

impl Clock {
    pub fn new(rate: f64, tempo: f64) -> Clock {
        Clock {
            rate,
            tempo,
            anchor_beat: 0.0,
            anchor_frame: 0,
            frame: 0,
        }
    }

    fn beat_at(&self, frame: u64) -> f64 {
        self.anchor_beat + (frame - self.anchor_frame) as f64 * self.tempo / 60.0 / self.rate
    }

    /// Starts the clock at `beat` from now.
    pub fn locate(&mut self, beat: f64) {
        self.anchor_beat = beat;
        self.anchor_frame = self.frame;
    }

    pub fn set_tempo(&mut self, tempo: f64) {
        self.anchor_beat = self.beat_at(self.frame);
        self.anchor_frame = self.frame;
        self.tempo = tempo;
    }

    pub fn tempo(&self) -> f64 {
        self.tempo
    }

    /// The next `frames` frames.
    pub fn advance(&mut self, frames: usize) -> Span {
        let start = self.beat_at(self.frame);
        self.frame += frames as u64;
        Span {
            start,
            end: self.beat_at(self.frame),
            tempo: self.tempo,
        }
    }
}

/// A launch or stop waiting for its launch point.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pending {
    /// The beat the clip counts from, when not the launch point (an
    /// Arrangement clip entered part way through).
    from: Option<f64>,
    /// The scene to play, or None to stop.
    scene: Option<usize>,
    at: f64,
}

const MAX_HELD: usize = 64;

#[derive(Clone, Copy)]
struct Held {
    pitch: u8,
    off: f64,
}

/// A track's playing state, which outlives programs.
struct Column {
    /// Scene playing and the beat it launched on.
    playing: Option<(usize, f64)>,
    pending: Option<Pending>,
    /// Notes sounding and the beat each ends on: the note tracker.
    held: [Held; MAX_HELD],
    held_len: usize,
    instrument: Instrument,
    gain: f32,
    /// The gain the last block ended on: a block glides from it to `gain`.
    gain_was: f32,
    /// Plays the Arrangement (until a Session clip launches on it).
    arranged: bool,
    /// Whether it sounds (activator and solo), and the level it is at on
    /// its way there: it fades rather than clicks.
    audible: bool,
    level: f32,
    /// Left and right gains from the pan knob.
    pan: [f32; 2],
    /// Its sends to the returns, 0..1.
    sends: [f32; RETURNS],
    /// The instrument's knobs as the track has them, under any lock.
    base: [f32; PARAMS],
    /// Knobs a stage clip has locked away from `base`, by bit.
    locked: u16,
    /// For notes that play by chance.
    rng: u32,
    /// An audio track's player: recordings time-stretched to the beat.
    stretch: Option<Box<KeyShifter>>,
    /// The clip (scene) the player last played.
    audio_scene: Option<usize>,
    /// The player's output before its gain.
    audio_buf: Vec<[f32; 2]>,
    /// Plug-ins in chain order.
    // Boxed as they arrive, so taking one in never frees on this thread.
    #[allow(clippy::vec_box)]
    slots: Vec<Box<PluginSlot>>,
    /// Notes for a plug-in instrument in this block.
    midi: Vec<Midi>,
    /// Left and right in, left and right out, for the plug-ins.
    planar: Vec<f32>,
    routing: Routing,
    /// Where the last block's events ended, in beats (ahead of the clock
    /// for an External Instrument), while playing.
    events_end: Option<f64>,
    /// Notes played live, waiting for the track's MIDI effects.
    live: Vec<(u8, f32)>,
    /// The MIDI effects' clock: the beat the next block starts on. It runs
    /// on while the transport is stopped, so an arpeggio plays from the
    /// keys.
    fx_beat: f64,
    /// The deck lane (see [`DECK_LANES`]) it plays into instead of the
    /// main mix, and the one it is asked to: it fades out of one before it
    /// fades into the next.
    deck: Option<usize>,
    deck_to: Option<usize>,
    /// How far it has faded from the main mix into `deck`, 0 to 1.
    deck_mix: f32,
    /// Heard in the headphones: its sound before its fader and mute goes
    /// to the cue lane.
    cue: bool,
}

/// Lanes a track can play into instead of the main mix: one per openDJ
/// deck, which plays it through its own channel.
pub const DECK_LANES: usize = 4;

/// The most frames a deck lane holds for one call of [`Studio::process`]
/// or [`Studio::process_following`]; frames past it aren't kept.
pub const LANE_FRAMES: usize = 8192;

/// A track's bit in the engine's masks.
fn bit(track: usize) -> u32 {
    1u32.checked_shl(track as u32).unwrap_or(0)
}

/// A track's column, as `t` sets it up: placed `i`th (which seeds its
/// random numbers) and sounding or not.
fn column(i: usize, t: &Track, audible: bool, rate: f64) -> Column {
    let kit = t
        .kit
        .as_ref()
        .map(|k| crate::sound::KitPlayer::new(k, rate));
    Column {
        playing: None,
        pending: None,
        held: [Held { pitch: 0, off: 0.0 }; MAX_HELD],
        held_len: 0,
        gain: t.volume.map_or(1.0, crate::control::fader_gain),
        gain_was: t.volume.map_or(1.0, crate::control::fader_gain),
        arranged: true,
        audible,
        level: if audible { 1.0 } else { 0.0 },
        pan: pan_gains(t.pan),
        sends: t.sends,
        base: sound::default_params(t.sound),
        locked: 0,
        stretch: (t.sound == Sound::Audio).then(|| Box::new(KeyShifter::new(rate))),
        audio_scene: None,
        audio_buf: if t.sound == Sound::Audio {
            vec![[0.0; 2]; MAX_BLOCK]
        } else {
            Vec::new()
        },
        slots: {
            let mut slots = Vec::with_capacity(MAX_SLOTS);
            // The studio's own devices are there from the start; the
            // plug-ins join in chain order as they come up.
            for (d, info) in t.devices.iter().enumerate() {
                if let Some(b) = &info.builtin {
                    if slots.len() < MAX_SLOTS {
                        slots.push(Box::new(PluginSlot::builtin(
                            d,
                            info.on,
                            crate::devices::Device::new(b, rate),
                        )));
                    }
                }
            }
            slots
        },
        midi: Vec::with_capacity(MAX_MIDI),
        // Any track can take a plug-in later.
        planar: vec![0.0; 4 * MAX_BLOCK],
        routing: Routing::from(&t.io),
        events_end: None,
        live: Vec::with_capacity(MAX_LIVE),
        fx_beat: 0.0,
        deck: None,
        deck_to: None,
        deck_mix: 0.0,
        cue: false,
        rng: 0x9E37_79B9 ^ (i as u32 + 1).wrapping_mul(0x85EB_CA6B),
        instrument: match t.sound {
            // A set's Drum Rack plays its own samples when they loaded.
            Sound::Drums(_) if kit.as_ref().is_some_and(|k| !k.is_empty()) => {
                Instrument::Kit(Box::new(kit.expect("checked")))
            }
            Sound::Drums(kit) => Instrument::Drums(Box::new(Drums::new(kit, rate, 0.45))),
            Sound::Bass => Instrument::Synth(Box::new(Synth::new(sound::BASS, rate))),
            Sound::Pad => Instrument::Synth(Box::new(Synth::new(sound::PAD, rate))),
            Sound::Lead => Instrument::Synth(Box::new(Synth::new(sound::LEAD, rate))),
            Sound::Audio => Instrument::None,
        },
    }
}

/// A track made ready on the UI thread, for [`Command::AddTrack`] to put in
/// the running set without the audio thread allocating.
pub struct NewTrack(Box<Column>);

impl NewTrack {
    pub fn new(t: &Track, rate: f64) -> NewTrack {
        NewTrack(Box::new(column(0, t, true, rate)))
    }
}

/// Where track `at` goes in a bit set of tracks once a track comes in
/// there (`insert`) or leaves it.
fn shift_bits(mask: u32, at: usize, insert: bool) -> u32 {
    let low = bit(at).wrapping_sub(1);
    if insert {
        (mask & low) | ((mask & !low) << 1)
    } else {
        (mask & low) | ((mask >> 1) & !low)
    }
}

/// Where a device at `d` ends up when the one at `from` moves to `to`.
fn moved(d: usize, from: usize, to: usize) -> usize {
    if d == from {
        to
    } else if from < to && d > from && d <= to {
        d - 1
    } else if to < from && d >= to && d < from {
        d + 1
    } else {
        d
    }
}

impl Column {
    /// Puts a device in the chain at `at` (the places after it already
    /// moved along); hands it back when the track is full.
    // Boxed as they arrive, so taking one in never frees on this thread.
    #[allow(clippy::vec_box)]
    fn put(&mut self, at: usize, mut slot: Box<PluginSlot>) -> Option<Box<PluginSlot>> {
        if self.slots.len() >= MAX_SLOTS {
            return Some(slot);
        }
        slot.device = at;
        let i = self.slots.partition_point(|s| s.device < at);
        self.slots.insert(i, slot);
        None
    }

    /// Takes the device at `at` out of the chain; the ones after it move
    /// back one place.
    fn take(&mut self, at: usize) -> Option<Box<PluginSlot>> {
        let taken = self
            .slots
            .iter()
            .position(|s| s.device == at)
            .map(|i| self.slots.remove(i));
        for s in self.slots.iter_mut().filter(|s| s.device > at) {
            s.device -= 1;
        }
        taken
    }

    /// How early the track's notes go out: its External Instruments'
    /// hardware latency, in ms.
    fn ahead_ms(&self) -> f32 {
        self.slots
            .iter()
            .filter(|s| s.on)
            .filter_map(|s| match &s.kind {
                SlotKind::Builtin(d) => d.latency_ms(),
                SlotKind::Plugin(_) => None,
            })
            .sum()
    }

    /// Whether an External Instrument plays the track: its sound comes in
    /// from the sound card.
    fn external(&self) -> bool {
        self.slots
            .iter()
            .any(|s| matches!(&s.kind, SlotKind::Builtin(d) if d.latency_ms().is_some()))
    }

    /// Whether a plug-in plays the track's notes (the built-in sound is
    /// then quiet).
    fn plugin_instrument(&self) -> bool {
        self.slots.iter().any(|s| s.instrument)
    }

    /// Whether a MIDI effect that's on changes the track's notes.
    fn midi_effects(&self) -> bool {
        self.slots
            .iter()
            .any(|s| s.on && matches!(&s.kind, SlotKind::Builtin(d) if d.is_midi_effect()))
    }

    fn push_midi(&mut self, m: Midi) {
        if self.midi.len() < MAX_MIDI {
            self.midi.push(m);
        }
    }
}

impl Column {
    /// Puts locked knobs back where the track has them.
    fn unlock(&mut self) {
        for i in 0..PARAMS {
            if self.locked & (1 << i) != 0 {
                self.instrument.set_param(i, self.base[i]);
            }
        }
        self.locked = 0;
    }

    fn lock(&mut self, lock: &Lock) {
        for i in 0..PARAMS {
            match lock.values[i] {
                Some(v) => {
                    let b = self.base[i];
                    self.instrument.set_param(i, b + (v - b) * lock.amount);
                    self.locked |= 1 << i;
                }
                None if self.locked & (1 << i) != 0 => {
                    self.instrument.set_param(i, self.base[i]);
                    self.locked &= !(1 << i);
                }
                None => {}
            }
        }
    }

    /// 0..1, for a note's chance.
    fn roll(&mut self) -> f32 {
        // xorshift32
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Off(u8),
    On(u8, f32),
    AllOff,
    /// The clip's lock point by index.
    Lock(u16),
    /// Locked knobs go back (a clip switch).
    Unlock,
}

#[derive(Clone, Copy, Debug)]
struct Event {
    beat: f64,
    kind: Kind,
    /// The scene whose clip played the note, for the log.
    scene: u16,
}

/// A note event as played, for tests and `--check`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Logged {
    /// Frames since the engine started.
    pub frame: u64,
    pub track: usize,
    pub pitch: u8,
    pub on: bool,
    /// The scene of the clip that played it (255 for a note-off at a
    /// switch, 254 for an Arrangement clip).
    pub scene: u8,
}

const MAX_EVENTS: usize = 1024;
/// Live notes a track holds for its MIDI effects between blocks.
const MAX_LIVE: usize = 64;

/// The master level before the soft clipper: headroom for four tracks.
const MASTER: f32 = 0.7;

pub struct Engine {
    program: Box<Program>,
    /// Boxed, so a track added while playing moves in without a copy and
    /// the audio thread never allocates or frees one.
    #[allow(clippy::vec_box)]
    columns: Vec<Box<Column>>,
    quantize: Quantize,
    playing: bool,
    /// Where the previous block ended, so blocks join up when Link nudges
    /// the beat.
    last_end: Option<f64>,
    events: Vec<Event>,
    /// The notes on their way through a track's MIDI effects, from one
    /// effect to the next.
    notes_in: Vec<crate::midifx::NoteEvent>,
    notes_out: Vec<crate::midifx::NoteEvent>,
    scratch: Vec<[f32; 2]>,
    frames_done: u64,
    main_gain: f32,
    monitor: Arc<Monitor>,
    rate: f64,
    /// Programs and devices done with, on their way back to the UI thread
    /// to be dropped.
    trash: rtrb::Producer<Trash>,
    /// Chain edits that land at the end of this block, while their tracks
    /// fade out; the tracks fade back in over the next one.
    edits: Vec<Edit>,
    /// Tracks fading out for an edit (by bit), and fading back in.
    fade_out: u32,
    fade_in: u32,
    log: Option<Vec<Logged>>,
    /// This block's sound card input, interleaved.
    input: Vec<f32>,
    in_channels: usize,
    /// Tracks sent to Ext. Out pairs, interleaved over every output.
    ext: Vec<f32>,
    out_channels: usize,
    /// Notes for tracks that play external instruments.
    midi_out: Option<rtrb::Producer<MidiOut>>,
    metronome: bool,
    click: Click,
    /// The share of a block's time plug-ins have to answer in.
    budget: f64,
    /// The song's tempo lane, locators and loop brace.
    timeline: Box<Timeline>,
    /// Returns A and B, when the set has them.
    returns: Option<Box<Returns>>,
    /// What the tracks shown on decks play, one lane per deck, from
    /// `lane_at` on for the block being rendered.
    lanes: Box<[[[f32; 2]; LANE_FRAMES]; DECK_LANES]>,
    /// What the cued tracks play, for the headphones, as the lanes.
    cue: Box<[[f32; 2]; LANE_FRAMES]>,
    lane_at: usize,
    /// Left and right gains from the main pan.
    main_pan: [f32; 2],
}

/// How many returns a set has: A and B.
pub const RETURNS: usize = 2;

/// The return tracks: what the tracks send, through A's reverb and B's
/// delay (all wet), onto the main mix at their faders.
struct Returns {
    reverb: crate::fx::Reverb,
    delay: crate::fx::Delay,
    bufs: [Vec<[f32; 2]>; RETURNS],
    gain: [f32; RETURNS],
    /// Left and right gains from each return's pan.
    pan: [[f32; 2]; RETURNS],
}

impl Returns {
    fn new(rate: f64) -> Returns {
        let reverb = crate::fx::ReverbSettings {
            dry_wet: 1.0,
            ..Default::default()
        };
        let delay = crate::fx::DelaySettings {
            dry_wet: 1.0,
            ..Default::default()
        };
        Returns {
            reverb: crate::fx::Reverb::new(&reverb, rate),
            delay: crate::fx::Delay::new(&delay, rate),
            bufs: std::array::from_fn(|_| vec![[0.0; 2]; MAX_BLOCK]),
            gain: [1.0; RETURNS],
            pan: [[1.0; 2]; RETURNS],
        }
    }
}

/// The metronome's click: a short sine that dies away, higher on the bar.
#[derive(Clone, Copy, Default)]
struct Click {
    /// Frames left of it, its phase and phase step a frame.
    left: usize,
    phase: f32,
    step: f32,
}

/// How long a click lasts.
const CLICK_FRAMES: usize = 1_200;

impl Click {
    fn start(&mut self, bar: bool, rate: f64) {
        let hz = if bar { 1_760.0 } else { 1_320.0 };
        *self = Click {
            left: CLICK_FRAMES,
            phase: 0.0,
            step: (std::f64::consts::TAU * hz / rate) as f32,
        };
    }

    fn add(&mut self, o: &mut [f32; 2]) {
        if self.left == 0 {
            return;
        }
        let env = self.left as f32 / CLICK_FRAMES as f32;
        let v = self.phase.sin() * env * env * 0.35;
        self.phase += self.step;
        self.left -= 1;
        o[0] += v;
        o[1] += v;
    }
}

/// The tracks that sound, by bit: activator on and, while any track is
/// soloed, soloed.
pub fn audible(tracks: &[Track]) -> u32 {
    let any_solo = tracks.iter().any(|t| t.solo);
    tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.muted && (!any_solo || t.solo))
        .fold(0, |m, (i, _)| m | bit(i))
}

/// Frames an audio clip fades in or out over where it starts or stops.
const FADE: usize = 128;

/// The largest block rendered in one go; longer callbacks are cut up.
pub const MAX_BLOCK: usize = 4096;

impl Engine {
    pub fn new(
        tracks: &[Track],
        rate: f64,
        monitor: Arc<Monitor>,
        trash: rtrb::Producer<Trash>,
    ) -> Engine {
        let sounding = audible(tracks);
        let mut columns = Vec::with_capacity(MAX_TRACKS);
        columns.extend(
            tracks
                .iter()
                .enumerate()
                .map(|(i, t)| Box::new(column(i, t, sounding & bit(i) != 0, rate))),
        );
        Engine {
            program: Program::compile(tracks),
            columns,
            quantize: Quantize::Bar,
            playing: false,
            last_end: None,
            events: Vec::with_capacity(MAX_EVENTS),
            notes_in: Vec::with_capacity(MAX_EVENTS),
            notes_out: Vec::with_capacity(MAX_EVENTS),
            scratch: vec![[0.0; 2]; MAX_BLOCK],
            frames_done: 0,
            main_gain: 1.0,
            monitor,
            rate,
            trash,
            edits: Vec::with_capacity(MAX_EDITS),
            fade_out: 0,
            fade_in: 0,
            log: None,
            metronome: false,
            click: Click::default(),
            budget: 0.75,
            timeline: Box::default(),
            input: Vec::new(),
            in_channels: 0,
            ext: Vec::new(),
            out_channels: 0,
            midi_out: None,
            returns: None,
            lanes: vec![[[0.0; 2]; LANE_FRAMES]; DECK_LANES]
                .into_boxed_slice()
                .try_into()
                .expect("a lane per deck"),
            cue: vec![[0.0; 2]; LANE_FRAMES]
                .into_boxed_slice()
                .try_into()
                .expect("a cue lane"),
            lane_at: 0,
            main_pan: [1.0; 2],
        }
    }

    /// Shows track `wants[d]` on deck lane `d` (none for `None`): it fades
    /// out of the main mix (or the lane it was on) and into the lane.
    /// A track asked for by two lanes goes to the first.
    pub fn set_lanes(&mut self, wants: [Option<usize>; DECK_LANES]) {
        for (t, c) in self.columns.iter_mut().enumerate() {
            c.deck_to = wants.iter().position(|&w| w == Some(t));
        }
    }

    /// The deck lanes' first `frames`, as rendered since [`Engine::clear_lanes`].
    pub fn lanes(&self, frames: usize) -> [&[[f32; 2]]; DECK_LANES] {
        let n = frames.min(LANE_FRAMES);
        std::array::from_fn(|d| &self.lanes[d][..n])
    }

    /// The cue lane's first `frames`: the cued tracks before their
    /// faders, for the headphones.
    pub fn cue(&self, frames: usize) -> &[[f32; 2]] {
        &self.cue[..frames.min(LANE_FRAMES)]
    }

    /// Starts the lanes over for a new call: silence, from the first frame.
    pub fn clear_lanes(&mut self, frames: usize) {
        let n = frames.min(LANE_FRAMES);
        for lane in self.lanes.iter_mut() {
            lane[..n].fill([0.0; 2]);
        }
        self.cue[..n].fill([0.0; 2]);
        self.lane_at = 0;
    }

    /// Keeps what's kept by track number in step after a track came in at
    /// `at` (`insert`) or left from there: fades and chain edits waiting.
    fn tracks_moved(&mut self, at: usize, insert: bool) {
        self.fade_out = shift_bits(
            self.fade_out & !(if insert { 0 } else { bit(at) }),
            at,
            insert,
        );
        self.fade_in = shift_bits(
            self.fade_in & !(if insert { 0 } else { bit(at) }),
            at,
            insert,
        );
        let moved = |t: usize| -> Option<usize> {
            if insert {
                Some(if t >= at { t + 1 } else { t })
            } else if t == at {
                None
            } else {
                Some(if t > at { t - 1 } else { t })
            }
        };
        let mut kept = 0;
        for i in 0..self.edits.len() {
            let keep = match &mut self.edits[i] {
                Edit::Insert { track, .. }
                | Edit::Remove { track, .. }
                | Edit::Replace { track, .. }
                | Edit::Move { track, .. } => match moved(*track) {
                    Some(t) => {
                        *track = t;
                        true
                    }
                    None => false,
                },
                Edit::Transfer {
                    from_track,
                    to_track,
                    ..
                } => match (moved(*from_track), moved(*to_track)) {
                    (Some(f), Some(t)) => {
                        (*from_track, *to_track) = (f, t);
                        true
                    }
                    _ => false,
                },
            };
            if keep {
                self.edits.swap(kept, i);
                kept += 1;
            }
        }
        // Edits for the track that left: their devices go back to be freed.
        while self.edits.len() > kept {
            match self.edits.pop() {
                Some(Edit::Insert {
                    slot: Some(slot), ..
                })
                | Some(Edit::Replace {
                    slot: Some(slot), ..
                }) => {
                    let _ = self.trash.push(Trash::Device(slot));
                }
                _ => {}
            }
        }
    }

    /// Gives the set returns A (reverb) and B (delay), which the tracks'
    /// sends feed (before the audio starts).
    pub fn add_returns(&mut self) {
        self.returns = Some(Box::new(Returns::new(self.rate)));
    }

    /// Takes `channels` of sound card input per block (before the audio
    /// starts).
    pub fn set_inputs(&mut self, channels: usize) {
        self.in_channels = channels.min(MAX_CHANNELS);
        self.input = vec![0.0; MAX_BLOCK * self.in_channels];
    }

    /// Sends tracks routed to Ext. Out to `channels` outputs (before the
    /// audio starts).
    pub fn set_outputs(&mut self, channels: usize) {
        self.out_channels = channels.min(MAX_CHANNELS);
        self.ext = vec![0.0; MAX_BLOCK * self.out_channels];
    }

    /// The last block's Ext. Out sound, interleaved over every output.
    pub fn ext(&self, frames: usize) -> &[f32] {
        &self.ext[..(frames * self.out_channels).min(self.ext.len())]
    }

    /// Plays a note on a track: out over MIDI, on a plug-in instrument or
    /// on the built-in sound.
    fn play_note(&mut self, track: usize, pitch: u8, velocity: f32) {
        let Some(c) = self.columns.get_mut(track) else {
            return;
        };
        let v = (velocity.min(1.0) * 127.0).round() as u8;
        if c.midi_effects() {
            // Through the MIDI effects with the track's next block.
            if c.live.len() < MAX_LIVE {
                c.live.push((pitch, velocity.clamp(0.0, 1.0)));
            }
        } else if c.routing.midi_out {
            if let Some(q) = self.midi_out.as_mut() {
                let data = if v > 0 {
                    [0x90, pitch, v.max(1)]
                } else {
                    [0x80, pitch, 0]
                };
                let _ = q.push(MidiOut { track, data });
            }
        } else if c.plugin_instrument() {
            c.push_midi(if v > 0 {
                Midi::note_on(0, 0, pitch, v.max(1))
            } else {
                Midi::note_off(0, 0, pitch)
            });
        } else if velocity > 0.0 {
            c.instrument.note_on(pitch, velocity.min(1.0));
        } else {
            c.instrument.note_off(pitch);
        }
    }

    /// Keeps every note event, up to `capacity`, for [`Engine::log`].
    /// Tests: plug-in helpers get as long as they need, so a busy machine
    /// running tests side by side doesn't make one miss its block (these
    /// tests render blocks faster than real time).
    #[cfg(test)]
    fn patient(&mut self) {
        self.budget = 1_000.0;
    }

    pub fn keep_log(&mut self, capacity: usize) {
        self.log = Some(Vec::with_capacity(capacity));
    }

    pub fn log(&self) -> &[Logged] {
        self.log.as_deref().unwrap_or(&[])
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    /// Applies a command. `now` is the beat the next block starts on.
    /// Returns a tempo or play change the clock must make.
    pub fn command(&mut self, cmd: Command, now: f64) -> Option<ClockChange> {
        match cmd {
            Command::Launch { track, scene } => {
                // An empty slot doesn't start the transport.
                if !self.playing && self.program.clip(track, scene).is_none() {
                    return None;
                }
                let start = self.ensure_playing(now);
                self.leave_arrangement(track);
                self.launch(track, Some(scene), start.unwrap_or(now));
                start.map(ClockChange::Start)
            }
            Command::Scene(scene) => {
                let start = self.ensure_playing(now);
                for t in 0..self.columns.len() {
                    self.leave_arrangement(t);
                    self.launch(t, Some(scene), start.unwrap_or(now));
                }
                start.map(ClockChange::Start)
            }
            Command::Stop(track) => {
                if self.playing {
                    self.leave_arrangement(track);
                    self.launch(track, None, now);
                }
                None
            }
            Command::StopAll => {
                if self.playing {
                    for t in 0..self.columns.len() {
                        self.leave_arrangement(t);
                        self.launch(t, None, now);
                    }
                }
                None
            }
            Command::BackToArrangement => {
                for c in self.columns.iter_mut() {
                    // The next block switches it over.
                    c.arranged = true;
                }
                None
            }
            Command::Timeline(t) => {
                let old = std::mem::replace(&mut self.timeline, t);
                let _ = self.trash.push(Trash::Timeline(old));
                None
            }
            Command::Locate(beat) => Some(ClockChange::Locate(beat.max(0.0))),
            Command::Play(on) => {
                if on == self.playing {
                    return None;
                }
                if on {
                    self.ensure_playing(now).map(ClockChange::Start)
                } else {
                    self.playing = false;
                    self.last_end = None;
                    for c in self.columns.iter_mut() {
                        c.playing = None;
                        c.pending = None;
                        c.held_len = 0;
                        c.instrument.all_off();
                        c.unlock();
                    }
                    Some(ClockChange::Stop)
                }
            }
            Command::Tempo(bpm) => Some(ClockChange::Tempo(bpm)),
            Command::Volume { track, gain } => {
                if let Some(c) = self.columns.get_mut(track) {
                    c.gain = gain.max(0.0);
                }
                None
            }
            Command::MainVolume(gain) => {
                self.main_gain = gain.max(0.0);
                None
            }
            Command::Send { track, bus, level } => {
                if let Some(send) = self
                    .columns
                    .get_mut(track)
                    .and_then(|c| c.sends.get_mut(bus))
                {
                    *send = level.clamp(0.0, 1.0);
                }
                None
            }
            Command::ReturnVolume { bus, gain } => {
                if let Some(g) = self.returns.as_mut().and_then(|r| r.gain.get_mut(bus)) {
                    *g = gain.max(0.0);
                }
                None
            }
            Command::Audible(bits) => {
                for (t, c) in self.columns.iter_mut().enumerate() {
                    c.audible = bits & bit(t) != 0;
                }
                None
            }
            Command::Metronome(on) => {
                self.metronome = on;
                None
            }
            Command::Pan { track, pan } => {
                if let Some(c) = self.columns.get_mut(track) {
                    c.pan = pan_gains(pan);
                }
                None
            }
            Command::MainPan(pan) => {
                self.main_pan = pan_gains(pan);
                None
            }
            Command::ReturnPan { bus, pan } => {
                if let Some(p) = self.returns.as_mut().and_then(|r| r.pan.get_mut(bus)) {
                    *p = pan_gains(pan);
                }
                None
            }
            Command::Cue { track, on } => {
                if let Some(c) = self.columns.get_mut(track) {
                    c.cue = on;
                }
                None
            }
            Command::Param {
                track,
                index,
                value,
            } => {
                if let Some(c) = self.columns.get_mut(track) {
                    if index < PARAMS {
                        c.base[index] = value;
                        // A locked knob takes it when the lock lets go.
                        if c.locked & (1 << index) == 0 {
                            c.instrument.set_param(index, value);
                        }
                    }
                }
                None
            }
            Command::Note {
                track,
                pitch,
                velocity,
            } => {
                self.play_note(track, pitch, velocity);
                None
            }
            Command::Quantize(q) => {
                self.quantize = q;
                None
            }
            Command::AddTrack { at, track, program } => {
                if self.columns.len() < MAX_TRACKS && at <= self.columns.len() {
                    // Capacity for MAX_TRACKS was set aside at the start.
                    self.columns.insert(at, track.0);
                    self.tracks_moved(at, true);
                } else {
                    let _ = self.trash.push(Trash::Track(track));
                }
                let old = std::mem::replace(&mut self.program, program);
                let _ = self.trash.push(Trash::Program(old));
                None
            }
            Command::RemoveTrack { at, program } => {
                if at < self.columns.len() && self.columns.len() > 1 {
                    let gone = self.columns.remove(at);
                    self.tracks_moved(at, false);
                    let _ = self.trash.push(Trash::Track(NewTrack(gone)));
                    // Its old last place shows nothing.
                    let last = self.columns.len();
                    for s in 0..SCENES {
                        self.monitor.slots[s * MAX_TRACKS + last]
                            .store(SlotState::Empty as u8, Ordering::Relaxed);
                    }
                    self.monitor.progress[last].store((-1.0f32).to_bits(), Ordering::Relaxed);
                    self.monitor.stopping[last].store(false, Ordering::Relaxed);
                    for p in &self.monitor.peaks[last] {
                        p.store(0, Ordering::Relaxed);
                    }
                }
                let old = std::mem::replace(&mut self.program, program);
                let _ = self.trash.push(Trash::Program(old));
                None
            }
            Command::Program(p) => {
                let old = std::mem::replace(&mut self.program, p);
                // A clip whose slot emptied stops at the next launch point.
                for t in 0..self.columns.len() {
                    if let Some((scene, _)) = self.columns[t].playing {
                        if self.program.clip(t, scene).is_none() {
                            self.launch(t, None, now);
                        }
                    }
                }
                // Dropped on the UI thread; if its queue is full, here.
                let _ = self.trash.push(Trash::Program(old));
                None
            }
            Command::Attach { track, slot } => {
                if let Some(c) = self.columns.get_mut(track) {
                    if c.slots.len() < MAX_SLOTS && !c.planar.is_empty() {
                        let at = c.slots.partition_point(|s| s.device < slot.device);
                        c.slots.insert(at, slot);
                    }
                }
                None
            }
            Command::AttachInner {
                track,
                device,
                branch,
                inner,
                slot,
            } => {
                let rack = self.columns.get_mut(track).and_then(|c| {
                    c.slots.iter_mut().find_map(|s| match &mut s.kind {
                        SlotKind::Builtin(crate::devices::Device::Rack(r))
                            if s.device == device =>
                        {
                            Some(r)
                        }
                        _ => None,
                    })
                });
                let left = match rack {
                    Some(r) => r.attach(branch, inner, slot),
                    None => Some(slot),
                };
                // The rack changed while it started: dropped on the UI
                // thread.
                if let Some(s) = left {
                    let _ = self.trash.push(Trash::Device(s));
                }
                None
            }
            Command::Insert { track, at, slot } => {
                self.edit(Edit::Insert { track, at, slot });
                None
            }
            Command::Remove { track, at } => {
                self.edit(Edit::Remove { track, at });
                None
            }
            Command::Replace { track, at, slot } => {
                self.edit(Edit::Replace { track, at, slot });
                None
            }
            Command::Move { track, from, to } => {
                self.edit(Edit::Move { track, from, to });
                None
            }
            Command::Transfer {
                from_track,
                from,
                to_track,
                to,
            } => {
                self.edit(Edit::Transfer {
                    from_track,
                    from,
                    to_track,
                    to,
                });
                None
            }
            Command::Bypass { track, device, on } => {
                if let Some(c) = self.columns.get_mut(track) {
                    for s in c.slots.iter_mut().filter(|s| s.device == device) {
                        s.on = on;
                    }
                }
                None
            }
            Command::DeviceParam {
                track,
                device,
                index,
                value,
            } => {
                if let Some(c) = self.columns.get_mut(track) {
                    for s in c.slots.iter_mut().filter(|s| s.device == device) {
                        if let SlotKind::Builtin(d) = &mut s.kind {
                            d.set(index, value);
                        }
                    }
                }
                None
            }
            Command::Route { track, routing } => {
                if let Some(c) = self.columns.get_mut(track) {
                    let was = c.routing.midi_out;
                    c.routing = routing;
                    if routing.midi_out && !was {
                        c.instrument.all_off();
                        c.push_midi(Midi {
                            frame: 0,
                            data: [0xB0, 123, 0],
                        });
                    } else if was && !routing.midi_out {
                        if let Some(q) = self.midi_out.as_mut() {
                            let _ = q.push(MidiOut {
                                track,
                                data: [0xB0, 123, 0],
                            });
                        }
                    }
                }
                None
            }
            Command::Midi { track, data } => {
                if let Some(c) = self.columns.get_mut(track) {
                    if c.routing.midi_out {
                        if let Some(q) = self.midi_out.as_mut() {
                            let _ = q.push(MidiOut { track, data });
                        }
                    } else if c.plugin_instrument() {
                        c.push_midi(Midi { frame: 0, data });
                    }
                }
                None
            }
        }
    }

    /// Takes `track` off the Arrangement: a Session launch or stop.
    fn leave_arrangement(&mut self, track: usize) {
        let Some(c) = self.columns.get_mut(track) else {
            return;
        };
        if c.arranged {
            c.arranged = false;
            // The Arrangement clip stops on the launch point, or a new
            // clip takes over there.
            if c.playing.is_some_and(|(s, _)| s >= ARRANGED) {
                c.pending = None;
            }
        }
    }

    /// The song's tempo at `beat` from its tempo lane, if it has one.
    pub fn tempo_at(&self, beat: f64) -> Option<f64> {
        self.timeline.tempo_at(beat)
    }

    /// The loop brace's start and end while it's on.
    pub fn brace(&self) -> Option<(f64, f64)> {
        self.timeline.brace.active()
    }

    /// Sets `t`'s Arrangement clip for the block `lo..hi`: the one under
    /// `lo` at once if another is playing, and a switch where the next
    /// one starts or this one ends.
    fn arrange(&mut self, t: usize, lo: f64, hi: f64) {
        let Some(clips) = self.program.arranged.get(t) else {
            return;
        };
        let under = |beat: f64| {
            let i = clips.partition_point(|(a, _)| a.start <= beat);
            let k = i.checked_sub(1)?;
            (beat < clips[k].0.end).then_some(k)
        };
        let play = |k: Option<usize>| k.map(|k| (ARRANGED + k, clips[k].0.launched));
        let now = under(lo);
        let c = &mut self.columns[t];
        if c.playing != play(now) {
            c.pending = Some(Pending {
                from: play(now).map(|(_, l)| l),
                scene: play(now).map(|(s, _)| s),
                at: lo,
            });
            return;
        }
        // Where this clip ends or the next starts.
        let next = match now {
            Some(k) => clips[k].0.end,
            None => {
                let i = clips.partition_point(|(a, _)| a.start <= lo);
                clips.get(i).map_or(f64::INFINITY, |(a, _)| a.start)
            }
        };
        c.pending = (next < hi).then(|| {
            let k = under(next);
            Pending {
                from: play(k).map(|(_, l)| l),
                scene: play(k).map(|(s, _)| s),
                at: next,
            }
        });
    }

    /// Moves `t`'s mixer and devices to its lanes' values at `beat`.
    fn automate(&mut self, t: usize, beat: f64) {
        let Some(lanes) = self.program.lanes.get(t) else {
            return;
        };
        let c = &mut self.columns[t];
        for lane in lanes {
            let Some(v) = lane.value_at(beat) else {
                continue;
            };
            match lane.target {
                Target::Volume => c.gain = crate::control::fader_gain(v),
                Target::Pan => c.pan = pan_gains(v.clamp(0.0, 1.0)),
                Target::Param(index) if index < PARAMS => {
                    c.base[index] = v;
                    if c.locked & (1 << index) == 0 {
                        c.instrument.set_param(index, v);
                    }
                }
                Target::Param(_) => {}
                Target::Device { device, index } => {
                    for s in c.slots.iter_mut().filter(|s| s.device == device) {
                        if let SlotKind::Builtin(d) = &mut s.kind {
                            d.set(index, v);
                        }
                    }
                }
            }
        }
    }

    /// Starts the transport if it's stopped; returns the beat it starts on.
    fn ensure_playing(&mut self, now: f64) -> Option<f64> {
        if self.playing {
            return None;
        }
        self.playing = true;
        self.last_end = None;
        // The studio's own clock starts on bar 1 at once; Link keeps its
        // own beat (the caller passes Link's beat as `now`).
        Some(now)
    }

    fn launch(&mut self, track: usize, scene: Option<usize>, now: f64) {
        let Some(c) = self.columns.get_mut(track) else {
            return;
        };
        if let Some(s) = scene {
            if self.program.clip(track, s).is_none() {
                // An empty slot stops its track, as a scene row does.
                if c.playing.is_none() && c.pending.is_none() {
                    return;
                }
                c.pending = Some(Pending {
                    from: None,
                    scene: None,
                    at: next_launch(now, self.quantize),
                });
                return;
            }
        } else if c.playing.is_none() {
            c.pending = None;
            return;
        }
        c.pending = Some(Pending {
            from: None,
            scene,
            at: next_launch(now, self.quantize),
        });
    }

    /// Renders one block of `out.len()` frames over `span` of the clock,
    /// adding the tracks into `out`.
    pub fn render(&mut self, span: Span, out: &mut [[f32; 2]]) {
        let frames = out.len();
        // Join onto the previous block unless the clock jumped.
        let start = match self.last_end {
            Some(end) if (span.start - end).abs() < 0.25 => end,
            _ => span.start,
        };
        if self
            .last_end
            .is_some_and(|end| (span.start - end).abs() >= 0.25)
        {
            // The song jumped (a locate or the loop brace): Arrangement
            // clips start again from the new place.
            for c in self.columns.iter_mut().filter(|c| c.arranged) {
                if c.playing.is_some_and(|(s, _)| s >= ARRANGED) {
                    c.playing = None;
                }
            }
        }
        let end = span.end.max(start);
        self.last_end = Some(end);
        let beats_per_frame = if end > start {
            (end - start) / frames as f64
        } else {
            span.tempo / 60.0 / 48_000.0
        };
        // Plug-ins have until three quarters of the block's time is gone;
        // one that is later plays its block dry.
        let deadline =
            Instant::now() + Duration::from_secs_f64(frames as f64 / self.rate * self.budget);
        let transport = Transport {
            bpm: span.tempo,
            beat: start,
            playing: self.playing,
        };
        self.ext.fill(0.0);
        if let Some(r) = self.returns.as_mut() {
            for b in &mut r.bufs {
                b[..frames].fill([0.0; 2]);
            }
        }
        for t in 0..self.columns.len() {
            let routing = self.columns[t].routing;
            // Notes going out over MIDI leave the track's own sound quiet,
            // and so does an External Instrument without a MIDI out.
            let plugin = self.columns[t].plugin_instrument()
                || routing.midi_out
                || self.columns[t].external();
            // A plug-in instrument takes the clips' notes even on a track with
            // a MIDI To port, which then gets what the plug-in sends.
            let to_port = routing.midi_out && !self.columns[t].plugin_instrument();
            // Notes to hardware go out early by its latency.
            let ahead = if to_port {
                self.columns[t].ahead_ms() as f64 / 1000.0 * span.tempo / 60.0
            } else {
                0.0
            };
            let mut switch = None;
            let mut from = start;
            if self.playing {
                self.events.clear();
                let (lo, hi) = self.window(t, start + ahead, end + ahead);
                if ahead > 0.0 {
                    from = lo;
                }
                if self.columns[t].arranged {
                    self.arrange(t, lo, hi);
                    self.automate(t, start);
                }
                switch = self.track_events(t, lo, hi, ahead);
                self.events.sort_unstable_by(|a, b| {
                    a.beat
                        .total_cmp(&b.beat)
                        .then_with(|| order(a.kind).cmp(&order(b.kind)))
                });
            } else {
                self.events.clear();
                self.columns[t].events_end = None;
            }
            // The MIDI effects play on their own clock, which keeps
            // running while the transport is stopped.
            let (from, beats_per_frame) = if self.playing && end > start {
                (from, beats_per_frame)
            } else {
                (self.columns[t].fx_beat, span.tempo / 60.0 / self.rate)
            };
            self.midi_effects(t, from, from + frames as f64 * beats_per_frame, span.tempo);
            self.columns[t].fx_beat = from + frames as f64 * beats_per_frame;
            let scratch = &mut self.scratch[..frames];
            scratch.fill([0.0; 2]);
            let mut done = 0;
            for i in 0..self.events.len() {
                let e = self.events[i];
                let at = (((e.beat - from) / beats_per_frame).round() as usize).min(frames);
                if at > done {
                    if !plugin {
                        self.columns[t].instrument.render(&mut scratch[done..at]);
                    }
                    done = at;
                }
                let col = &mut self.columns[t];
                if to_port {
                    let data = match e.kind {
                        Kind::On(p, v) => Some([0x90, p, ((v * 127.0).round() as u8).max(1)]),
                        Kind::Off(p) => Some([0x80, p, 0]),
                        Kind::AllOff => Some([0xB0, 123, 0]),
                        _ => None,
                    };
                    if let (Some(data), Some(q)) = (data, self.midi_out.as_mut()) {
                        let _ = q.push(MidiOut { track: t, data });
                    }
                } else if plugin {
                    let f = at.min(frames.saturating_sub(1)) as u32;
                    match e.kind {
                        Kind::On(p, v) => col.push_midi(Midi::note_on(
                            f,
                            0,
                            p,
                            ((v * 127.0).round() as u8).max(1),
                        )),
                        Kind::Off(p) => col.push_midi(Midi::note_off(f, 0, p)),
                        // All notes off.
                        Kind::AllOff => col.push_midi(Midi {
                            frame: f,
                            data: [0xB0, 123, 0],
                        }),
                        _ => {}
                    }
                }
                match e.kind {
                    Kind::On(..) | Kind::Off(_) if to_port => {}
                    Kind::On(p, v) => col.instrument.note_on(p, v),
                    Kind::Off(p) => col.instrument.note_off(p),
                    Kind::AllOff => col.instrument.all_off(),
                    Kind::Unlock => col.unlock(),
                    Kind::Lock(i) => {
                        let lock = self
                            .program
                            .clip(t, e.scene as usize)
                            .and_then(|c| c.locks.get(i as usize));
                        if let Some(lock) = lock {
                            col.lock(lock);
                        }
                    }
                }
                if let (Some(log), Kind::On(p, _) | Kind::Off(p)) = (&mut self.log, e.kind) {
                    if log.len() < log.capacity() {
                        log.push(Logged {
                            frame: self.frames_done + at as u64,
                            track: t,
                            pitch: p,
                            on: matches!(e.kind, Kind::On(..)),
                            scene: e.scene.min(254) as u8,
                        });
                    }
                }
            }
            if done < frames && !plugin {
                self.columns[t].instrument.render(&mut scratch[done..]);
            }
            if self.columns[t].stretch.is_some() {
                let frame =
                    |beat: f64| (((beat - start) / beats_per_frame).round() as usize).min(frames);
                let now = if self.playing {
                    self.columns[t].playing
                } else {
                    None
                };
                match switch {
                    Some((at, before)) => {
                        let f = frame(at);
                        self.audio_segment(
                            t,
                            before,
                            (start, beats_per_frame),
                            (0, f),
                            span.tempo,
                            (false, true),
                        );
                        self.audio_segment(
                            t,
                            now,
                            (at, beats_per_frame),
                            (f, frames),
                            span.tempo,
                            (true, false),
                        );
                    }
                    None => self.audio_segment(
                        t,
                        now,
                        (start, beats_per_frame),
                        (0, frames),
                        span.tempo,
                        (false, false),
                    ),
                }
                let c = &self.columns[t];
                if c.audio_scene.is_some() {
                    for (o, a) in self.scratch[..frames]
                        .iter_mut()
                        .zip(&c.audio_buf[..frames])
                    {
                        o[0] += a[0];
                        o[1] += a[1];
                    }
                }
            }
            self.listen(t, frames);
            self.run_plugins(t, frames, transport, deadline);
            self.fade_for_edit(t, frames);
            let (gain_was, gain) = (self.columns[t].gain_was, self.columns[t].gain);
            self.columns[t].gain_was = gain;
            let glide = (gain - gain_was) / frames.max(1) as f32;
            let [pl, pr] = self.columns[t].pan;
            let (mut level, target) = {
                let c = &self.columns[t];
                (c.level, if c.audible { 1.0f32 } else { 0.0 })
            };
            let ramp = 1.0 / FADE as f32;
            let (mut peak_l, mut peak_r) = (0.0f32, 0.0f32);
            let ext = match routing.audio_to {
                AudioTo::Ext(first) if (first as usize) < self.out_channels => Some((
                    first as usize,
                    (first as usize + 1).min(self.out_channels - 1),
                )),
                _ => None,
            };
            let ch = self.out_channels;
            let sends = self.columns[t].sends;
            let mut returns = self.returns.as_deref_mut();
            let (mut deck, deck_to, mut deck_mix) = {
                let c = &self.columns[t];
                (c.deck, c.deck_to, c.deck_mix)
            };
            let lane_at = self.lane_at;
            // Cued, it plays in the headphones before its fader and mute,
            // so a muted track can be heard before it comes in.
            if self.columns[t].cue {
                for (x, s) in self.cue[lane_at.min(LANE_FRAMES)..]
                    .iter_mut()
                    .zip(&self.scratch[..frames])
                {
                    x[0] += s[0] * MASTER * pl;
                    x[1] += s[1] * MASTER * pr;
                }
            }
            for (i, (o, s)) in out
                .iter_mut()
                .zip(self.scratch[..frames].iter())
                .enumerate()
            {
                if level != target {
                    level = if level < target {
                        (level + ramp).min(target)
                    } else {
                        (level - ramp).max(target)
                    };
                }
                // Out of one lane before into another; into the asked one
                // once there.
                if deck != deck_to {
                    deck_mix = (deck_mix - ramp).max(0.0);
                    if deck_mix == 0.0 {
                        deck = deck_to;
                    }
                } else if deck.is_some() {
                    deck_mix = (deck_mix + ramp).min(1.0);
                }
                let g = (gain_was + glide * i as f32) * level;
                let (l, r) = (s[0] * g * pl, s[1] * g * pr);
                peak_l = peak_l.max(l.abs());
                peak_r = peak_r.max(r.abs());
                match (routing.audio_to, ext) {
                    (AudioTo::Main, _) => {
                        // On a deck its level is the deck's fader: the
                        // track's own gain is left out, its mute and solo
                        // stay. Its sends still feed the returns.
                        if let Some(lane) = deck.filter(|_| deck_mix > 0.0) {
                            let k = MASTER * deck_mix * level;
                            if let Some(x) = self.lanes[lane].get_mut(lane_at + i) {
                                x[0] += s[0] * k * pl;
                                x[1] += s[1] * k * pr;
                            }
                        }
                        // Moving from one deck's lane to another's, it
                        // doesn't pass through the main mix.
                        let moving = deck.is_some() && deck_to.is_some() && deck != deck_to;
                        let main = if moving { 0.0 } else { 1.0 - deck_mix };
                        o[0] += l * main;
                        o[1] += r * main;
                        if let Some(ret) = returns.as_deref_mut() {
                            for (b, send) in ret.bufs.iter_mut().zip(sends) {
                                if send > 0.0 {
                                    b[i][0] += l * send;
                                    b[i][1] += r * send;
                                }
                            }
                        }
                    }
                    (_, Some((a, b))) => {
                        self.ext[i * ch + a] += l;
                        self.ext[i * ch + b] += r;
                    }
                    _ => {}
                }
            }
            let c = &mut self.columns[t];
            c.level = level;
            (c.deck, c.deck_mix) = (deck, deck_mix);
            // Positive floats order like their bits.
            let [peak_lt, peak_rt] = &self.monitor.peaks[t];
            peak_lt.fetch_max(peak_l.to_bits(), Ordering::Relaxed);
            peak_rt.fetch_max(peak_r.to_bits(), Ordering::Relaxed);
            let [sl, sr] = &self.monitor.surface_peaks[t];
            sl.fetch_max(peak_l.to_bits(), Ordering::Relaxed);
            sr.fetch_max(peak_r.to_bits(), Ordering::Relaxed);
        }
        if let Some(r) = self.returns.as_deref_mut() {
            let [a, b] = &mut r.bufs;
            r.reverb.process(&mut a[..frames]);
            r.delay.process(&mut b[..frames], span.tempo);
            for (bus, buf) in r.bufs.iter().enumerate() {
                let g = r.gain[bus];
                let [gl, gr] = r.pan[bus];
                let mut peak = 0.0f32;
                for (o, x) in out.iter_mut().zip(&buf[..frames]) {
                    let (l, rr) = (x[0] * g * gl, x[1] * g * gr);
                    o[0] += l;
                    o[1] += rr;
                    peak = peak.max(l.abs()).max(rr.abs());
                }
                self.monitor.return_peaks[bus].fetch_max(peak.to_bits(), Ordering::Relaxed);
            }
        }
        if self.metronome && self.playing && end > start {
            self.metronome_clicks(start, beats_per_frame, out);
        } else {
            for o in out.iter_mut() {
                self.click.add(o);
            }
        }
        // Chain edits land between blocks, while their tracks are silent.
        self.fade_in = self.fade_out;
        self.fade_out = 0;
        let mut edits = std::mem::take(&mut self.edits);
        for e in edits.drain(..) {
            self.apply(e);
        }
        self.edits = edits;
        let gain = MASTER * self.main_gain;
        let [ml, mr] = self.main_pan;
        let (mut peak_l, mut peak_r) = (0.0f32, 0.0f32);
        for o in out.iter_mut() {
            o[0] = soft_clip(o[0] * gain * ml);
            o[1] = soft_clip(o[1] * gain * mr);
            peak_l = peak_l.max(o[0].abs());
            peak_r = peak_r.max(o[1].abs());
        }
        let [main_l, main_r] = &self.monitor.main_peak;
        main_l.fetch_max(peak_l.to_bits(), Ordering::Relaxed);
        main_r.fetch_max(peak_r.to_bits(), Ordering::Relaxed);
        let [sl, sr] = &self.monitor.surface_main_peaks;
        sl.fetch_max(peak_l.to_bits(), Ordering::Relaxed);
        sr.fetch_max(peak_r.to_bits(), Ordering::Relaxed);
        self.frames_done += frames as u64;
        self.lane_at += frames;
        self.publish(end, span.tempo);
    }

    /// Adds the metronome's clicks to a block that starts on `start`: one
    /// on each beat, higher on the first of a bar.
    fn metronome_clicks(&mut self, start: f64, beats_per_frame: f64, out: &mut [[f32; 2]]) {
        let mut next = start.ceil();
        for (i, o) in out.iter_mut().enumerate() {
            let beat = start + i as f64 * beats_per_frame;
            if beat >= next {
                self.click.start(next.rem_euclid(4.0) < 0.5, self.rate);
                next += 1.0;
            }
            self.click.add(o);
        }
    }

    /// Adds what comes in to an audio track that is listening: with Monitor
    /// on In always (its clips then quiet), on Auto when it is armed and
    /// plays no clip. A track an External Instrument plays always listens.
    fn listen(&mut self, t: usize, frames: usize) {
        let c = &self.columns[t];
        let external = c.external();
        if c.stretch.is_none() && !external {
            return;
        }
        let r = c.routing;
        let clip = self.playing && c.playing.is_some();
        let listening = match r.monitor {
            // An External Instrument's sound is always what comes in.
            _ if external => true,
            Monitoring::In => true,
            Monitoring::Auto => r.armed && !clip,
            Monitoring::Off => false,
        };
        if !listening {
            return;
        }
        let scratch = &mut self.scratch[..frames];
        if r.monitor == Monitoring::In {
            scratch.fill([0.0; 2]);
        }
        let ch = self.in_channels;
        let Some((first, stereo)) = r.audio_in else {
            return;
        };
        let a = first as usize;
        if a >= ch {
            return;
        }
        let b = if stereo { (a + 1).min(ch - 1) } else { a };
        for (i, s) in scratch.iter_mut().enumerate() {
            s[0] += self.input[i * ch + a];
            s[1] += self.input[i * ch + b];
        }
    }

    /// Runs the track's sound through its plug-ins, in chain order: an
    /// instrument replaces it with what it plays, an effect processes it.
    /// Queues a chain edit: its tracks fade out over the rest of this
    /// block, it lands, and they fade back in, so moving a device doesn't
    /// click.
    fn edit(&mut self, e: Edit) {
        let bits = match &e {
            Edit::Insert { track, .. }
            | Edit::Remove { track, .. }
            | Edit::Replace { track, .. }
            | Edit::Move { track, .. } => bit(*track),
            Edit::Transfer {
                from_track,
                to_track,
                ..
            } => bit(*from_track) | bit(*to_track),
        };
        if self.edits.len() < MAX_EDITS {
            self.fade_out |= bits;
            self.edits.push(e);
        } else {
            self.apply(e);
        }
    }

    /// Fades track `t`'s sound out at the end of the block before a chain
    /// edit, and in at the start of the one after.
    fn fade_for_edit(&mut self, t: usize, frames: usize) {
        let b = bit(t);
        let n = FADE.min(frames);
        if n == 0 {
            return;
        }
        let scratch = &mut self.scratch[..frames];
        if self.fade_in & b != 0 {
            for (k, s) in scratch[..n].iter_mut().enumerate() {
                let g = k as f32 / n as f32;
                s[0] *= g;
                s[1] *= g;
            }
        }
        if self.fade_out & b != 0 {
            for (k, s) in scratch[frames - n..].iter_mut().enumerate() {
                let g = 1.0 - (k + 1) as f32 / n as f32;
                s[0] *= g;
                s[1] *= g;
            }
        }
    }

    /// Makes a chain edit: the devices keep their places in the chain as
    /// numbers, so the ones after an insert or a removal move along.
    fn apply(&mut self, e: Edit) {
        match e {
            Edit::Insert { track, at, slot } => {
                let left = match self.columns.get_mut(track) {
                    Some(c) => {
                        for s in c.slots.iter_mut().filter(|s| s.device >= at) {
                            s.device += 1;
                        }
                        slot.and_then(|slot| c.put(at, slot))
                    }
                    None => slot,
                };
                if let Some(s) = left {
                    let _ = self.trash.push(Trash::Device(s));
                }
            }
            Edit::Remove { track, at } => {
                if let Some(s) = self.columns.get_mut(track).and_then(|c| c.take(at)) {
                    let _ = self.trash.push(Trash::Device(s));
                }
            }
            Edit::Replace { track, at, slot } => {
                let Some(c) = self.columns.get_mut(track) else {
                    if let Some(s) = slot {
                        let _ = self.trash.push(Trash::Device(s));
                    }
                    return;
                };
                let old = c
                    .slots
                    .iter()
                    .position(|s| s.device == at)
                    .map(|i| c.slots.remove(i));
                let left = match slot {
                    Some(mut new) => {
                        if let Some(mut o) = old {
                            if let (
                                SlotKind::Builtin(crate::devices::Device::Rack(from)),
                                SlotKind::Builtin(crate::devices::Device::Rack(to)),
                            ) = (&mut o.kind, &mut new.kind)
                            {
                                to.adopt(from);
                            }
                            let _ = self.trash.push(Trash::Device(o));
                        }
                        c.put(at, new)
                    }
                    None => old,
                };
                if let Some(s) = left {
                    let _ = self.trash.push(Trash::Device(s));
                }
            }
            Edit::Move { track, from, to } => {
                if let Some(c) = self.columns.get_mut(track) {
                    for s in c.slots.iter_mut() {
                        s.device = moved(s.device, from, to);
                    }
                    // Sorting in place, without a buffer.
                    c.slots.sort_unstable_by_key(|s| s.device);
                }
            }
            Edit::Transfer {
                from_track,
                from,
                to_track,
                to,
            } => {
                if to_track >= self.columns.len() {
                    return;
                }
                let taken = self.columns.get_mut(from_track).and_then(|c| c.take(from));
                let c = &mut self.columns[to_track];
                for s in c.slots.iter_mut().filter(|s| s.device >= to) {
                    s.device += 1;
                }
                if let Some(s) = taken.and_then(|slot| c.put(to, slot)) {
                    let _ = self.trash.push(Trash::Device(s));
                }
            }
        }
    }

    fn run_plugins(&mut self, t: usize, frames: usize, transport: Transport, deadline: Instant) {
        // What the plug-ins send (a sequencer's notes) goes to the track's
        // MIDI To port, on its channel.
        let mut sends = if self.columns[t].routing.midi_out {
            self.midi_out.as_mut()
        } else {
            None
        };
        let Column {
            slots,
            midi,
            planar,
            ..
        } = &mut *self.columns[t];
        if slots.is_empty() {
            midi.clear();
            return;
        }
        let scratch = &mut self.scratch[..frames];
        // Plug-in buffers: only a track with plug-in devices has them.
        let quarter = planar.len() / 4;
        let (inl, rest) = planar.split_at_mut(quarter);
        let (inr, rest) = rest.split_at_mut(inl.len());
        let (outl, outr) = rest.split_at_mut(inl.len());
        for slot in slots.iter_mut() {
            let conn = match &mut slot.kind {
                SlotKind::Builtin(d) => {
                    if slot.instrument {
                        // Plays the notes; off, the track is quiet.
                        if slot.on {
                            d.at_beat(transport.beat);
                            d.until(transport.playing, deadline);
                            d.play(midi, scratch, transport.bpm);
                        } else {
                            scratch.fill([0.0; 2]);
                        }
                    } else if slot.on {
                        d.at_beat(transport.beat);
                        d.until(transport.playing, deadline);
                        d.process(scratch, transport.bpm);
                    }
                    continue;
                }
                SlotKind::Plugin(_) if inl.len() < frames => continue,
                SlotKind::Plugin(conn) => conn,
            };
            if slot.instrument {
                inl[..frames].fill(0.0);
                inr[..frames].fill(0.0);
            } else if !slot.on {
                continue;
            } else {
                for (i, s) in scratch.iter().enumerate() {
                    inl[i] = s[0];
                    inr[i] = s[1];
                }
            }
            let left = deadline.saturating_duration_since(Instant::now());
            let events: &[Midi] = if slot.instrument && slot.on {
                midi
            } else {
                &[]
            };
            conn.process_events(
                [&inl[..frames], &inr[..frames]],
                [&mut outl[..frames], &mut outr[..frames]],
                transport,
                events,
                left.max(Duration::from_micros(300)),
            );
            if let (true, Some(q)) = (slot.on, sends.as_mut()) {
                for m in conn.midi_out() {
                    let data = [m.data[0] & 0xF0, m.data[1], m.data[2]];
                    let _ = q.push(MidiOut { track: t, data });
                }
            }
            if slot.instrument && !slot.on {
                // Off: the track is quiet, as in Live.
                scratch.fill([0.0; 2]);
                continue;
            }
            for (i, s) in scratch.iter_mut().enumerate() {
                *s = [outl[i], outr[i]];
            }
        }
        midi.clear();
    }

    /// Runs track `t`'s notes for `lo..hi` (and those played live) through
    /// its MIDI effects, in chain order, leaving what comes out in
    /// `self.events`.
    fn midi_effects(&mut self, t: usize, lo: f64, hi: f64, bpm: f64) {
        use crate::midifx::{push as add, Note};
        let col = &mut self.columns[t];
        if !col.midi_effects() {
            col.live.clear();
            return;
        }
        let (notes, next) = (&mut self.notes_in, &mut self.notes_out);
        notes.clear();
        // The clock jumped (play started or stopped, a relocate): what the
        // effects were holding ends.
        if (lo - col.fx_beat).abs() > 1e-6 {
            add(notes, lo, Note::AllOff);
        }
        // A key tapped and let go within one block would end before it
        // starts (at one beat, the sort below puts a note off first): its
        // release, and the keys after it, wait for the next block.
        let mut started = 0u128;
        let take = col
            .live
            .iter()
            .position(|&(p, v)| {
                let bit = 1u128 << (p & 0x7F);
                let ends_new = v <= 0.0 && started & bit != 0;
                if v > 0.0 {
                    started |= bit;
                }
                ends_new
            })
            .unwrap_or(col.live.len());
        for (p, v) in col.live.drain(..take) {
            add(
                notes,
                lo,
                if v > 0.0 {
                    Note::On(p, v)
                } else {
                    Note::Off(p)
                },
            );
        }
        // The clock's own events (knob locks) stay as they are.
        let mut kept = 0;
        for i in 0..self.events.len() {
            let e = self.events[i];
            let note = match e.kind {
                Kind::On(p, v) => Note::On(p, v),
                Kind::Off(p) => Note::Off(p),
                Kind::AllOff => Note::AllOff,
                Kind::Lock(_) | Kind::Unlock => {
                    self.events[kept] = e;
                    kept += 1;
                    continue;
                }
            };
            add(notes, e.beat.max(lo), note);
        }
        self.events.truncate(kept);
        for slot in col.slots.iter_mut().filter(|s| s.on) {
            if let SlotKind::Builtin(d) = &mut slot.kind {
                if d.is_midi_effect() {
                    next.clear();
                    d.run_notes(notes, next, hi, bpm);
                    std::mem::swap(notes, next);
                }
            }
        }
        for n in notes.iter() {
            let kind = match n.note {
                Note::On(p, v) => Kind::On(p, v),
                Note::Off(p) => Kind::Off(p),
                Note::AllOff => Kind::AllOff,
            };
            if self.events.len() < self.events.capacity() {
                self.events.push(Event {
                    beat: n.beat,
                    kind,
                    scene: 254,
                });
            }
        }
        // In place: a stable sort would allocate.
        self.events.sort_unstable_by(|a, b| {
            a.beat
                .total_cmp(&b.beat)
                .then_with(|| order(a.kind).cmp(&order(b.kind)))
        });
    }

    /// The beats a track's events come from this block, `lo..hi`, joined
    /// onto where its last block's ended, so no note plays twice or goes
    /// missing when an External Instrument's latency or the tempo moves
    /// the window. A jump of the clock starts afresh.
    fn window(&mut self, t: usize, lo: f64, hi: f64) -> (f64, f64) {
        let c = &mut self.columns[t];
        let lo = match c.events_end {
            Some(e) if (lo - e).abs() < 0.25 => e,
            _ => lo,
        };
        let hi = hi.max(lo);
        c.events_end = Some(hi);
        (lo, hi)
    }

    /// `ahead`: how far `lo..hi` runs ahead of the clock. A clip that
    /// starts at once still starts on the clock's beat, its first notes
    /// going out as soon as they can.
    /// Collects `track`'s note events in [`lo`, `hi`) into `self.events`,
    /// switching clips at a pending launch point.
    /// Returns the switch, if there was one: its beat and the clip that
    /// played before it.
    fn track_events(
        &mut self,
        t: usize,
        lo: f64,
        hi: f64,
        ahead: f64,
    ) -> Option<(f64, Option<(usize, f64)>)> {
        let mut from = lo;
        let mut switch = None;
        if let Some(p) = self.columns[t].pending {
            if p.at < hi {
                let at = p.at.max(lo - ahead);
                self.clip_events(t, from, at);
                // Every sounding note ends on the switch.
                let c = &mut self.columns[t];
                for h in &c.held[..c.held_len] {
                    push(&mut self.events, at, Kind::Off(h.pitch), 255);
                }
                c.held_len = 0;
                push(&mut self.events, at, Kind::AllOff, 255);
                push(&mut self.events, at, Kind::Unlock, 255);
                switch = Some((at, c.playing));
                c.playing = p.scene.map(|s| (s, p.from.unwrap_or(at)));
                c.pending = None;
                from = at;
            }
        }
        self.clip_events(t, from, hi);
        switch
    }

    /// Plays `t`'s audio clip over beats `from..to`, frames `f0..f1` of
    /// the block; `fade_in`/`fade_out` when the clip starts or stops there.
    #[allow(clippy::too_many_arguments)]
    fn audio_segment(
        &mut self,
        t: usize,
        playing: Option<(usize, f64)>,
        from: (f64, f64),
        frames: (usize, usize),
        tempo: f64,
        fades: (bool, bool),
    ) {
        let (from, beats_per_frame) = from;
        let (f0, f1) = frames;
        let placed = playing
            .and_then(|(s, _)| self.program.placed(t, s))
            .copied();
        let c = &mut self.columns[t];
        let Some(stretch) = c.stretch.as_mut() else {
            return;
        };
        let clip = playing.and_then(|(s, at)| Some((s, at, self.program.clip(t, s)?)));
        let Some((scene, launched, clip)) = clip else {
            stretch.stop();
            c.audio_scene = None;
            return;
        };
        let (Some(a), true) = (clip.audio.as_ref(), clip.beats > 0.0) else {
            return;
        };
        let (audio, stream) = (a.data.as_deref(), a.stream.as_deref());
        let rate = match (audio, stream) {
            (Some(d), _) => d.sample_rate as f64,
            (None, Some(s)) => s.sample_rate as f64,
            (None, None) => return,
        };
        if f1 <= f0 {
            return;
        }
        if c.audio_scene != Some(scene) {
            stretch.stop();
            c.audio_scene = Some(scene);
        }
        let pos = (from - launched).max(0.0).rem_euclid(clip.beats);
        let (sec, per) = a.seconds(a.start + pos, tempo);
        let (lo, _) = a.seconds(a.start, tempo);
        let (hi, _) = a.seconds(a.start + clip.beats, tempo);
        let speed = (per * tempo / 60.0).clamp(0.25, 4.0);
        let buf = &mut c.audio_buf[f0..f1];
        buf.fill([0.0; 2]);
        let looping = Some((lo * rate, hi * rate));
        match (audio, stream) {
            (Some(d), _) => {
                stretch.render(d, sec * rate, speed, rate / self.rate, 1.0, looping, buf)
            }
            (None, Some(s)) => {
                // The loader keeps the stretch from here on decoded.
                s.play_from(sec * rate);
                stretch.render(s, sec * rate, speed, rate / self.rate, 1.0, looping, buf);
            }
            (None, None) => {}
        }
        let n = buf.len();
        let ramp = FADE.min(n);
        for (i, f) in buf.iter_mut().enumerate() {
            let mut g = a.gain;
            if let Some(p) = &placed {
                g *= p.fade(from + i as f64 * beats_per_frame);
            }
            if fades.0 && i < ramp {
                g *= i as f32 / ramp as f32;
            }
            if fades.1 && i >= n - ramp {
                g *= (n - i) as f32 / ramp as f32;
            }
            f[0] *= g;
            f[1] *= g;
        }
    }

    fn clip_events(&mut self, t: usize, lo: f64, hi: f64) {
        if hi <= lo {
            return;
        }
        let c = &mut self.columns[t];
        // Note-offs due in this stretch.
        let mut i = 0;
        while i < c.held_len {
            if c.held[i].off < hi {
                push(
                    &mut self.events,
                    c.held[i].off.max(lo),
                    Kind::Off(c.held[i].pitch),
                    255,
                );
                c.held_len -= 1;
                c.held[i] = c.held[c.held_len];
            } else {
                i += 1;
            }
        }
        let Some((scene, launched)) = c.playing else {
            return;
        };
        let Some(clip) = self.program.clip(t, scene) else {
            return;
        };
        if clip.beats <= 0.0 {
            return;
        }
        let first = ((lo - launched) / clip.beats).floor().max(0.0) as i64;
        let last = ((hi - launched) / clip.beats).floor() as i64;
        for k in first..=last {
            let base = launched + k as f64 * clip.beats;
            for (i, l) in clip.locks.iter().enumerate() {
                let at = base + l.start;
                if at >= hi {
                    break;
                }
                if at >= lo {
                    push(&mut self.events, at, Kind::Lock(i as u16), scene as u16);
                }
            }
            for n in &clip.notes {
                let on = base + n.start;
                if on < lo {
                    continue;
                }
                if on >= hi {
                    break;
                }
                if n.chance < 1.0 && c.roll() >= n.chance {
                    continue;
                }
                // Notes are cut at the loop's end.
                let off = on + n.length.min(clip.beats - n.start);
                push(
                    &mut self.events,
                    on,
                    Kind::On(n.pitch, n.velocity),
                    scene as u16,
                );
                if off < hi {
                    push(&mut self.events, off, Kind::Off(n.pitch), scene as u16);
                } else if c.held_len < MAX_HELD {
                    c.held[c.held_len] = Held {
                        pitch: n.pitch,
                        off,
                    };
                    c.held_len += 1;
                }
            }
        }
    }

    fn publish(&self, beat: f64, tempo: f64) {
        let m = &self.monitor;
        m.beat.store(beat.to_bits(), Ordering::Relaxed);
        m.tempo.store(tempo.to_bits(), Ordering::Relaxed);
        m.playing.store(self.playing, Ordering::Relaxed);
        let arranged = self
            .columns
            .iter()
            .enumerate()
            .filter(|(_, c)| c.arranged)
            .fold(0, |m, (t, _)| m | bit(t));
        m.arranged.store(arranged, Ordering::Relaxed);
        for (t, c) in self.columns.iter().enumerate() {
            for s in 0..SCENES {
                let state = if c.playing.map(|(p, _)| p) == Some(s) {
                    SlotState::Playing
                } else if c.pending.and_then(|p| p.scene) == Some(s) {
                    SlotState::Queued
                } else if self.program.clip(t, s).is_some() {
                    SlotState::Stopped
                } else {
                    SlotState::Empty
                };
                m.slots[s * MAX_TRACKS + t].store(state as u8, Ordering::Relaxed);
            }
            let progress = match c.playing {
                Some((s, at)) => match self.program.clip(t, s) {
                    Some(clip) if clip.beats > 0.0 && beat >= at => {
                        (((beat - at) / clip.beats).fract()) as f32
                    }
                    _ => 0.0,
                },
                None => -1.0,
            };
            m.progress[t].store(progress.to_bits(), Ordering::Relaxed);
            let stage = c
                .playing
                .and_then(|(s, at)| {
                    let clip = self.program.clip(t, s)?;
                    let pos = (beat - at).max(0.0).rem_euclid(clip.beats.max(1e-9));
                    clip.stage_starts
                        .iter()
                        .rev()
                        .find(|(start, _)| *start <= pos)
                        .map(|(_, i)| *i)
                })
                .unwrap_or(255);
            m.stages[t].store(stage, Ordering::Relaxed);
            m.stopping[t].store(
                c.pending.is_some_and(|p| p.scene.is_none()),
                Ordering::Relaxed,
            );
        }
    }
}

/// What the clock should do after a command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ClockChange {
    /// The transport started on this beat.
    Start(f64),
    Stop,
    Tempo(f64),
    /// The song position moves to this beat.
    Locate(f64),
}

fn push(events: &mut Vec<Event>, beat: f64, kind: Kind, scene: u16) {
    // Never grow on the audio thread: a block with more events than this
    // loses the rest.
    if events.len() < events.capacity() {
        events.push(Event { beat, kind, scene });
    }
}

/// Note-offs before all-offs before note-ons at the same beat, so a note
/// that ends where it starts again plays.
fn order(kind: Kind) -> u8 {
    match kind {
        Kind::Off(_) => 0,
        Kind::AllOff | Kind::Unlock => 1,
        Kind::Lock(_) => 2,
        Kind::On(..) => 3,
    }
}

#[inline]
/// Left and right gains for a pan knob at `pan` (0..1): equal power, and
/// unity in both channels at the centre.
fn pan_gains(pan: f32) -> [f32; 2] {
    let angle = pan.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
    let root2 = std::f32::consts::SQRT_2;
    [angle.cos() * root2, angle.sin() * root2]
}

fn soft_clip(x: f32) -> f32 {
    if x.abs() < 0.8 {
        x
    } else {
        x.signum() * (0.8 + 0.2 * ((x.abs() - 0.8) / 0.2).tanh())
    }
}

/// A leader's clock for one block: see [`Studio::process_following`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lead {
    /// The beat the block's first frame is heard on (bar 1 = beat 0, four
    /// beats a bar, as Link's quantum).
    pub beat: f64,
    /// Beats per minute over the block.
    pub tempo: f64,
}

/// The engine with its clock and command queue: what the audio callback
/// (or the offline check) runs.
pub struct Studio {
    pub engine: Engine,
    pub clock: Clock,
    pub link: Option<crate::link::LinkClock>,
    commands: rtrb::Consumer<Command>,
    pub monitor: Arc<Monitor>,
    rate: f64,
    /// The sound card input, interleaved, from its own stream.
    input: Option<rtrb::Consumer<f32>>,
    /// Where play starts (the own clock): bar 1 unless located elsewhere.
    home: f64,
}

/// The UI's ends of the queues.
pub struct Remote {
    pub commands: rtrb::Producer<Command>,
    pub trash: rtrb::Consumer<Trash>,
    pub monitor: Arc<Monitor>,
    /// Notes for the tracks' MIDI To ports.
    pub midi_out: rtrb::Consumer<MidiOut>,
}

impl Studio {
    pub fn new(tracks: &[Track], rate: f64, tempo: f64) -> (Studio, Remote) {
        let monitor = Arc::new(Monitor::new());
        let (cmd_tx, cmd_rx) = rtrb::RingBuffer::new(256);
        // Room for a burst of edits from Push between UI timer ticks.
        let (trash_tx, trash_rx) = rtrb::RingBuffer::new(64);
        let mut engine = Engine::new(tracks, rate, monitor.clone(), trash_tx);
        let (midi_tx, midi_rx) = rtrb::RingBuffer::new(1024);
        engine.midi_out = Some(midi_tx);
        let mut clock = Clock::new(rate, tempo);
        clock.set_tempo(tempo);
        monitor.tempo.store(tempo.to_bits(), Ordering::Relaxed);
        (
            Studio {
                engine,
                clock,
                link: None,
                commands: cmd_rx,
                monitor: monitor.clone(),
                rate,
                input: None,
                home: 0.0,
            },
            Remote {
                commands: cmd_tx,
                trash: trash_rx,
                monitor,
                midi_out: midi_rx,
            },
        )
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// For offline renders (exports, freezing): plug-in helpers get as
    /// long as they need for each block instead of playing it dry when
    /// late, since blocks come faster than real time.
    pub fn patient(&mut self) {
        self.engine.budget = 1_000.0;
    }

    /// Takes `channels` of sound card input from `ring` (interleaved), as
    /// an input stream fills it.
    pub fn set_input(&mut self, ring: rtrb::Consumer<f32>, channels: usize) {
        self.engine.set_inputs(channels);
        self.input = Some(ring);
    }

    /// Takes no input (until [`Studio::set_input`]).
    pub fn clear_input(&mut self) {
        self.input = None;
        self.engine.in_channels = 0;
    }

    /// Moves a block of input from the ring to the engine. Short of input,
    /// the rest is silence; with more than a few blocks waiting, the oldest
    /// go, so the input never lags behind.
    fn take_input(&mut self, frames: usize) {
        let Some(ring) = self.input.as_mut() else {
            return;
        };
        let ch = self.engine.in_channels;
        if ch == 0 {
            return;
        }
        let want = frames * ch;
        let extra = ring.slots().saturating_sub(want * 4);
        // Whole frames only, so the channels stay in place.
        let extra = extra - extra % ch;
        if extra > 0 {
            if let Ok(c) = ring.read_chunk(extra) {
                c.commit_all();
            }
        }
        let n = ring.slots().min(want);
        let n = n - n % ch;
        let buf = &mut self.engine.input[..want];
        if let Ok(c) = ring.read_chunk(n) {
            let (a, b) = c.as_slices();
            buf[..a.len()].copy_from_slice(a);
            buf[a.len()..a.len() + b.len()].copy_from_slice(b);
            c.commit_all();
        }
        buf[n..].fill(0.0);
    }

    /// Renders `out` (stereo frames), cutting it into blocks of at most
    /// [`MAX_BLOCK`].
    pub fn process(&mut self, out: &mut [[f32; 2]]) {
        // Tails decay to zero rather than lingering in denormals, which
        // cost far more CPU (only this thread's flags; cheap to repeat).
        opendj_engine::dsp::flush_denormals();
        out.fill([0.0; 2]);
        self.engine.clear_lanes(out.len());
        for chunk in out.chunks_mut(MAX_BLOCK) {
            self.block(chunk);
        }
    }

    /// Renders `out` following a leader's clock (openDJ's master, for the
    /// Session deck) instead of the studio's own or Link: `lead` is the
    /// beat `out`'s first frame is heard on, and the tempo over it. The
    /// tempo commands the studio gets change nothing while it follows.
    pub fn process_following(&mut self, out: &mut [[f32; 2]], lead: Lead) {
        opendj_engine::dsp::flush_denormals();
        out.fill([0.0; 2]);
        self.engine.clear_lanes(out.len());
        let per_frame = lead.tempo / 60.0 / self.rate;
        let mut beat = lead.beat;
        for chunk in out.chunks_mut(MAX_BLOCK) {
            let end = beat + chunk.len() as f64 * per_frame;
            self.block_led(
                chunk,
                Some(Span {
                    start: beat,
                    end,
                    tempo: lead.tempo,
                }),
            );
            beat = end;
        }
    }

    fn block(&mut self, out: &mut [[f32; 2]]) {
        self.block_led(out, None);
    }

    /// One block, on `lead`'s beats when given, else Link's or our own.
    fn block_led(&mut self, out: &mut [[f32; 2]], lead: Option<Span>) {
        let frames = out.len();
        let led = lead.is_some();
        let linked = lead.or_else(|| self.link.as_mut().and_then(|l| l.begin(frames)));
        // Commands land at the start of the block.
        let now = match &linked {
            Some(s) => s.start,
            // Stopped, the own clock waits where play starts.
            None if !self.engine.playing() => self.home,
            None => self.clock.beat_now(),
        };
        while let Ok(cmd) = self.commands.pop() {
            match self.engine.command(cmd, now) {
                Some(ClockChange::Start(beat)) => {
                    if linked.is_none() {
                        // Play starts now from there.
                        self.clock.locate(beat);
                    }
                }
                Some(ClockChange::Stop) => {
                    if linked.is_none() {
                        // The next play starts where this one did.
                        self.clock.locate(self.home);
                    }
                }
                Some(ClockChange::Locate(beat)) => {
                    if linked.is_none() {
                        if !self.engine.playing() {
                            self.home = beat;
                        }
                        self.clock.locate(beat);
                    }
                }
                Some(ClockChange::Tempo(_)) if led => {}
                Some(ClockChange::Tempo(bpm)) => {
                    let bpm = bpm.clamp(40.0, 250.0);
                    self.clock.set_tempo(bpm);
                    if let Some(l) = self.link.as_mut() {
                        l.set_tempo(bpm);
                    }
                }
                None => {}
            }
        }
        if linked.is_none() && self.engine.playing() {
            let beat = self.clock.beat_now();
            if let Some(bpm) = self.engine.tempo_at(beat) {
                if (bpm - self.clock.tempo()).abs() > 1e-6 {
                    self.clock.set_tempo(bpm);
                }
            }
            // Playing over the loop brace's end goes back to its start,
            // to the frame.
            if let Some((from, to)) = self.engine.brace() {
                let per_frame = self.clock.tempo() / 60.0 / self.rate;
                let ends = beat + frames as f64 * per_frame;
                if beat < to && ends > to + 1e-9 {
                    let n = (((to - beat) / per_frame).round() as usize).min(frames);
                    if n > 0 {
                        let span = self.clock.advance(n);
                        self.take_input(n);
                        self.engine.render(span, &mut out[..n]);
                    }
                    self.clock.locate(from);
                    if n < frames {
                        let span = self.clock.advance(frames - n);
                        self.take_input(frames - n);
                        self.engine.render(span, &mut out[n..]);
                    }
                    return;
                }
            }
        }
        let span = match linked {
            Some(s) => {
                // Keep the own clock where Link is, for when Link goes off.
                self.clock.advance(frames);
                self.clock.sync(s.end, s.tempo);
                s
            }
            None => {
                if self.engine.playing() {
                    self.clock.advance(frames)
                } else {
                    let b = self.clock.beat_now();
                    Span {
                        start: b,
                        end: b,
                        tempo: self.clock.tempo(),
                    }
                }
            }
        };
        self.take_input(frames);
        self.engine.render(span, out);
    }
}

impl Clock {
    /// The beat the next block starts on.
    pub fn beat_now(&self) -> f64 {
        self.beat_at(self.frame)
    }

    /// Puts the clock on `beat` at `tempo` from now: after a block Link
    /// timed, so the clock carries on from Link's beat if Link goes off.
    fn sync(&mut self, beat: f64, tempo: f64) {
        self.tempo = tempo;
        self.anchor_frame = self.frame;
        self.anchor_beat = beat;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{Clip, Note};

    fn one_note_set() -> Vec<Track> {
        let clip = |name: &str, pitch: u8| {
            Some(Clip::new(
                name,
                4.0,
                vec![Note {
                    start: 0.0,
                    length: 0.5,
                    pitch,
                    velocity: 1.0,
                    chance: 1.0,
                    muted: false,
                }],
            ))
        };
        let mut slots = vec![None; SCENES];
        slots[0] = clip("a", 60);
        slots[1] = clip("b", 62);
        let mut tracks = vec![Track::new("Lead", Sound::Lead, slots)];
        for _ in 1..TRACKS {
            tracks.push(Track::new("Empty", Sound::Lead, vec![None; SCENES]));
        }
        tracks
    }

    const RATE: f64 = 48_000.0;
    const BLOCK: usize = 256;

    /// Runs `studio` for `blocks` blocks.
    fn run(studio: &mut Studio, blocks: usize) {
        let mut out = vec![[0.0; 2]; BLOCK];
        for _ in 0..blocks {
            studio.process(&mut out);
        }
    }

    fn frames_per_beat(tempo: f64) -> f64 {
        RATE * 60.0 / tempo
    }

    #[test]
    fn launch_points() {
        assert_eq!(next_launch(5.5, Quantize::Bar), 8.0);
        assert_eq!(next_launch(8.0, Quantize::Bar), 8.0);
        assert_eq!(next_launch(8.0 + 1e-12, Quantize::Bar), 8.0);
        assert_eq!(next_launch(5.5, Quantize::Beat), 6.0);
        assert_eq!(next_launch(5.5, Quantize::Off), 5.5);
    }

    #[test]
    fn first_launch_starts_at_once_and_loops() {
        let (mut s, mut r) = Studio::new(&one_note_set(), RATE, 120.0);
        s.engine.keep_log(64);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        // Three bars at 120 BPM = 6 seconds.
        run(&mut s, (6.0 * RATE) as usize / BLOCK + 1);
        let ons: Vec<u64> = s
            .engine
            .log()
            .iter()
            .filter(|e| e.on)
            .map(|e| e.frame)
            .collect();
        let bar = (4.0 * frames_per_beat(120.0)) as u64;
        assert_eq!(&ons[..3], &[0, bar, 2 * bar]);
    }

    /// An External Instrument's notes go out its latency early, and its
    /// sound comes in from the sound card in place of the built-in one.
    #[test]
    fn external_instrument_sends_early_and_plays_its_input() {
        let mut set = one_note_set();
        set[0].io.midi_to = Some(("Synth".into(), 0));
        set[0].io.audio_in = Some((0, false));
        set[0].devices = vec![crate::clip::DeviceInfo {
            name: "External Instrument".into(),
            kind: "Live".into(),
            on: true,
            plugin: None,
            builtin: Some(crate::devices::Settings::External(
                crate::devices::ExternalSettings {
                    latency_ms: 100.0,
                    ..Default::default()
                },
            )),
        }];
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        s.engine.keep_log(64);
        let (mut tx, rx) = rtrb::RingBuffer::new(BLOCK * 8);
        s.set_input(rx, 1);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        let mut out = vec![[0.0; 2]; BLOCK];
        let mut loud = 0.0f32;
        for _ in 0..(9.0 * frames_per_beat(120.0)) as usize / BLOCK {
            for _ in 0..BLOCK {
                tx.push(0.25).ok();
            }
            s.process(&mut out);
            loud = loud.max(r.monitor.take_peak(0));
        }
        let ons: Vec<u64> = s
            .engine
            .log()
            .iter()
            .filter(|e| e.on)
            .map(|e| e.frame)
            .collect();
        // The first note starts at once; the next ones a bar later, less
        // 100 ms (0.2 beats at 120).
        let fpb = frames_per_beat(120.0);
        assert_eq!(ons[0], 0, "{ons:?}");
        for (got, want) in ons[1..].iter().zip([3.8 * fpb, 7.8 * fpb]) {
            assert!(got.abs_diff(want as u64) <= BLOCK as u64, "{ons:?}");
        }
        assert_eq!(ons.len(), 3, "{ons:?}");
        // The input sounds through the track.
        assert!(loud > 0.1, "peak {loud}");
    }

    #[test]
    fn following_a_leader_launches_on_its_bar() {
        let (mut s, mut r) = Studio::new(&one_note_set(), RATE, 120.0);
        s.engine.keep_log(64);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        // The leader is on beat 1.5 at 126 BPM; the studio's own 120 and a
        // tempo command are ignored.
        r.commands.push(Command::Tempo(90.0)).ok();
        let tempo = 126.0;
        let mut beat = 1.5;
        let mut out = vec![[0.0; 2]; BLOCK];
        for _ in 0..(8.0 * frames_per_beat(tempo)) as usize / BLOCK {
            s.process_following(&mut out, Lead { beat, tempo });
            beat += BLOCK as f64 * tempo / 60.0 / RATE;
        }
        let ons: Vec<u64> = s
            .engine
            .log()
            .iter()
            .filter(|e| e.on)
            .map(|e| e.frame)
            .collect();
        // Bar 2 (beat 4) is 2.5 beats in, then a bar later.
        let fpb = frames_per_beat(tempo);
        for (got, want) in ons.iter().zip([2.5 * fpb, 6.5 * fpb]) {
            assert!(got.abs_diff(want.round() as u64) <= 1, "{ons:?}");
        }
        assert_eq!(ons.len(), 2, "{ons:?}");
    }

    #[test]
    fn launch_waits_for_the_bar_to_the_sample() {
        let (mut s, mut r) = Studio::new(&one_note_set(), RATE, 124.0);
        s.engine.keep_log(64);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        let fpb = frames_per_beat(124.0);
        // Run to beat 5.5, then launch scene b.
        run(&mut s, (5.5 * fpb) as usize / BLOCK);
        r.commands.push(Command::Launch { track: 0, scene: 1 }).ok();
        run(&mut s, (4.0 * fpb) as usize / BLOCK);
        let b_on = s
            .engine
            .log()
            .iter()
            .find(|e| e.on && e.pitch == 62)
            .expect("b played")
            .frame;
        let want = (8.0 * fpb).round() as u64;
        assert!(b_on.abs_diff(want) <= 1, "{b_on} vs {want}");
        // a's note was not left hanging, and a stopped playing on the switch.
        assert_eq!(r.monitor.slot(0, 1), SlotState::Playing);
        assert_eq!(r.monitor.slot(0, 0), SlotState::Stopped);
    }

    #[test]
    fn stop_waits_for_the_bar_and_releases_notes() {
        let mut set = one_note_set();
        // A note held across the whole bar.
        set[0].slots[0].as_mut().unwrap().notes[0].length = 4.0;
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        s.engine.keep_log(64);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        run(&mut s, 10);
        r.commands.push(Command::Stop(0)).ok();
        run(&mut s, 2);
        assert!(r.monitor.stopping(0));
        run(&mut s, (4.0 * frames_per_beat(120.0)) as usize / BLOCK);
        assert!(!r.monitor.stopping(0));
        assert_eq!(r.monitor.progress(0), -1.0);
        let log = s.engine.log();
        let on = log.iter().filter(|e| e.on).count();
        let off = log.iter().filter(|e| !e.on).count();
        assert_eq!(on, 1);
        assert_eq!(off, 1, "the held note got its note-off");
    }

    #[test]
    fn scene_stops_tracks_with_an_empty_slot() {
        let mut set = one_note_set();
        set[1].slots[0] = set[0].slots[0].clone();
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        r.commands.push(Command::Scene(0)).ok();
        run(&mut s, 4);
        assert_eq!(r.monitor.slot(1, 0), SlotState::Playing);
        // Scene 2 has a clip on track 0 only.
        r.commands.push(Command::Scene(1)).ok();
        run(&mut s, (4.0 * frames_per_beat(120.0)) as usize / BLOCK + 1);
        assert_eq!(r.monitor.slot(0, 1), SlotState::Playing);
        assert_eq!(r.monitor.progress(1), -1.0, "track 2 stopped");
    }

    #[test]
    fn tempo_change_keeps_the_beat_continuous() {
        let mut c = Clock::new(RATE, 120.0);
        let a = c.advance(1000);
        c.set_tempo(90.0);
        let b = c.advance(1000);
        assert!((a.end - b.start).abs() < 1e-12);
        assert!((b.end - b.start - 1000.0 * 90.0 / 60.0 / RATE).abs() < 1e-12);
    }

    #[test]
    fn programs_swap_and_go_back_to_be_dropped() {
        let set = one_note_set();
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        run(&mut s, 4);
        // A new program without clip a: the track stops on the next bar.
        let mut edited = set.clone();
        edited[0].slots[0] = None;
        r.commands
            .push(Command::Program(Program::compile(&edited)))
            .ok();
        run(&mut s, 2);
        assert!(r.trash.pop().is_ok(), "old program came back");
        assert!(r.monitor.stopping(0));
    }

    #[test]
    fn stage_clips_lock_knobs_and_play_by_chance() {
        use crate::steps::{Stages, STAGES};
        let mut st = Stages::default();
        for s in st.stages.iter_mut() {
            s.gates = 1;
        }
        st.stages[1].locks[0] = Some(1.0);
        st.stages[2].chance = 0.0;
        let mut set = one_note_set();
        set[0].slots[0] = Some(st.clip("Steps", set[0].sound, &crate::scale::Key::default()));
        let (mut studio, mut r) = Studio::new(&set, 48_000.0, 120.0);
        studio.engine.keep_log(256);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        // Half a beat per stage at 120 BPM: into the last stage, once.
        run(
            &mut studio,
            (3.75 * frames_per_beat(120.0) / BLOCK as f64) as usize,
        );
        let ons = studio
            .engine
            .log()
            .iter()
            .filter(|l| l.on && l.track == 0)
            .count();
        // Every stage but the one at chance 0.
        assert_eq!(ons, STAGES - 1);
        let c = &studio.engine.columns[0];
        assert_eq!(c.locked, 0, "the lock let go after stage 2");
    }

    #[test]
    fn audio_clips_follow_the_tempo_and_keep_their_key() {
        use crate::clip::AudioClip;
        // Four seconds of 440 Hz, recorded at 120 BPM (half a second a beat).
        let rate = 48_000.0;
        let frames: Vec<[f32; 2]> = (0..4 * 48_000)
            .map(|i| {
                let v = (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5;
                [v, v]
            })
            .collect();
        let mut clip = Clip::new("take", 8.0, Vec::new());
        clip.audio = Some(AudioClip {
            path: "take.wav".into(),
            stream: None,
            data: Some(Arc::new(opendj_engine::track::Audio::from_frames(
                48_000, frames,
            ))),
            warp: vec![(0.0, 0.0), (1.0, 0.5)],
            start: 0.0,
            gain: 1.0,
        });
        let mut slots = vec![None; SCENES];
        slots[0] = Some(clip);
        let set = vec![Track::new("Mic", Sound::Audio, slots)];
        // Played at 100 BPM: slower, same pitch.
        let (mut studio, mut r) = Studio::new(&set, rate, 100.0);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        let mut out = vec![[0.0f32; 2]; BLOCK];
        let mut heard = Vec::new();
        for _ in 0..(rate as usize * 2 / BLOCK) {
            studio.process(&mut out);
            heard.extend(out.iter().map(|f| f[0]));
        }
        // The second second: steady, about 440 crossings up a second.
        let second = &heard[rate as usize..2 * rate as usize];
        let ups = second
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        assert!((425..=455).contains(&ups), "{ups} cycles a second");
        let loud = second.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(loud > 0.2, "peak {loud}");
        // Two seconds at 100 BPM is 3.33 beats of the clip's 8.
        assert!((studio.monitor.progress(0) - 3.33 / 8.0).abs() < 0.02);
    }

    #[test]
    fn input_is_heard_as_monitor_and_arm_say() {
        let set = vec![Track::new("Mic", Sound::Audio, vec![None; SCENES])];
        let (mut studio, mut r) = Studio::new(&set, 48_000.0, 120.0);
        let (mut tx, rx) = rtrb::RingBuffer::new(BLOCK * 2 * 8);
        studio.set_input(rx, 2);
        studio.engine.set_outputs(4);
        let mut out = vec![[0.0f32; 2]; BLOCK];
        // A block of input 1 at a quarter, input 2 silent; what comes out.
        let mut play = |studio: &mut Studio, routing: Option<Routing>| {
            if let Some(routing) = routing {
                r.commands.push(Command::Route { track: 0, routing }).ok();
            }
            for _ in 0..BLOCK {
                tx.push(0.25).ok();
                tx.push(0.0).ok();
            }
            studio.process(&mut out);
            let ext = studio.engine.ext(BLOCK);
            (
                out[BLOCK / 2],
                [ext[BLOCK / 2 * 4 + 2], ext[BLOCK / 2 * 4 + 3]],
            )
        };
        let base = Routing::from(&set[0].io);
        assert_eq!(base.monitor, Monitoring::Auto);
        let (main, _) = play(&mut studio, None);
        assert_eq!(main, [0.0, 0.0], "Auto and not armed: quiet");
        let armed = Routing {
            armed: true,
            ..base
        };
        let (main, _) = play(&mut studio, Some(armed));
        assert!(
            main[0] > 0.05 && (main[0] - main[1]).abs() < 1e-6,
            "{main:?}"
        );
        let off = Routing {
            monitor: Monitoring::Off,
            ..armed
        };
        assert_eq!(play(&mut studio, Some(off)).0, [0.0, 0.0]);
        let ext = Routing {
            monitor: Monitoring::In,
            armed: false,
            audio_to: AudioTo::Ext(2),
            ..base
        };
        let (main, ext) = play(&mut studio, Some(ext));
        assert_eq!(main, [0.0, 0.0], "sent to outputs 3/4, not Main");
        assert!(ext[0] > 0.05 && ext[1] > 0.05, "{ext:?}");
    }

    #[test]
    fn midi_to_sends_the_notes_out_and_leaves_the_track_quiet() {
        let mut set = one_note_set();
        set[0].io.midi_to = Some(("Synth".into(), 2));
        let (mut studio, mut r) = Studio::new(&set, 48_000.0, 120.0);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        let mut out = vec![[0.0f32; 2]; BLOCK];
        let mut loud = 0.0f32;
        for _ in 0..40 {
            studio.process(&mut out);
            loud = out.iter().fold(loud, |m, f| m.max(f[0].abs()));
        }
        assert_eq!(loud, 0.0);
        let sent: Vec<MidiOut> = std::iter::from_fn(|| r.midi_out.pop().ok()).collect();
        assert!(
            sent.iter()
                .any(|m| m.track == 0 && m.data == [0x90, 60, 127]),
            "{sent:?}"
        );
    }

    /// The plug-in helper, built once next to the test binary.
    fn helper() -> std::path::PathBuf {
        static PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
        PATH.get_or_init(|| {
            let exe = std::env::current_exe().unwrap();
            let target = exe.parent().unwrap().parent().unwrap().parent().unwrap();
            let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
            let ok = std::process::Command::new(cargo)
                .args([
                    "build",
                    "-q",
                    "-p",
                    "opendj-plugin-host",
                    "--bin",
                    "opendj-plugin-host",
                ])
                .arg("--target-dir")
                .arg(target)
                .status()
                .expect("cargo runs")
                .success();
            assert!(ok, "the helper builds");
            target.join("debug").join(format!(
                "opendj-plugin-host{}",
                std::env::consts::EXE_SUFFIX
            ))
        })
        .clone()
    }

    fn slot(
        name: &str,
        device: usize,
        instrument: bool,
    ) -> (Box<PluginSlot>, opendj_plugin_host::Helper) {
        let (conn, helper) = opendj_plugin_host::spawn(&opendj_plugin_host::Options {
            helper: helper(),
            plugin: opendj_plugin_host::Plugin::Test(name.into()),
            sample_rate: 48_000,
            max_frames: MAX_BLOCK,
            title: None,
            state: None,
            picks: Vec::new(),
        })
        .expect("the test plug-in starts");
        (
            Box::new(PluginSlot::new(device, instrument, true, conn)),
            helper,
        )
    }

    #[test]
    fn what_a_plugin_sends_goes_to_the_midi_to_port() {
        let mut set = one_note_set();
        set[0].io.midi_to = Some(("Synth".into(), 0));
        set[0].devices = vec![crate::clip::DeviceInfo {
            name: "Arp".into(),
            kind: "Test".into(),
            on: true,
            plugin: Some(crate::clip::PluginRef {
                name: "Arp".into(),
                vendor: String::new(),
                format: crate::clip::PluginFormat::Named,
                instrument: true,
                state: None,
            }),
            builtin: None,
        }];
        let (mut studio, mut r) = Studio::new(&set, 48_000.0, 120.0);
        studio.engine.patient();
        // Sends back each note it's sent, an octave up.
        let (arp, _h) = slot("test-arp", 0, true);
        r.commands
            .push(Command::Attach {
                track: 0,
                slot: arp,
            })
            .ok();
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        let mut out = vec![[0.0f32; 2]; BLOCK];
        let mut sent = Vec::new();
        for _ in 0..40 {
            studio.process(&mut out);
            sent.extend(std::iter::from_fn(|| r.midi_out.pop().ok()));
        }
        // The clip's key 60 reached the plug-in, not the port; what came
        // back (72) went out.
        let keys: Vec<u8> = sent
            .iter()
            .filter(|m| m.data[0] & 0xF0 == 0x90)
            .map(|m| m.data[1])
            .collect();
        assert_eq!(keys, [72], "{sent:?}");
    }

    #[test]
    fn plugin_instruments_play_the_notes_and_effects_process_them() {
        let mut set = one_note_set();
        // A device list with plug-ins, so the track gets plug-in buffers.
        set[0].devices = vec![
            crate::clip::DeviceInfo {
                name: "Synth".into(),
                kind: "Test".into(),
                on: true,
                plugin: Some(crate::clip::PluginRef {
                    name: "Synth".into(),
                    vendor: String::new(),
                    format: crate::clip::PluginFormat::Named,
                    instrument: true,
                    state: None,
                }),
                builtin: None,
            };
            2
        ];
        let (mut studio, mut r) = Studio::new(&set, 48_000.0, 120.0);
        studio.engine.patient();
        let (synth, _h1) = slot("test-synth", 0, true);
        let (gain, _h2) = slot("test-gain", 1, false);
        r.commands
            .push(Command::Attach {
                track: 0,
                slot: gain,
            })
            .ok();
        r.commands
            .push(Command::Attach {
                track: 0,
                slot: synth,
            })
            .ok();
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        // The note (key 60) sounds for half a beat: the test synth plays
        // key/127 as a constant, through the gain at 1.
        let mut out = vec![[0.0f32; 2]; BLOCK];
        let want = soft_clip(60.0 / 127.0 * pan_gains(set[0].pan)[0] * MASTER);
        // A busy machine can make a helper miss a block (it plays dry):
        // allow a few.
        let mut level = 0.0;
        for _ in 0..20 {
            studio.process(&mut out);
            level = out[BLOCK / 2][0];
            if (level - want).abs() < 0.01 {
                break;
            }
        }
        assert!((level - want).abs() < 0.01, "{level} vs {want}");
        // The synth switched off: the track goes quiet.
        r.commands
            .push(Command::Bypass {
                track: 0,
                device: 0,
                on: false,
            })
            .ok();
        studio.process(&mut out);
        assert!(out.iter().all(|f| f[0].abs() < 1e-6));
    }

    #[test]
    fn a_plugin_inside_a_rack_plays_once_its_helper_joins() {
        use crate::rack::{Branch, Kind, RackSettings};
        let mut set = one_note_set();
        let synth = crate::clip::DeviceInfo {
            name: "Synth".into(),
            kind: "Test".into(),
            on: true,
            plugin: Some(crate::clip::PluginRef {
                name: "Synth".into(),
                vendor: String::new(),
                format: crate::clip::PluginFormat::Named,
                instrument: true,
                state: None,
            }),
            builtin: None,
        };
        let mut rack = RackSettings::new(Kind::Instrument);
        rack.branches.push(Branch {
            devices: vec![synth],
            ..Default::default()
        });
        set[0].devices = vec![builtin(
            "Instrument Rack",
            true,
            crate::devices::Settings::Rack(rack),
        )];
        let (mut studio, mut r) = Studio::new(&set, 48_000.0, 120.0);
        studio.engine.patient();
        let mut out = vec![[0.0f32; 2]; BLOCK];
        let (slot, _h) = slot("test-synth", 0, true);
        r.commands
            .push(Command::AttachInner {
                track: 0,
                device: 0,
                branch: 0,
                inner: 0,
                slot,
            })
            .ok();
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        // The test synth plays key/127 as a constant while the note holds.
        let want = soft_clip(60.0 / 127.0 * pan_gains(set[0].pan)[0] * MASTER);
        let mut level = 0.0;
        for _ in 0..40 {
            studio.process(&mut out);
            level = out[BLOCK / 2][0];
            if (level - want).abs() < 0.01 {
                break;
            }
        }
        assert!((level - want).abs() < 0.01, "{level} vs {want}");
        // Nothing went to the trash: it found its place.
        assert!(r.trash.pop().is_err());
    }

    /// The loudest sample over `blocks` blocks.
    fn loudest(studio: &mut Studio, blocks: usize) -> f32 {
        let mut out = vec![[0.0f32; 2]; BLOCK];
        let mut max = 0.0f32;
        for _ in 0..blocks {
            studio.process(&mut out);
            max = out.iter().fold(max, |m, f| m.max(f[0].abs()));
        }
        max
    }

    #[test]
    fn muted_and_unsoloed_tracks_go_quiet() {
        let mut set = one_note_set();
        set[0].muted = true;
        assert_eq!(audible(&set) & 1, 0);
        let (mut studio, mut r) = Studio::new(&set, RATE, 120.0);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        assert!(loudest(&mut studio, 40) < 1e-6, "a muted track is quiet");
        // On again: it plays.
        r.commands.push(Command::Audible(1)).ok();
        assert!(loudest(&mut studio, 40) > 0.01);
        // Another track soloed: this one goes quiet.
        set[0].muted = false;
        set[1].solo = true;
        assert_eq!(audible(&set), 0b10);
        r.commands.push(Command::Audible(audible(&set))).ok();
        run(&mut studio, 2);
        assert!(loudest(&mut studio, 40) < 1e-6);
    }

    #[test]
    fn tracks_come_and_go_while_the_set_plays() {
        let set = one_note_set();
        let (mut studio, mut r) = Studio::new(&set, RATE, 120.0);
        let c = crate::control::Controls::new(&set, &[], r.commands, r.monitor.clone());
        c.launch(0, 0);
        run(&mut studio, 40);
        assert_eq!(r.monitor.slot(0, 0), SlotState::Playing);
        // A new track in front: the playing clip moves along with its track.
        let blank = Track::new("New", Sound::Lead, vec![None; SCENES]);
        assert_eq!(c.add_track(0, blank, RATE), Some(0));
        run(&mut studio, 2);
        let n = set.len();
        assert_eq!(c.tracks().len(), n + 1);
        assert_eq!(c.tracks()[0].name, "New");
        assert_eq!(r.monitor.slot(0, 0), SlotState::Empty);
        assert_eq!(r.monitor.slot(1, 0), SlotState::Playing);
        assert!(r.trash.pop().is_ok(), "the old program came back");
        // Taking the new one out again: the clip plays on, as track 1.
        let gone = c.remove_track(0).unwrap();
        assert_eq!(gone.name, "New");
        run(&mut studio, 2);
        assert_eq!(c.tracks().len(), n);
        assert_eq!(r.monitor.slot(0, 0), SlotState::Playing);
        assert_eq!(
            r.monitor.slot(n, 0),
            SlotState::Empty,
            "nothing left past the end"
        );
        let mut back = 0;
        while let Ok(t) = r.trash.pop() {
            back += usize::from(matches!(t, Trash::Track(_)));
        }
        assert_eq!(back, 1, "the column came back to be freed");
        while c.tracks().len() > 1 {
            c.remove_track(1).unwrap();
        }
        assert!(c.remove_track(0).is_none(), "the last track stays");
    }

    #[test]
    fn sends_feed_the_returns_onto_the_main_mix() {
        let set = one_note_set();
        let (mut studio, mut r) = Studio::new(&set, RATE, 120.0);
        studio.engine.add_returns();
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        run(&mut studio, 40);
        assert_eq!(r.monitor.take_return_peak(0), 0.0, "nothing sent yet");
        r.commands
            .push(Command::Send {
                track: 0,
                bus: 0,
                level: 1.0,
            })
            .ok();
        r.commands
            .push(Command::Send {
                track: 0,
                bus: 1,
                level: 1.0,
            })
            .ok();
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        run(&mut studio, 200);
        assert!(r.monitor.take_return_peak(0) > 1e-4, "the reverb sounds");
        assert!(r.monitor.take_return_peak(1) > 1e-4, "the delay sounds");
        // A return's fader down: it goes quiet.
        for bus in 0..RETURNS {
            r.commands
                .push(Command::ReturnVolume { bus, gain: 0.0 })
                .ok();
        }
        run(&mut studio, 2);
        r.monitor.take_return_peak(0);
        run(&mut studio, 10);
        assert_eq!(r.monitor.take_return_peak(0), 0.0);
    }

    #[test]
    fn a_track_on_a_deck_lane_leaves_the_main_mix() {
        let set = one_note_set();
        let (mut studio, mut r) = Studio::new(&set, RATE, 120.0);
        studio.engine.add_returns();
        r.commands
            .push(Command::Send {
                track: 0,
                bus: 0,
                level: 1.0,
            })
            .ok();
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        let mut out = vec![[0.0f32; 2]; BLOCK];
        let peak = |b: &[[f32; 2]]| {
            b.iter()
                .fold(0.0f32, |p, x| p.max(x[0].abs()).max(x[1].abs()))
        };
        // Plays a while (a beat note every 4 beats, 2 s), keeping the loudest of the main mix and of lane 1.
        let mut play = |studio: &mut Studio, blocks: usize| {
            let (mut main, mut lane) = (0.0f32, 0.0f32);
            for _ in 0..blocks {
                studio.process(&mut out);
                main = main.max(peak(&out));
                lane = lane.max(peak(studio.engine.lanes(BLOCK)[1]));
            }
            (main, lane)
        };
        let (main, lane) = play(&mut studio, 400);
        assert!(main > 1e-3 && lane == 0.0, "{main} {lane}");
        // On deck 2's lane: out of the main mix (but for the reverb it
        // sends to), into the lane.
        studio.engine.set_lanes([None, Some(0), None, None]);
        play(&mut studio, 4);
        r.monitor.take_return_peak(0);
        let (_, lane) = play(&mut studio, 400);
        assert!(lane > 1e-3, "the track plays in its lane");
        assert!(
            r.monitor.take_return_peak(0) > 1e-4,
            "its send still feeds the reverb"
        );
        // Without the returns the main mix is silent: the track only in its
        // lane.
        r.commands
            .push(Command::ReturnVolume { bus: 0, gain: 0.0 })
            .ok();
        play(&mut studio, 20);
        let (main, _) = play(&mut studio, 400);
        assert!(main < 1e-4, "{main}");
        // Back: into the main mix, the lane silent.
        studio.engine.set_lanes([None; DECK_LANES]);
        play(&mut studio, 4);
        let (main, lane) = play(&mut studio, 400);
        assert!(main > 1e-3 && lane == 0.0, "{main} {lane}");
    }

    #[test]
    fn a_track_moves_between_lanes_without_a_jump() {
        let peak = |b: &[[f32; 2]]| {
            b.iter()
                .fold(0.0f32, |p, x| p.max(x[0].abs()).max(x[1].abs()))
        };
        let set = one_note_set();
        let (mut studio, mut r) = Studio::new(&set, RATE, 120.0);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        run(&mut studio, 100);
        studio.engine.set_lanes([Some(0), None, None, None]);
        run(&mut studio, 4);
        // Lane 1 to lane 3: lane 1 fades out before lane 3 fades in, over
        // FADE frames each, and they never sound at once.
        studio.engine.set_lanes([None, None, Some(0), None]);
        let mut out = vec![[0.0f32; 2]; BLOCK];
        studio.process(&mut out);
        let lanes = studio.engine.lanes(BLOCK);
        let (a, c) = (lanes[0], lanes[2]);
        assert!(a[FADE..].iter().all(|x| x[0] == 0.0 && x[1] == 0.0));
        assert!(c[..FADE].iter().all(|x| x[0] == 0.0 && x[1] == 0.0));
        assert!(peak(&out) == 0.0, "not through the main mix on the way");
        // Two decks asking for one track: the first gets it.
        studio.engine.set_lanes([None, Some(0), Some(0), None]);
        assert_eq!(studio.engine.columns[0].deck_to, Some(1));
    }

    #[test]
    fn the_metronome_clicks_on_the_beat() {
        let set: Vec<Track> = one_note_set()
            .into_iter()
            .map(|mut t| {
                t.muted = true;
                t
            })
            .collect();
        let (mut studio, mut r) = Studio::new(&set, RATE, 120.0);
        r.commands.push(Command::Play(true)).ok();
        assert!(loudest(&mut studio, 20) < 1e-6, "no click while it's off");
        r.commands.push(Command::Metronome(true)).ok();
        // A beat at 120 BPM is 24,000 frames: about 94 blocks.
        let mut out = vec![[0.0f32; 2]; BLOCK];
        let mut clicks = Vec::new();
        let mut was = false;
        for b in 0..400 {
            studio.process(&mut out);
            let on = out.iter().any(|f| f[0].abs() > 0.01);
            if on && !was {
                clicks.push(b);
            }
            was = on;
        }
        assert!(clicks.len() >= 4, "{clicks:?}");
        let gaps: Vec<usize> = clicks.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps.iter().all(|&g| (93..=95).contains(&g)), "{gaps:?}");
    }

    #[test]
    fn a_racks_plugin_keeps_playing_when_its_chain_changes() {
        use crate::rack::{Branch, Kind, RackSettings};
        let mut set = one_note_set();
        let synth = crate::clip::DeviceInfo {
            name: "Synth".into(),
            kind: "Test".into(),
            on: true,
            plugin: Some(crate::clip::PluginRef {
                name: "Synth".into(),
                vendor: String::new(),
                format: crate::clip::PluginFormat::Named,
                instrument: true,
                state: None,
            }),
            builtin: None,
        };
        let mut rack = RackSettings::new(Kind::Instrument);
        rack.branches.push(Branch {
            devices: vec![synth.clone()],
            ..Default::default()
        });
        set[0].devices = vec![builtin(
            "Instrument Rack",
            true,
            crate::devices::Settings::Rack(rack.clone()),
        )];
        let (mut studio, mut r) = Studio::new(&set, 48_000.0, 120.0);
        studio.engine.patient();
        let mut out = vec![[0.0f32; 2]; BLOCK];
        let (slot, _h) = slot("test-synth", 0, true);
        r.commands
            .push(Command::AttachInner {
                track: 0,
                device: 0,
                branch: 0,
                inner: 0,
                slot,
            })
            .ok();
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        let want = soft_clip(60.0 / 127.0 * pan_gains(set[0].pan)[0] * MASTER);
        let playing = |studio: &mut Studio, out: &mut Vec<[f32; 2]>| {
            (0..40).any(|_| {
                studio.process(out);
                (out[BLOCK / 2][0] - want).abs() < 0.01
            })
        };
        assert!(playing(&mut studio, &mut out));
        // A Utility goes in ahead of it: the synth is now second in its
        // chain, and its helper carries on there.
        rack.branches[0]
            .devices
            .insert(0, builtin("Utility", true, utility(0.0)));
        let mut d = crate::devices::Device::new(&crate::devices::Settings::Rack(rack), 48_000.0);
        if let crate::devices::Device::Rack(r) = &mut d {
            r.keep(vec![((0, 0), (0, 1))]);
        }
        r.commands
            .push(Command::Replace {
                track: 0,
                at: 0,
                slot: Some(Box::new(PluginSlot::device(0, true, d))),
            })
            .ok();
        assert!(playing(&mut studio, &mut out));
        // Only the old rack, without its plug-in, comes back to be dropped.
        match r.trash.pop() {
            Ok(Trash::Device(old)) => assert!(matches!(
                old.kind,
                SlotKind::Builtin(crate::devices::Device::Rack(_))
            )),
            _ => panic!("the old rack comes back"),
        }
        assert!(r.trash.pop().is_err());
    }

    fn builtin(name: &str, on: bool, s: crate::devices::Settings) -> crate::clip::DeviceInfo {
        crate::clip::DeviceInfo {
            name: name.into(),
            kind: "Built-in".into(),
            on,
            plugin: None,
            builtin: Some(s),
        }
    }

    fn utility(gain: f32) -> crate::devices::Settings {
        crate::devices::Settings::Utility(crate::devices::UtilitySettings {
            gain,
            ..Default::default()
        })
    }

    /// Each track's devices as the audio thread holds them: place and on.
    /// A clip's note goes through the track's MIDI effects in order: a
    /// chord, then the pitch moved up an octave.
    #[test]
    fn clip_notes_go_through_the_midi_effects_in_order() {
        use crate::midifx::MidiSettings;
        let mut set = one_note_set();
        set[0].devices = vec![
            builtin(
                "Chord",
                true,
                crate::devices::Settings::Midi(MidiSettings::Chord {
                    shifts: [7, 0, 0, 0, 0, 0],
                }),
            ),
            builtin(
                "Pitch",
                true,
                crate::devices::Settings::Midi(MidiSettings::Pitch { shift: 12 }),
            ),
        ];
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        s.engine.keep_log(64);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        run(&mut s, (1.0 * RATE) as usize / BLOCK);
        let log = s.engine.log();
        let ons: Vec<(u64, u8)> = log
            .iter()
            .filter(|e| e.on)
            .map(|e| (e.frame, e.pitch))
            .collect();
        assert_eq!(ons, [(0, 72), (0, 79)]);
        // Both end with the clip's note, a quarter second (half a beat) in.
        let offs: Vec<(u64, u8)> = log
            .iter()
            .filter(|e| !e.on)
            .map(|e| (e.frame, e.pitch))
            .collect();
        let half = (0.5 * frames_per_beat(120.0)) as u64;
        assert_eq!(offs, [(half, 72), (half, 79)]);
    }

    /// A MIDI Effect Rack's chains each change the clip's note, side by
    /// side: one moves it up an octave, the empty one passes it as it is.
    #[test]
    fn a_midi_effect_rack_merges_its_chains_notes() {
        use crate::midifx::MidiSettings;
        use crate::rack::{Branch, Kind, RackSettings};
        let mut rack = RackSettings::new(Kind::Midi);
        rack.branches.push(Branch {
            devices: vec![builtin(
                "Pitch",
                true,
                crate::devices::Settings::Midi(MidiSettings::Pitch { shift: 12 }),
            )],
            ..Default::default()
        });
        rack.branches.push(Branch::default());
        let mut set = one_note_set();
        set[0].devices = vec![builtin(
            "MIDI Effect Rack",
            true,
            crate::devices::Settings::Rack(rack),
        )];
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        s.engine.keep_log(64);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        run(&mut s, (1.0 * RATE) as usize / BLOCK);
        let log = s.engine.log();
        let mut ons: Vec<u8> = log.iter().filter(|e| e.on).map(|e| e.pitch).collect();
        ons.sort();
        assert_eq!(ons, [60, 72]);
        let offs = log.iter().filter(|e| !e.on).count();
        assert_eq!(offs, 2, "both notes end");
    }

    /// A Simpler plays the clip's notes in place of the track's own sound:
    /// its sample at the note's pitch, quiet once the note ends.
    #[test]
    fn a_simpler_plays_the_clips_notes() {
        let frames: Vec<[f32; 2]> = (0..RATE as usize)
            .map(|i| {
                let v = (i as f32 * 220.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.5;
                [v, v]
            })
            .collect();
        let audio = opendj_engine::track::Audio::from_frames(RATE as u32, frames);
        let sample = Arc::new(opendj_engine::sampler::Sample::from_audio(&audio, RATE));
        let mut set = one_note_set();
        set[0].devices = vec![builtin(
            "Simpler",
            true,
            crate::devices::Settings::Simpler(crate::simpler::SimplerSettings {
                sample: Some(sample),
                // The clip's C3 an octave up: 440 Hz.
                root: 48,
                release_ms: 5.0,
                ..Default::default()
            }),
        )];
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        r.commands.push(Command::Launch { track: 0, scene: 0 }).ok();
        let mut out = vec![[0.0f32; 2]; BLOCK];
        let mut all = Vec::new();
        for _ in 0..(0.5 * RATE) as usize / BLOCK {
            s.process(&mut out);
            all.extend(out.iter().map(|f| f[0]));
        }
        // The note lasts a quarter second (half a beat at 120).
        let during = &all[2_400..9_600];
        let ups = during
            .windows(2)
            .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
            .count();
        let hz = ups as f64 / (during.len() as f64 / RATE);
        assert!((hz - 440.0).abs() < 10.0, "plays at {hz} Hz");
        let after = all[15_000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(after < 1e-3, "rings on: {after}");
    }

    /// Keys held with the transport stopped still arpeggiate, on the MIDI
    /// effects' own clock.
    #[test]
    fn live_keys_arpeggiate_while_stopped() {
        use crate::midifx::MidiSettings;
        let mut set = one_note_set();
        set[0].devices = vec![builtin(
            "Arpeggiator",
            true,
            crate::devices::Settings::Midi(MidiSettings::Arpeggiator {
                style: 0,
                rate: 0.25,
                gate: 0.5,
                octaves: 1,
            }),
        )];
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        s.engine.keep_log(64);
        for pitch in [64, 60] {
            r.commands
                .push(Command::Note {
                    track: 0,
                    pitch,
                    velocity: 0.8,
                })
                .ok();
        }
        // One beat at 120 BPM: four 16ths.
        run(&mut s, (0.5 * RATE) as usize / BLOCK);
        let ons: Vec<u8> = s
            .engine
            .log()
            .iter()
            .filter(|e| e.on)
            .map(|e| e.pitch)
            .collect();
        assert_eq!(ons, [60, 64, 60, 64]);
        let sixteenth = (0.25 * frames_per_beat(120.0)) as u64;
        let frames: Vec<u64> = s
            .engine
            .log()
            .iter()
            .filter(|e| e.on)
            .map(|e| e.frame)
            .collect();
        for (i, f) in frames.iter().enumerate() {
            assert!(f.abs_diff(i as u64 * sixteenth) <= 1, "step {i} at {f}");
        }
    }

    /// A key let go ends its note through a Scale · Chord · Arp rack
    /// whose parts are all off, with the transport stopped.
    #[test]
    fn keys_end_through_a_rack_with_its_parts_off() {
        let mut rack = crate::rack::scale_chord_arp();
        for at in [
            crate::rack::CHORD_AT,
            crate::rack::SCALE_AT,
            crate::rack::ARP_AT,
        ] {
            rack.set(crate::rack::inner(0, at, crate::rack::ON), 0.0);
        }
        let mut set = one_note_set();
        set[0].devices = vec![builtin(
            "Scale · Chord · Arp",
            true,
            crate::devices::Settings::Rack(rack),
        )];
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        s.engine.keep_log(64);
        r.commands
            .push(Command::Note {
                track: 0,
                pitch: 60,
                velocity: 0.8,
            })
            .ok();
        run(&mut s, 20);
        r.commands
            .push(Command::Note {
                track: 0,
                pitch: 60,
                velocity: 0.0,
            })
            .ok();
        run(&mut s, 20);
        let log: Vec<(bool, u8)> = s.engine.log().iter().map(|e| (e.on, e.pitch)).collect();
        assert_eq!(log, [(true, 60), (false, 60)]);
    }

    /// The same while following a deck that sits paused: every block
    /// starts on the same beat.
    #[test]
    fn keys_end_through_a_rack_while_a_paused_deck_leads() {
        let mut rack = crate::rack::scale_chord_arp();
        for at in [
            crate::rack::CHORD_AT,
            crate::rack::SCALE_AT,
            crate::rack::ARP_AT,
        ] {
            rack.set(crate::rack::inner(0, at, crate::rack::ON), 0.0);
        }
        let mut set = one_note_set();
        set[0].devices = vec![builtin(
            "Scale · Chord · Arp",
            true,
            crate::devices::Settings::Rack(rack),
        )];
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        s.engine.keep_log(64);
        let lead = Lead {
            beat: 12.5,
            tempo: 126.0,
        };
        let mut out = vec![[0.0f32; 2]; BLOCK];
        r.commands
            .push(Command::Note {
                track: 0,
                pitch: 60,
                velocity: 0.8,
            })
            .ok();
        for _ in 0..20 {
            s.process_following(&mut out, lead);
        }
        r.commands
            .push(Command::Note {
                track: 0,
                pitch: 60,
                velocity: 0.0,
            })
            .ok();
        for _ in 0..20 {
            s.process_following(&mut out, lead);
        }
        let log: Vec<(bool, u8)> = s.engine.log().iter().map(|e| (e.on, e.pitch)).collect();
        assert_eq!(log, [(true, 60), (false, 60)]);
    }

    /// A key tapped and let go within one block (a busy block, a quick
    /// tap) ends after it starts, through a MIDI effect.
    #[test]
    fn a_quick_tap_through_a_midi_effect_ends() {
        let mut set = one_note_set();
        set[0].devices = vec![builtin(
            "Scale · Chord · Arp",
            true,
            crate::devices::Settings::Rack(crate::rack::scale_chord_arp()),
        )];
        let mut rack = crate::rack::scale_chord_arp();
        for at in [
            crate::rack::CHORD_AT,
            crate::rack::SCALE_AT,
            crate::rack::ARP_AT,
        ] {
            rack.set(crate::rack::inner(0, at, crate::rack::ON), 0.0);
        }
        set[0].devices[0].builtin = Some(crate::devices::Settings::Rack(rack));
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        s.engine.keep_log(64);
        for velocity in [0.8, 0.0] {
            r.commands
                .push(Command::Note {
                    track: 0,
                    pitch: 60,
                    velocity,
                })
                .ok();
        }
        run(&mut s, 4);
        let log: Vec<(bool, u8)> = s.engine.log().iter().map(|e| (e.on, e.pitch)).collect();
        assert_eq!(log, [(true, 60), (false, 60)]);
    }

    fn chain(s: &Studio, track: usize) -> Vec<(usize, bool)> {
        s.engine.columns[track]
            .slots
            .iter()
            .map(|d| (d.device, d.on))
            .collect()
    }

    #[test]
    fn chain_edits_move_the_devices_along() {
        let mut set = one_note_set();
        set.push(Track::new("Two", Sound::Bass, vec![None; SCENES]));
        set[0].devices = vec![
            builtin("A", true, utility(1.0)),
            builtin("B", false, utility(1.0)),
            builtin("C", true, utility(1.0)),
        ];
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        // A device still starting takes a place: B and C move along.
        r.commands
            .push(Command::Insert {
                track: 0,
                at: 1,
                slot: None,
            })
            .ok();
        run(&mut s, 1);
        assert_eq!(chain(&s, 0), [(0, true), (2, false), (3, true)]);
        // A goes last.
        r.commands
            .push(Command::Move {
                track: 0,
                from: 0,
                to: 3,
            })
            .ok();
        run(&mut s, 1);
        assert_eq!(chain(&s, 0), [(1, false), (2, true), (3, true)]);
        // B goes to the other track.
        r.commands
            .push(Command::Transfer {
                from_track: 0,
                from: 1,
                to_track: 1,
                to: 0,
            })
            .ok();
        run(&mut s, 1);
        assert_eq!(chain(&s, 0), [(1, true), (2, true)]);
        assert_eq!(chain(&s, 1), [(0, false)]);
        // Removing one hands it back to be dropped off the audio thread.
        r.commands.push(Command::Remove { track: 0, at: 1 }).ok();
        run(&mut s, 1);
        assert_eq!(chain(&s, 0), [(1, true)]);
        assert!(matches!(r.trash.pop(), Ok(Trash::Device(_))));
        // A built-in device dropped in plays at once.
        let slot = PluginSlot::device(0, true, crate::devices::Device::new(&utility(1.0), RATE));
        r.commands
            .push(Command::Insert {
                track: 1,
                at: 0,
                slot: Some(Box::new(slot)),
            })
            .ok();
        run(&mut s, 1);
        assert_eq!(chain(&s, 1), [(0, true), (1, false)]);
    }

    /// Moving a device fades its track out and back in around the change,
    /// so a steady sound doesn't jump.
    #[test]
    fn a_chain_edit_does_not_click() {
        let mut set = one_note_set();
        set[0].io.audio_in = Some((0, false));
        set[0].devices = vec![
            builtin(
                "External Instrument",
                true,
                crate::devices::Settings::External(Default::default()),
            ),
            builtin("Quiet", true, utility(0.25)),
            builtin("Loud", true, utility(2.0)),
        ];
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        let (mut tx, rx) = rtrb::RingBuffer::new(BLOCK * 8);
        s.set_input(rx, 1);
        let mut out = vec![[0.0; 2]; BLOCK];
        let mut last: Option<f32> = None;
        let mut jump = 0.0f32;
        let mut quietest = f32::MAX;
        for block in 0..12 {
            for _ in 0..BLOCK {
                tx.push(0.3).ok();
            }
            if block == 6 {
                r.commands
                    .push(Command::Move {
                        track: 0,
                        from: 2,
                        to: 1,
                    })
                    .ok();
            }
            s.process(&mut out);
            if block >= 3 {
                for f in &out {
                    if let Some(l) = last {
                        jump = jump.max((f[0] - l).abs());
                    }
                    last = Some(f[0]);
                    quietest = quietest.min(f[0].abs());
                }
            }
        }
        // It went quiet for the change and came back.
        assert!(quietest < 1e-3, "faded out: {quietest}");
        assert!(last.unwrap().abs() > 0.05, "back: {last:?}");
        assert!(jump < 0.01, "biggest step {jump}");
    }

    /// A track whose Arrangement holds one clip at `start` for `length`
    /// beats, with notes (pitch 60 and 62) at clip beats 0 and 2.
    fn arranged_set(start: f64, length: f64) -> Vec<Track> {
        use crate::arrangement::Placed;
        let mut set = one_note_set();
        let clip = Clip::new(
            "arr",
            4.0,
            vec![Note::new(0.0, 0.5, 60, 1.0), Note::new(2.0, 0.5, 62, 1.0)],
        );
        set[1].arrangement = vec![Placed::new(start, length, clip)];
        set
    }

    fn ons(s: &Studio, pitch: u8) -> Vec<u64> {
        s.engine
            .log()
            .iter()
            .filter(|e| e.on && e.pitch == pitch && e.track == 1)
            .map(|e| e.frame)
            .collect()
    }

    #[test]
    fn arrangement_clips_play_at_their_place_in_the_song() {
        let (mut s, mut r) = Studio::new(&arranged_set(4.0, 4.0), RATE, 120.0);
        s.engine.keep_log(64);
        r.commands.push(Command::Play(true)).ok();
        let fpb = frames_per_beat(120.0);
        run(&mut s, (12.0 * fpb) as usize / BLOCK);
        // Once, not looped: beat 4 and beat 6, nothing after beat 8.
        let a = ons(&s, 60);
        let b = ons(&s, 62);
        assert_eq!(a.len(), 1, "{a:?}");
        assert_eq!(b.len(), 1, "{b:?}");
        assert!(a[0].abs_diff((4.0 * fpb) as u64) <= 1, "{a:?}");
        assert!(b[0].abs_diff((6.0 * fpb) as u64) <= 1, "{b:?}");
        assert_eq!(
            s.engine
                .log()
                .iter()
                .find(|e| e.on && e.track == 1)
                .unwrap()
                .scene,
            254
        );
        assert!(r.monitor.arranged(1));
    }

    #[test]
    fn a_looped_clip_repeats_and_play_starts_where_located() {
        let mut set = arranged_set(0.0, 16.0);
        set[1].arrangement[0].looped = true;
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        s.engine.keep_log(64);
        // Start part way through the second time round.
        r.commands.push(Command::Locate(5.0)).ok();
        run(&mut s, 1);
        r.commands.push(Command::Play(true)).ok();
        let fpb = frames_per_beat(120.0);
        run(&mut s, (4.0 * fpb) as usize / BLOCK);
        // From beat 5: 62 at beat 6, then 60 at beat 8.
        let b = ons(&s, 62);
        let a = ons(&s, 60);
        assert!(!b.is_empty() && !a.is_empty(), "{a:?} {b:?}");
        let start = b[0] as f64 - fpb;
        assert!(
            (a[0] as f64 - start - 3.0 * fpb).abs() <= 2.0,
            "{a:?} {b:?}"
        );
        // Stopping goes back to where play started.
        r.commands.push(Command::Play(false)).ok();
        run(&mut s, 2);
        assert!(
            (s.monitor.beat() - 5.0).abs() < 1e-6,
            "{}",
            s.monitor.beat()
        );
    }

    #[test]
    fn a_session_launch_leaves_the_arrangement_until_back_to_it() {
        let mut set = arranged_set(0.0, 64.0);
        set[1].arrangement[0].looped = true;
        set[1].slots[0] = Some(Clip::new("s", 4.0, vec![Note::new(1.0, 0.5, 64, 1.0)]));
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        s.engine.keep_log(256);
        r.commands.push(Command::Play(true)).ok();
        let fpb = frames_per_beat(120.0);
        run(&mut s, (2.0 * fpb) as usize / BLOCK);
        r.commands.push(Command::Launch { track: 1, scene: 0 }).ok();
        run(&mut s, 1);
        assert!(!r.monitor.arranged(1));
        run(&mut s, (8.0 * fpb) as usize / BLOCK);
        // From bar 2 (beat 4) on, only the Session clip plays.
        let late = (4.0 * fpb) as u64 + 2;
        assert!(ons(&s, 60).iter().all(|&f| f < late));
        assert!(!ons(&s, 64).is_empty());
        r.commands.push(Command::BackToArrangement).ok();
        let back = s.engine.frames_done;
        run(&mut s, (4.0 * fpb) as usize / BLOCK);
        assert!(r.monitor.arranged(1));
        assert!(ons(&s, 60).iter().any(|&f| f > back));
        assert!(!ons(&s, 64).iter().any(|&f| f > back + BLOCK as u64));
    }

    #[test]
    fn the_loop_brace_goes_round_to_the_frame() {
        let (mut s, mut r) = Studio::new(&arranged_set(0.0, 8.0), RATE, 120.0);
        s.engine.keep_log(64);
        r.commands
            .push(Command::Timeline(Box::new(crate::arrangement::Timeline {
                brace: crate::arrangement::Brace {
                    start: 0.0,
                    end: 3.0,
                    on: true,
                },
                ..Default::default()
            })))
            .ok();
        r.commands.push(Command::Play(true)).ok();
        let fpb = frames_per_beat(120.0);
        run(&mut s, (7.0 * fpb) as usize / BLOCK);
        // 60 on beat 0, 3 and 6 (each time round); 62 on beat 2, 5.
        let a = ons(&s, 60);
        assert_eq!(a.len(), 3, "{a:?}");
        for (i, f) in a.iter().enumerate() {
            let want = (i as f64 * 3.0 * fpb).round() as u64;
            assert!(f.abs_diff(want) <= 1, "{a:?}");
        }
        assert_eq!(ons(&s, 62).len(), 2);
    }

    #[test]
    fn a_cued_track_plays_in_the_cue_lane_with_its_fader_down() {
        let mut set = arranged_set(0.0, 32.0);
        set[1].arrangement[0].looped = true;
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        r.commands
            .push(Command::Volume {
                track: 1,
                gain: 0.0,
            })
            .ok();
        r.commands.push(Command::Cue { track: 1, on: true }).ok();
        r.commands.push(Command::Play(true)).ok();
        let mut out = vec![[0.0; 2]; BLOCK];
        let blocks = (3.0 * frames_per_beat(120.0)) as usize / BLOCK;
        let mut cued = 0.0f32;
        // The first block glides down from the track's own fader.
        s.process(&mut out);
        r.monitor.take_peak(1);
        for _ in 1..blocks {
            s.process(&mut out);
            cued = s
                .engine
                .cue(BLOCK)
                .iter()
                .fold(cued, |m, x| m.max(x[0].abs()));
        }
        assert!(cued > 0.01, "the cue lane hears it: {cued}");
        // Its fader is down: nothing of it in the main mix.
        assert!(r.monitor.take_peak(1) < 1e-4);
        r.commands
            .push(Command::Cue {
                track: 1,
                on: false,
            })
            .ok();
        s.process(&mut out);
        assert!(s
            .engine
            .cue(BLOCK)
            .iter()
            .all(|x| x[0] == 0.0 && x[1] == 0.0));
    }

    #[test]
    fn lanes_move_the_fader_and_the_tempo() {
        use crate::arrangement::{Lane, Point, Target, Timeline};
        let mut set = arranged_set(0.0, 32.0);
        set[1].arrangement[0].looped = true;
        // Silent for bar 1, full from beat 4 on.
        set[1].automation = vec![Lane {
            target: Target::Volume,
            points: vec![Point::new(3.99, 0.0), Point::new(4.0, 0.85)],
        }];
        let (mut s, mut r) = Studio::new(&set, RATE, 120.0);
        r.commands
            .push(Command::Timeline(Box::new(Timeline {
                tempo: vec![Point::new(0.0, 120.0), Point::new(8.0, 90.0)],
                ..Default::default()
            })))
            .ok();
        r.commands.push(Command::Play(true)).ok();
        let fpb = frames_per_beat(120.0);
        // The first block glides down from the track's own fader.
        run(&mut s, 1);
        r.monitor.take_peak(1);
        run(&mut s, (3.5 * fpb) as usize / BLOCK - 1);
        assert!(r.monitor.take_peak(1) < 1e-4);
        run(&mut s, (1.5 * fpb) as usize / BLOCK);
        assert!(r.monitor.take_peak(1) > 0.01);
        // Half way along the tempo lane by beat 4.
        let t = r.monitor.tempo();
        assert!(t < 110.0 && t > 100.0, "{t}");
        run(&mut s, (6.0 * fpb) as usize / BLOCK);
        assert!((r.monitor.tempo() - 90.0).abs() < 1e-6);
    }

    #[test]
    fn an_audio_clip_on_the_arrangement_plays_from_its_offset_with_fades() {
        use crate::arrangement::Placed;
        use crate::clip::AudioClip;
        let rate = 48_000.0;
        // Two seconds of a steady 0.5 (four beats at 120 BPM).
        let frames = vec![[0.5f32; 2]; 2 * 48_000];
        let mut clip = Clip::new("take", 4.0, Vec::new());
        clip.audio = Some(AudioClip {
            path: "take.wav".into(),
            stream: None,
            data: Some(Arc::new(opendj_engine::track::Audio::from_frames(
                48_000, frames,
            ))),
            warp: vec![(0.0, 0.0), (1.0, 0.5)],
            start: 0.0,
            gain: 1.0,
        });
        let mut p = Placed::new(2.0, 2.0, clip);
        p.fade_in = 1.0;
        p.offset = 1.0;
        let mut t = Track::new("Take", Sound::Audio, vec![None; SCENES]);
        t.arrangement = vec![p];
        let (mut studio, mut r) = Studio::new(&[t], rate, 120.0);
        r.commands.push(Command::Play(true)).ok();
        let mut out = vec![[0.0f32; 2]; BLOCK];
        let mut heard = Vec::new();
        for _ in 0..(rate as usize * 5 / 2 / BLOCK) {
            studio.process(&mut out);
            heard.extend(out.iter().map(|f| f[0]));
        }
        let fpb = frames_per_beat(120.0) as usize;
        let at = |beat: f64| heard[(beat * fpb as f64) as usize].abs();
        assert!(at(1.5) < 1e-4, "before: {}", at(1.5));
        // Half way through the fade in, then full.
        let half = at(2.5);
        let full = at(3.5);
        assert!(full > 0.1, "full {full}");
        assert!((half / full - 0.5).abs() < 0.1, "{half} vs {full}");
        assert!(at(4.5) < 1e-4, "after: {}", at(4.5));
    }

    #[test]
    fn a_long_recording_on_the_arrangement_plays_from_disk() {
        use crate::arrangement::Placed;
        use crate::clip::AudioClip;
        // 70 seconds of 440 Hz: long enough to stream.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("set.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for i in 0..70 * 48_000 {
            let v = (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5;
            w.write_sample((v * 32767.0) as i16).unwrap();
        }
        w.finalize().unwrap();
        let mut clip = Clip::new("set", 140.0, Vec::new());
        clip.audio = Some(AudioClip {
            path: path.clone(),
            data: None,
            stream: None,
            warp: vec![(0.0, 0.0), (1.0, 0.5)],
            start: 0.0,
            gain: 1.0,
        });
        let mut t = Track::new("Set", Sound::Audio, vec![None; SCENES]);
        t.arrangement = vec![Placed::new(0.0, 140.0, clip)];
        let mut set = vec![t];
        assert!(crate::als::decode_audio(&mut set).is_empty());
        let a = set[0].arrangement[0].clip.audio.as_ref().unwrap();
        assert!(a.data.is_none() && a.stream.is_some());
        let (mut studio, mut r) = Studio::new(&set, RATE, 120.0);
        // Into the middle: beat 80 is 40 s in.
        r.commands.push(Command::Locate(80.0)).ok();
        r.commands.push(Command::Play(true)).ok();
        let mut out = vec![[0.0f32; 2]; BLOCK];
        let mut heard = Vec::new();
        // Played in time, as a sound card would ask for it.
        let per_block = Duration::from_secs_f64(BLOCK as f64 / RATE);
        for _ in 0..(RATE as usize / BLOCK) {
            studio.process(&mut out);
            heard.extend(out.iter().map(|f| f[0]));
            std::thread::sleep(per_block);
        }
        // After a short wait for the loader, a steady 440 Hz.
        let late = &heard[heard.len() / 2..];
        let ups = late
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count() as f64
            / (late.len() as f64 / RATE);
        assert!((425.0..=455.0).contains(&ups), "{ups} Hz");
        assert!(late.iter().fold(0.0f32, |m, v| m.max(v.abs())) > 0.2);
    }
}

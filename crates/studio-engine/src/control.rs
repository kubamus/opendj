//! What the window and a hardware controller both change: the mixer, the
//! instrument knobs and the selection. Either side calls these methods; each
//! stores the new value for the other side to show and sends the matching
//! command to the audio thread.

use std::sync::atomic::{
    AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering,
};
use std::sync::{Arc, Mutex, RwLock};

use crate::arrangement::{Lane, Placed, Timeline};
use crate::clip::{
    Clip, DeviceInfo, Io, Launch, Note, Scene, Sound, Track, MAX_SCENES, MAX_TRACKS,
};
use crate::devices::Settings;
use crate::engine::{Command, Monitor, Program, Quantize, Routing};
use crate::scale::Key;
use crate::sound::{self, PARAMS};
use crate::steps::Stages;

/// Where a fader sits for 0 dB: positions run -inf..+6 dB, 66 dB over the
/// travel.
pub const UNITY: f32 = 60.0 / 66.0;

/// A fader position (0..1) as a gain: 0 is silence, 1 is +6 dB.
pub fn fader_gain(position: f32) -> f32 {
    if position <= 0.001 {
        0.0
    } else {
        10f32.powf((6.0 - (1.0 - position) * 66.0) / 20.0)
    }
}

/// A fader position as the strip shows it.
pub fn fader_text(position: f32) -> String {
    if position <= 0.001 {
        "-inf".into()
    } else {
        format!("{:.1}", 6.0 - (1.0 - position) * 66.0)
    }
}

/// A pan knob (0..1) as text: C, 25L, 50R.
pub fn pan_text(pan: f32) -> String {
    let p = ((pan - 0.5) * 100.0).round() as i32;
    match p {
        0 => "C".into(),
        p if p < 0 => format!("{}L", -p),
        p => format!("{p}R"),
    }
}

/// What doesn't change while the studio runs: each track's look and sound.
/// (Its devices do: see [`Controls::devices`].)
#[derive(Clone, Debug)]
pub struct TrackInfo {
    pub name: String,
    pub color: u32,
    pub sound: Sound,
    /// A Drum Rack's pads that play (note and name), lowest note first.
    pub pads: Vec<(u8, String)>,
}

impl TrackInfo {
    /// What a track shows of itself, in colour `color` unless it has one.
    pub fn of(t: &Track, color: u32) -> TrackInfo {
        TrackInfo {
            name: t.name.clone(),
            color: t.color.unwrap_or(color),
            sound: t.sound,
            pads: t.kit.as_ref().map_or(Vec::new(), |k| {
                let mut pads: Vec<(u8, String)> = k
                    .pads
                    .iter()
                    .filter(|p| p.on && p.sample.is_some())
                    .map(|p| (p.note, p.name.clone()))
                    .collect();
                pads.sort();
                pads
            }),
        }
    }

    pub fn drums(&self) -> bool {
        matches!(self.sound, Sound::Drums(_))
    }

    pub fn audio(&self) -> bool {
        self.sound == Sound::Audio
    }
}

/// Whether a device plays the track's notes (an instrument plug-in or an
/// External Instrument) rather than working on its sound.
pub fn is_instrument(d: &DeviceInfo) -> bool {
    d.plugin.as_ref().is_some_and(|p| p.instrument)
        || d.builtin.as_ref().is_some_and(Settings::is_instrument)
}

/// Whether a device changes the notes on their way to the instrument.
pub fn is_midi_effect(d: &DeviceInfo) -> bool {
    d.builtin.as_ref().is_some_and(Settings::is_midi_effect)
}

/// Where a device let go of over the tracks lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    /// In this track's chain.
    Track(usize),
    /// On a new track put in at this place: an audio track, or a MIDI one.
    NewTrack { at: usize, audio: bool },
}

/// Where a device dropped on track `to` lands, `to` being the track count
/// (or more) for the empty space after the last track. An instrument, a
/// MIDI effect or a sample (`plays_notes`) needs a MIDI track: after the
/// last track, or on an audio track, it gets a new one, beside the audio
/// track it was dropped on. An audio effect after the last track gets a
/// new audio track.
pub fn landing(audio_tracks: &[bool], to: usize, plays_notes: bool) -> Landing {
    match audio_tracks.get(to) {
        None => Landing::NewTrack {
            at: audio_tracks.len(),
            audio: !plays_notes,
        },
        Some(true) if plays_notes => Landing::NewTrack {
            at: to + 1,
            audio: false,
        },
        Some(_) => Landing::Track(to),
    }
}

/// How many MIDI effects lead the chain: the places before the instrument.
pub fn midi_effects(chain: &[DeviceInfo]) -> usize {
    chain.iter().take_while(|d| is_midi_effect(d)).count()
}

/// The first place in a chain an audio effect can go: after its
/// instruments and the MIDI effects before them.
pub fn first_effect_place(chain: &[DeviceInfo]) -> usize {
    chain
        .iter()
        .rposition(is_instrument)
        .map_or(0, |i| i + 1)
        .max(midi_effects(chain))
}

/// Which of the track's controls a mixer value is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mix {
    Volume,
    Pan,
    SendA,
    SendB,
}

impl Mix {
    pub const ALL: [Mix; 4] = [Mix::Volume, Mix::Pan, Mix::SendA, Mix::SendB];

    pub fn label(self) -> &'static str {
        match self {
            Mix::Volume => "Volume",
            Mix::Pan => "Pan",
            Mix::SendA => "Send A",
            Mix::SendB => "Send B",
        }
    }
}

fn load(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}

fn store(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Ordering::Relaxed);
}

fn floats<const N: usize>(v: f32) -> [AtomicU32; N] {
    std::array::from_fn(|_| AtomicU32::new(v.to_bits()))
}

/// One of a plug-in's knobs, as a control surface shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginKnob {
    pub name: String,
    /// Where it sits, 0..1.
    pub value: f32,
}

/// A device's plug-in knobs for a control surface: the knobs the plug-in
/// shares in order (its macros first: the eight an instrument deck shows,
/// then the rest), and a name for each page of eight where its maker gave
/// one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PluginPage {
    pub knobs: Vec<PluginKnob>,
    pub pages: Vec<String>,
}

/// Where a control surface reads and turns the running plug-ins' knobs
/// (the set's `Plugins`, which live outside the controls).
pub trait PluginKnobs: Send + Sync {
    /// The knobs of the plug-in at `device` on `track`; None when it isn't
    /// a running plug-in.
    fn knobs(&self, track: usize, device: usize) -> Option<PluginPage>;
    /// Sets knob `index` to `value` (0..1).
    fn set(&self, track: usize, device: usize, index: usize, value: f32);
}

pub struct Controls {
    commands: Mutex<rtrb::Producer<Command>>,
    /// The running plug-ins' knobs, once the set's plug-ins started.
    plugin_knobs: Mutex<Option<Arc<dyn PluginKnobs>>>,
    pub monitor: Arc<Monitor>,
    /// The tracks' names, colours and sounds; see [`Controls::tracks`].
    tracks: RwLock<Arc<Vec<TrackInfo>>>,
    /// The clips, as last sent to the audio thread.
    set: Mutex<Vec<Track>>,
    /// The scenes' names and colours, one per slot row. Locked after
    /// `set` where both are.
    scenes: Mutex<Vec<Scene>>,
    mix: [[AtomicU32; 4]; MAX_TRACKS],
    main: AtomicU32,
    params: [[AtomicU32; PARAMS]; MAX_TRACKS],
    selected_track: AtomicUsize,
    selected_scene: AtomicI32,
    quantize: AtomicU8,
    /// The key the pads play in and stage clips are written in.
    key: Mutex<Key>,
    /// Each track's inputs and outputs.
    io: Mutex<Vec<Io>>,
    /// Each track's devices in chain order, as they are now: switched on or
    /// not, and a built-in device's settings. Edits are sent to the audio
    /// thread while this is locked, so they reach it in the order made.
    chains: Mutex<Vec<Vec<DeviceInfo>>>,
    /// Goes up on every change, so a screen can tell when to redraw.
    version: AtomicU64,
    metronome: AtomicBool,
    /// Tap Tempo's taps, latest last.
    taps: Mutex<Vec<std::time::Instant>>,
    /// The slot being recorded into, if any.
    recording: Mutex<Option<Recording>>,
    /// An audio track's slot being recorded into, if any.
    take: Mutex<Option<AudioTake>>,
    /// Where audio recordings go.
    take_folder: Mutex<std::path::PathBuf>,
    /// Bars a new recording stops at, 0 for none (Fixed Length off).
    fixed_bars: AtomicU32,
    /// Arrangement Record: the Session clips played while it is on, to
    /// write into the Arrangement; None while off.
    arr_record: Mutex<Option<ArrRecord>>,
    /// The set before each clip or mixer edit, latest last, and the ones
    /// undone.
    undo: Mutex<History>,
    /// The song's tempo lane, locators and loop brace.
    timeline: Mutex<Timeline>,
}

/// Recording notes into a slot.
#[derive(Clone, Debug)]
struct Recording {
    track: usize,
    scene: usize,
    /// The beat the clip starts playing on.
    start: f64,
    /// A new clip (rather than overdubbing one), and its length when Fixed
    /// Length is on.
    new: bool,
    fixed: Option<f64>,
    /// Notes down: pitch, where in the clip, velocity, the song's beat.
    held: Vec<(u8, f64, f32, f64)>,
}

/// An audio recording into a Session slot.
struct AudioTake {
    track: usize,
    scene: usize,
    start: f64,
    fixed: Option<f64>,
    /// The track's input from `start` on, left and right interleaved.
    ring: rtrb::Consumer<f32>,
    samples: Vec<f32>,
}

/// Seconds of input the recording ring holds between UI ticks.
const TAKE_RING_SECONDS: f64 = 4.0;

/// How long a new clip being recorded is, until recording stops and it
/// takes its real length.
const OPEN_LENGTH: f64 = 1024.0;

/// The set as it was before an edit.
struct Step {
    set: Vec<Track>,
    /// The song's timeline (locators, tempo lane).
    timeline: Timeline,
    scenes: Vec<Scene>,
    /// The edit put a scene in (true) or took one out at this row, so the
    /// clips playing move with it when it is undone or redone.
    shift: Option<(usize, bool)>,
}

#[derive(Default)]
struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// What the last checkpoint was for and when: edits to the same thing
    /// close together are one step (a knob drag, notes being drawn).
    last: Option<(Edit, std::time::Instant)>,
}

/// What an edit changed, so edits close together to the same thing undo
/// as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edit {
    Clip(usize, usize),
    Arrangement(usize),
    Mixer,
    Record,
    Other,
}

/// Arrangement Record's state: the clip each track plays now, from where,
/// and the takes finished.
#[derive(Default)]
struct ArrRecord {
    open: std::collections::BTreeMap<usize, Take>,
    done: Vec<(usize, Placed)>,
    /// The song's beat when last seen playing.
    last_beat: f64,
}

/// A Session clip playing while Arrangement Record is on.
struct Take {
    scene: usize,
    /// The beat its clip beat 0 falls on.
    anchor: f64,
    start: f64,
    clip: Clip,
}

impl ArrRecord {
    /// Ends `track`'s take at `end`: a looped clip from where it started,
    /// playing on from where it was in its loop.
    fn close(&mut self, track: usize, end: f64) {
        let Some(take) = self.open.remove(&track) else {
            return;
        };
        let length = end - take.start;
        if length < crate::arrangement::MIN_LENGTH || take.clip.beats <= 0.0 {
            return;
        }
        let offset = (take.start - take.anchor).rem_euclid(take.clip.beats);
        let mut p = Placed::new(take.start, length, take.clip);
        p.looped = true;
        p.offset = offset;
        self.done.push((track, p));
    }
}

/// Steps of undo kept.
const UNDO_STEPS: usize = 64;
/// Edits to the same thing closer together than this undo as one.
const UNDO_JOIN: std::time::Duration = std::time::Duration::from_millis(1200);

/// Taps further apart than this start a new count.
const TAP_GAP: std::time::Duration = std::time::Duration::from_secs(2);

impl Controls {
    pub fn new(
        set: &[Track],
        colors: &[u32],
        commands: rtrb::Producer<Command>,
        monitor: Arc<Monitor>,
    ) -> Controls {
        let tracks: Vec<TrackInfo> = set
            .iter()
            .enumerate()
            .map(|(i, t)| TrackInfo::of(t, t.color.or(colors.get(i).copied()).unwrap_or(0xb69cff)))
            .collect();
        let params = std::array::from_fn(|t| {
            let defaults = set.get(t).map_or([0.5; PARAMS], |tr| {
                tr.params.unwrap_or_else(|| sound::default_params(tr.sound))
            });
            std::array::from_fn(|i| AtomicU32::new(defaults[i].to_bits()))
        });
        Controls {
            commands: Mutex::new(commands),
            plugin_knobs: Mutex::new(None),
            monitor,
            tracks: RwLock::new(Arc::new(tracks)),
            set: Mutex::new(set.to_vec()),
            scenes: Mutex::new(vec![
                Scene::default();
                set.iter().map(|t| t.slots.len()).max().unwrap_or(0)
            ]),
            mix: std::array::from_fn(|t| {
                let [v, p, a, b]: [AtomicU32; 4] = floats(0.0);
                let track = set.get(t);
                store(&v, track.and_then(|t| t.volume).unwrap_or(UNITY));
                store(&p, track.map_or(0.5, |t| t.pan));
                store(&a, track.map_or(0.0, |t| t.sends[0]));
                store(&b, track.map_or(0.0, |t| t.sends[1]));
                [v, p, a, b]
            }),
            main: AtomicU32::new(UNITY.to_bits()),
            params,
            selected_track: AtomicUsize::new(0),
            selected_scene: AtomicI32::new(-1),
            quantize: AtomicU8::new(0),
            key: Mutex::new(Key::default()),
            io: Mutex::new(set.iter().map(|t| t.io.clone()).collect()),
            chains: Mutex::new(set.iter().map(|t| t.devices.clone()).collect()),
            version: AtomicU64::new(1),
            metronome: AtomicBool::new(false),
            taps: Mutex::new(Vec::new()),
            recording: Mutex::new(None),
            take: Mutex::new(None),
            take_folder: Mutex::new(std::env::temp_dir().join("openDJ Studio Recordings")),
            fixed_bars: AtomicU32::new(0),
            arr_record: Mutex::new(None),
            undo: Mutex::new(History::default()),
            timeline: Mutex::new(Timeline::default()),
        }
    }

    /// The set as it is now, for saving: the clips, each track's devices,
    /// I/O, mixer and knobs. Plug-ins' sounds are as last kept (see
    /// `Plugins::keep_sounds`).
    pub fn snapshot(&self) -> Vec<Track> {
        let mut set = self.set.lock().map(|s| s.clone()).unwrap_or_default();
        let chains = self.chains.lock().map(|c| c.clone()).unwrap_or_default();
        let io = self.io.lock().map(|c| c.clone()).unwrap_or_default();
        for (t, track) in set.iter_mut().enumerate() {
            if let Some(chain) = chains.get(t) {
                track.devices = chain.clone();
            }
            if let Some(io) = io.get(t) {
                track.io = io.clone();
            }
            track.volume = Some(self.mix(t, Mix::Volume));
            track.pan = self.mix(t, Mix::Pan);
            track.sends = [self.mix(t, Mix::SendA), self.mix(t, Mix::SendB)];
            track.params = Some(std::array::from_fn(|i| self.param(t, i)));
            if track.color.is_none() {
                track.color = self.tracks().get(t).map(|i| i.color);
            }
        }
        set
    }

    /// The note drum pad `i` (0..16, bottom left first) plays on a drum
    /// track: a Drum Rack's pads from C1 up, as Live lays them out, or the
    /// built-in kit's sounds.
    pub fn drum_note(&self, track: usize, i: usize) -> Option<u8> {
        match self.tracks().get(track) {
            Some(t) if !t.pads.is_empty() => (i < 16).then_some(36 + i as u8),
            _ => crate::sound::DRUM_NOTES.get(i).copied(),
        }
    }

    /// The name of the sound drum pad `i` plays.
    pub fn drum_name(&self, track: usize, i: usize) -> String {
        let Some(note) = self.drum_note(track, i) else {
            return "Pad".into();
        };
        match self.tracks().get(track) {
            Some(t) if !t.pads.is_empty() => t
                .pads
                .iter()
                .find(|(n, _)| *n == note)
                .map_or_else(|| "Empty".into(), |(_, name)| name.clone()),
            _ => crate::sound::DRUM_NAMES
                .get(i)
                .copied()
                .unwrap_or("Pad")
                .into(),
        }
    }

    /// A track's inputs and outputs.
    pub fn io(&self, track: usize) -> Io {
        self.io
            .lock()
            .ok()
            .and_then(|io| io.get(track).cloned())
            .unwrap_or_default()
    }

    /// Every track's inputs and outputs.
    pub fn all_io(&self) -> Vec<Io> {
        self.io.lock().map(|io| io.clone()).unwrap_or_default()
    }

    /// Changes a track's inputs and outputs.
    pub fn edit_io(&self, track: usize, f: impl FnOnce(&mut Io)) {
        let routing = {
            let Ok(mut all) = self.io.lock() else {
                return;
            };
            let Some(io) = all.get_mut(track) else {
                return;
            };
            f(io);
            if self.tracks()[track].sound != Sound::Audio {
                io.audio_in = None;
            }
            Routing::from(&*io)
        };
        self.send(Command::Route { track, routing });
        self.bump();
    }

    /// Arms a track (disarming the others, as Live's exclusive arm) or
    /// disarms it.
    pub fn toggle_arm(&self, track: usize) {
        let arm = !self.io(track).armed;
        for t in 0..self.tracks().len() {
            let was = self.io(t).armed;
            let now = if t == track { arm } else { was && !arm };
            if now != was {
                self.edit_io(t, |io| io.armed = now);
            }
        }
    }

    /// Lets control surfaces reach the running plug-ins' knobs.
    pub fn set_plugin_knobs(&self, knobs: Arc<dyn PluginKnobs>) {
        if let Ok(mut k) = self.plugin_knobs.lock() {
            *k = Some(knobs);
        }
    }

    /// The knobs of the plug-in at `device` on `track`, if it runs.
    pub fn plugin_knobs(&self, track: usize, device: usize) -> Option<PluginPage> {
        let k = self.plugin_knobs.lock().ok()?.clone()?;
        k.knobs(track, device)
    }

    /// Turns knob `index` of the plug-in at `device` on `track` to `value`
    /// (0..1).
    pub fn set_plugin_knob(&self, track: usize, device: usize, index: usize, value: f32) {
        let k = self.plugin_knobs.lock().ok().and_then(|k| k.clone());
        if let Some(k) = k {
            k.set(track, device, index, value.clamp(0.0, 1.0));
            self.bump();
        }
    }

    /// A controller's MIDI message (other than a note) for a track.
    pub fn midi(&self, track: usize, data: [u8; 3]) {
        if track < self.tracks().len() {
            self.send(Command::Midi { track, data });
        }
    }

    /// Sends a command to the audio thread.
    pub fn send(&self, cmd: Command) {
        let pushed = self.commands.lock().map(|mut q| q.push(cmd).is_ok());
        if !matches!(pushed, Ok(true)) {
            eprintln!("command queue full");
        }
    }

    /// The tracks' names, colours and sounds as they are now: tracks come
    /// and go while the set plays.
    pub fn tracks(&self) -> Arc<Vec<TrackInfo>> {
        self.tracks.read().map(|t| t.clone()).unwrap_or_default()
    }

    /// Changes track `track`'s entry in [`Controls::tracks`].
    fn edit_info(&self, track: usize, f: impl FnOnce(&mut TrackInfo)) {
        if let Ok(mut tracks) = self.tracks.write() {
            if let Some(info) = Arc::make_mut(&mut tracks).get_mut(track) {
                f(info);
            }
        }
    }

    /// Renames track `track` (what a save keeps, and what Push shows).
    pub fn set_track_name(&self, track: usize, name: &str) {
        if let Some(t) = self.set.lock().ok().as_mut().and_then(|s| s.get_mut(track)) {
            t.name = name.to_string();
        }
        self.edit_info(track, |i| i.name = name.to_string());
        self.bump();
    }

    /// Gives track `track` colour `color` (0xRRGGBB).
    pub fn set_track_color(&self, track: usize, color: u32) {
        if let Some(t) = self.set.lock().ok().as_mut().and_then(|s| s.get_mut(track)) {
            t.color = Some(color);
        }
        self.edit_info(track, |i| i.color = color);
        self.bump();
    }

    /// Puts `track` in at `at` (the tracks from there on move up one) while
    /// the set plays, its clips, devices and mixer as it has them; at the
    /// end when `at` is past it. `rate` is the engine's. Returns where it
    /// went; None when the set has [`MAX_TRACKS`] already. Undo starts
    /// over, as its steps hold the set as it was.
    pub fn add_track(&self, at: usize, mut track: Track, rate: f64) -> Option<usize> {
        let mut set = self.set.lock().ok()?;
        if set.len() >= MAX_TRACKS {
            return None;
        }
        let at = at.min(set.len());
        let color = track.color.unwrap_or_else(|| crate::als::color(at));
        track.color = Some(color);
        // As many slots as the set has scenes.
        let rows = set.first().map_or(crate::clip::SCENES, |t| t.slots.len());
        track.slots.resize(rows, None);
        // The mixer and knobs from `at` on move up one.
        for t in (at + 1..=set.len()).rev() {
            for k in 0..4 {
                store(&self.mix[t][k], load(&self.mix[t - 1][k]));
            }
            for k in 0..PARAMS {
                store(&self.params[t][k], load(&self.params[t - 1][k]));
            }
        }
        store(&self.mix[at][0], track.volume.unwrap_or(UNITY));
        store(&self.mix[at][1], track.pan);
        store(&self.mix[at][2], track.sends[0]);
        store(&self.mix[at][3], track.sends[1]);
        let params = track
            .params
            .unwrap_or_else(|| sound::default_params(track.sound));
        for (k, v) in params.iter().enumerate() {
            store(&self.params[at][k], *v);
        }
        let column = crate::engine::NewTrack::new(&track, rate);
        if let Ok(mut chains) = self.chains.lock() {
            let n = chains.len();
            chains.insert(at.min(n), track.devices.clone());
        }
        if let Ok(mut io) = self.io.lock() {
            let n = io.len();
            io.insert(at.min(n), track.io.clone());
        }
        if let Ok(mut tracks) = self.tracks.write() {
            let list = Arc::make_mut(&mut tracks);
            list.insert(at.min(list.len()), TrackInfo::of(&track, color));
        }
        set.insert(at, track);
        self.send(Command::AddTrack {
            at,
            track: column,
            program: Program::compile(&set),
        });
        self.send(Command::Audible(crate::engine::audible(&set)));
        drop(set);
        // After the set's lock: Push takes these locks the other way round.
        self.tracks_moved(at, true);
        self.bump();
        Some(at)
    }

    /// Takes track `at` out while the set plays (the ones after move down
    /// one) and returns it; None for the set's last track. Undo starts
    /// over.
    pub fn remove_track(&self, at: usize) -> Option<Track> {
        let mut set = self.set.lock().ok()?;
        if at >= set.len() || set.len() <= 1 {
            return None;
        }
        let mut gone = set.remove(at);
        let len = set.len();
        for t in at..len {
            for k in 0..4 {
                store(&self.mix[t][k], load(&self.mix[t + 1][k]));
            }
            for k in 0..PARAMS {
                store(&self.params[t][k], load(&self.params[t + 1][k]));
            }
        }
        if let Ok(mut chains) = self.chains.lock() {
            if at < chains.len() {
                gone.devices = chains.remove(at);
            }
        }
        if let Ok(mut io) = self.io.lock() {
            if at < io.len() {
                gone.io = io.remove(at);
            }
        }
        if let Ok(mut tracks) = self.tracks.write() {
            let list = Arc::make_mut(&mut tracks);
            if at < list.len() {
                list.remove(at);
            }
        }
        self.send(Command::RemoveTrack {
            at,
            program: Program::compile(&set),
        });
        self.send(Command::Audible(crate::engine::audible(&set)));
        drop(set);
        self.tracks_moved(at, false);
        self.bump();
        Some(gone)
    }

    /// Whether track `track` is frozen (see [`crate::freeze`]).
    pub fn frozen(&self, track: usize) -> bool {
        self.set
            .lock()
            .is_ok_and(|s| s.get(track).is_some_and(|t| t.frozen.is_some()))
    }

    /// Puts `track` in place of track `at` while the set plays (a track
    /// frozen or unfrozen) and returns the one it replaced. Undo starts
    /// over.
    pub fn replace_track(&self, at: usize, mut track: Track, rate: f64) -> Option<Track> {
        let mut set = self.set.lock().ok()?;
        if at >= set.len() {
            return None;
        }
        let color = track
            .color
            .or(set[at].color)
            .unwrap_or_else(|| crate::als::color(at));
        track.color = Some(color);
        store(&self.mix[at][0], track.volume.unwrap_or(UNITY));
        store(&self.mix[at][1], track.pan);
        store(&self.mix[at][2], track.sends[0]);
        store(&self.mix[at][3], track.sends[1]);
        let params = track
            .params
            .unwrap_or_else(|| sound::default_params(track.sound));
        for (k, v) in params.iter().enumerate() {
            store(&self.params[at][k], *v);
        }
        let column = crate::engine::NewTrack::new(&track, rate);
        let mut gone = std::mem::replace(&mut set[at], track.clone());
        if let Ok(mut chains) = self.chains.lock() {
            if let Some(c) = chains.get_mut(at) {
                gone.devices = std::mem::replace(c, track.devices.clone());
            }
        }
        if let Ok(mut io) = self.io.lock() {
            if let Some(i) = io.get_mut(at) {
                gone.io = std::mem::replace(i, track.io.clone());
            }
        }
        if let Ok(mut tracks) = self.tracks.write() {
            let list = Arc::make_mut(&mut tracks);
            if let Some(info) = list.get_mut(at) {
                *info = TrackInfo::of(&track, color);
            }
        }
        // Out and in again: the audio thread swaps the column.
        let mut without = set.clone();
        without.remove(at);
        self.send(Command::RemoveTrack {
            at,
            program: Program::compile(&without),
        });
        self.send(Command::AddTrack {
            at,
            track: column,
            program: Program::compile(&set),
        });
        self.send(Command::Audible(crate::engine::audible(&set)));
        drop(set);
        if let Ok(mut rec) = self.recording.lock() {
            if rec.as_ref().is_some_and(|r| r.track == at) {
                *rec = None;
            }
        }
        if let Ok(mut undo) = self.undo.lock() {
            *undo = History::default();
        }
        self.bump();
        Some(gone)
    }

    /// Keeps the picked track and a recording on their tracks once a track
    /// came in at `at` (`insert`) or left from there, and starts undo over.
    fn tracks_moved(&self, at: usize, insert: bool) {
        let picked = self.selected_track.load(Ordering::Relaxed);
        let picked = if insert {
            if picked >= at {
                picked + 1
            } else {
                picked
            }
        } else if picked > at {
            picked - 1
        } else {
            picked
        };
        let count = self.tracks().len();
        self.selected_track
            .store(picked.min(count.saturating_sub(1)), Ordering::Relaxed);
        if let Ok(mut rec) = self.recording.lock() {
            let keep = match rec.as_mut() {
                Some(r) if insert && r.track >= at => {
                    r.track += 1;
                    true
                }
                Some(r) if !insert && r.track == at => false,
                Some(r) if !insert && r.track > at => {
                    r.track -= 1;
                    true
                }
                _ => true,
            };
            if !keep {
                *rec = None;
            }
        }
        if let Ok(mut undo) = self.undo.lock() {
            *undo = History::default();
        }
    }

    pub fn bump(&self) {
        self.version.fetch_add(1, Ordering::Relaxed);
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Relaxed)
    }

    fn with_clip<R>(&self, track: usize, scene: usize, f: impl FnOnce(&Clip) -> R) -> Option<R> {
        let set = self.set.lock().ok()?;
        set.get(track)?.slots.get(scene)?.as_ref().map(f)
    }

    pub fn has_clip(&self, track: usize, scene: usize) -> bool {
        self.with_clip(track, scene, |_| ()).is_some()
    }

    /// A clip's name and length in beats.
    pub fn clip_info(&self, track: usize, scene: usize) -> Option<(String, f64)> {
        self.with_clip(track, scene, |c| (c.name.clone(), c.beats))
    }

    // ----------------------------------------------------------- notes

    /// A note clip's length in beats and notes: an empty one-bar clip for
    /// an empty slot, None for a stage or audio clip.
    pub fn notes(&self, track: usize, scene: usize) -> Option<(f64, Vec<Note>)> {
        let set = self.set.lock().ok()?;
        match set.get(track)?.slots.get(scene)? {
            None => Some((4.0, Vec::new())),
            Some(c) if c.stages.is_none() && c.audio.is_none() => Some((c.beats, c.notes.clone())),
            Some(_) => None,
        }
    }

    /// Where a note clip's loop starts, in beats from its first beat (0 for
    /// an empty slot).
    pub fn loop_start(&self, track: usize, scene: usize) -> f64 {
        let Ok(set) = self.set.lock() else {
            return 0.0;
        };
        set.get(track)
            .and_then(|t| t.slots.get(scene))
            .and_then(|s| s.as_ref())
            .map_or(0.0, |c| c.loop_start)
    }

    /// Changes the note clip in a slot (making a one-bar clip in an empty
    /// slot) and sends the set to the audio thread. False for a stage or
    /// audio clip.
    pub fn edit_notes(&self, track: usize, scene: usize, f: impl FnOnce(&mut Clip)) -> bool {
        let Ok(mut set) = self.set.lock() else {
            return false;
        };
        let editable = match set.get(track).and_then(|t| t.slots.get(scene)) {
            None => false,
            Some(None) => true,
            Some(Some(c)) => c.stages.is_none() && c.audio.is_none(),
        };
        if !editable {
            return false;
        }
        self.checkpoint(&set, Edit::Clip(track, scene));
        let Some(slot) = set.get_mut(track).and_then(|t| t.slots.get_mut(scene)) else {
            return false;
        };
        let clip = slot.get_or_insert_with(|| Clip::new("Clip", 4.0, Vec::new()));
        f(clip);
        clip.notes.sort_by(|a, b| a.start.total_cmp(&b.start));
        self.send(Command::Program(Program::compile(&set)));
        drop(set);
        self.bump();
        true
    }

    // ---------------------------------------------------------- stages

    /// The slot Steps mode edits: the selected track's selected scene, or
    /// the scene it is playing, or the first.
    pub fn steps_slot(&self) -> (usize, usize) {
        let t = self.selected_track();
        let s = self.selected_scene().unwrap_or_else(|| {
            (0..self.scene_count())
                .find(|&s| self.monitor.slot(t, s) == crate::engine::SlotState::Playing)
                .unwrap_or(0)
        });
        (t, s)
    }

    /// The stage clip in a slot: None when the slot holds a note clip,
    /// a fresh one when it is empty.
    pub fn stages(&self, track: usize, scene: usize) -> Option<Stages> {
        let set = self.set.lock().ok()?;
        match set.get(track)?.slots.get(scene)? {
            None => Some(Stages::default()),
            Some(c) => c.stages.as_deref().cloned(),
        }
    }

    /// Changes the stage clip in a slot (making one in an empty slot) and
    /// sends the set to the audio thread. False for a note clip.
    pub fn edit_stages(&self, track: usize, scene: usize, f: impl FnOnce(&mut Stages)) -> bool {
        let Ok(mut set) = self.set.lock() else {
            return false;
        };
        let Some(tr) = set.get_mut(track) else {
            return false;
        };
        let sound = tr.sound;
        let Some(slot) = tr.slots.get_mut(scene) else {
            return false;
        };
        let (mut stages, name) = match slot {
            None => (Stages::default(), "Steps".to_string()),
            Some(c) => match c.stages.as_deref() {
                Some(s) => (s.clone(), c.name.clone()),
                None => return false,
            },
        };
        let before = stages.clone();
        f(&mut stages);
        if slot.is_some() && stages == before {
            return true;
        }
        let clip = stages.clip(&name, sound, &self.key());
        self.checkpoint(&set, Edit::Clip(track, scene));
        set[track].slots[scene] = Some(clip);
        self.send(Command::Program(Program::compile(&set)));
        drop(set);
        self.bump();
        true
    }

    // --------------------------------------------------------- devices

    /// A track's devices in chain order, as they are now.
    pub fn devices(&self, track: usize) -> Vec<DeviceInfo> {
        self.chains
            .lock()
            .ok()
            .and_then(|c| c.get(track).cloned())
            .unwrap_or_default()
    }

    /// Whether an External Instrument plays the track: hardware out over
    /// MIDI, its sound back in from the sound card.
    pub fn external(&self, track: usize) -> bool {
        self.devices(track)
            .iter()
            .any(|d| matches!(d.builtin, Some(Settings::External(_))))
    }

    pub fn device_on(&self, track: usize, device: usize) -> bool {
        self.chains
            .lock()
            .ok()
            .and_then(|c| c.get(track)?.get(device).map(|d| d.on))
            .unwrap_or(false)
    }

    /// A built-in device's settings as they are now.
    pub fn builtin(&self, track: usize, device: usize) -> Option<Settings> {
        self.chains
            .lock()
            .ok()?
            .get(track)?
            .get(device)?
            .builtin
            .clone()
    }

    /// Changes one setting of a built-in device (see `Settings::params`).
    pub fn set_device_param(&self, track: usize, device: usize, index: usize, value: f32) {
        let Ok(mut all) = self.chains.lock() else {
            return;
        };
        let Some(s) = all
            .get_mut(track)
            .and_then(|t| t.get_mut(device))
            .and_then(|d| d.builtin.as_mut())
        else {
            return;
        };
        s.set(index, value);
        self.send(Command::DeviceParam {
            track,
            device,
            index,
            value,
        });
        drop(all);
        self.bump();
    }

    /// Switches a device in a track's chain on or off.
    pub fn set_device_on(&self, track: usize, device: usize, on: bool) {
        let Ok(mut all) = self.chains.lock() else {
            return;
        };
        if let Some(d) = all.get_mut(track).and_then(|t| t.get_mut(device)) {
            d.on = on;
            self.send(Command::Bypass { track, device, on });
            drop(all);
            self.bump();
        }
    }

    /// Edits the chains: `f` changes the lists and sends the matching
    /// commands while they are locked (see [`ChainEdit`]).
    pub fn edit_chains<R>(&self, f: impl FnOnce(&mut ChainEdit) -> R) -> Option<R> {
        let mut all = self.chains.lock().ok()?;
        let r = f(&mut ChainEdit {
            chains: &mut all,
            controls: self,
        });
        drop(all);
        self.bump();
        Some(r)
    }

    // ------------------------------------------------------------- key

    pub fn key(&self) -> Key {
        self.key.lock().map_or(Key::default(), |k| *k)
    }

    /// Changes the key; stage clips are rewritten in it.
    pub fn edit_key(&self, f: impl FnOnce(&mut Key)) {
        let Ok(mut k) = self.key.lock() else {
            return;
        };
        let before = *k;
        f(&mut k);
        let key = *k;
        drop(k);
        if key == before {
            return;
        }
        if let Ok(mut set) = self.set.lock() {
            let mut changed = false;
            for tr in set.iter_mut() {
                let sound = tr.sound;
                for clip in tr.slots.iter_mut().flatten() {
                    if let Some(st) = clip.stages.as_deref() {
                        *clip = st.clip(&clip.name, sound, &key);
                        changed = true;
                    }
                }
            }
            if changed {
                self.send(Command::Program(Program::compile(&set)));
            }
        }
        self.bump();
    }

    // ------------------------------------------------------- launching

    pub fn launch(&self, track: usize, scene: usize) {
        self.select(track, Some(scene));
        self.send(Command::Launch { track, scene });
    }

    /// A launch button let go: a Gate or Repeat clip stops.
    pub fn release(&self, track: usize, scene: usize) {
        self.send(Command::Release { track, scene });
    }

    pub fn launch_scene(&self, scene: usize) {
        self.send(Command::Scene(scene));
    }

    pub fn stop(&self, track: usize) {
        self.send(Command::Stop(track));
    }

    pub fn stop_all(&self) {
        self.send(Command::StopAll);
    }

    pub fn set_playing(&self, on: bool) {
        self.send(Command::Play(on));
    }

    pub fn toggle_play(&self) {
        self.set_playing(!self.monitor.playing());
    }

    pub fn tempo_step(&self, delta: f64) {
        let bpm = ((self.monitor.tempo() + delta) * 10.0).round() / 10.0;
        self.send(Command::Tempo(bpm.clamp(40.0, 250.0)));
    }

    /// Sets the tempo, in BPM (40 to 250, to a tenth).
    pub fn set_tempo(&self, bpm: f64) {
        let bpm = (bpm * 10.0).round() / 10.0;
        self.send(Command::Tempo(bpm.clamp(40.0, 250.0)));
        self.bump();
    }

    /// A Tap Tempo tap at `now`. From the second tap on, the tempo follows
    /// the last few taps; a pause of two seconds starts a new count.
    /// Returns the tempo it set.
    pub fn tap_tempo(&self, now: std::time::Instant) -> Option<f64> {
        let mut taps = self.taps.lock().ok()?;
        if taps
            .last()
            .is_some_and(|&last| now.saturating_duration_since(last) > TAP_GAP)
        {
            taps.clear();
        }
        taps.push(now);
        if taps.len() > 5 {
            taps.remove(0);
        }
        if taps.len() < 2 {
            return None;
        }
        let span = taps[taps.len() - 1].saturating_duration_since(taps[0]);
        let beat = span.as_secs_f64() / (taps.len() - 1) as f64;
        if beat <= 0.0 {
            return None;
        }
        let bpm = (60.0 / beat).clamp(40.0, 250.0);
        drop(taps);
        self.set_tempo(bpm);
        Some(bpm)
    }

    pub fn metronome(&self) -> bool {
        self.metronome.load(Ordering::Relaxed)
    }

    pub fn toggle_metronome(&self) {
        let on = !self.metronome();
        self.metronome.store(on, Ordering::Relaxed);
        self.send(Command::Metronome(on));
        self.bump();
    }

    // ----------------------------------------------------- arrangement

    /// `track`'s clips on the Arrangement, sorted by start.
    pub fn arrangement(&self, track: usize) -> Vec<Placed> {
        self.set
            .lock()
            .ok()
            .and_then(|s| s.get(track).map(|t| t.arrangement.clone()))
            .unwrap_or_default()
    }

    /// `track`'s automation lanes.
    pub fn automation(&self, track: usize) -> Vec<Lane> {
        self.set
            .lock()
            .ok()
            .and_then(|s| s.get(track).map(|t| t.automation.clone()))
            .unwrap_or_default()
    }

    /// The mixed set's songs in the order they come in, with their clips
    /// (see [`crate::tracklist`]).
    pub fn songs(&self) -> Vec<(crate::tracklist::Entry, Placed)> {
        self.set.lock().map_or_else(
            |_| Vec::new(),
            |s| {
                crate::tracklist::entries(&s)
                    .into_iter()
                    .map(|e| {
                        let p = s[e.track].arrangement[e.index].clone();
                        (e, p)
                    })
                    .collect()
            },
        )
    }

    /// Whether the set has an audio track for songs to play on.
    pub fn can_add_songs(&self) -> bool {
        self.set.lock().is_ok_and(|s| crate::tracklist::can_add(&s))
    }

    /// Reorders, adds or swaps a song in the tracklist (an undo step),
    /// laying the set out again. The song's place afterwards; None (and
    /// nothing changes) when the edit's place isn't in the list.
    pub fn edit_tracklist(&self, edit: crate::tracklist::Edit) -> Option<usize> {
        self.edit_tracklist_all(vec![edit])
    }

    /// Several Tracklist edits in turn, as one undo step: songs added
    /// together undo together. None, and no change, when any of them
    /// doesn't fit; else where the first one put its song.
    pub fn edit_tracklist_all(&self, edits: Vec<crate::tracklist::Edit>) -> Option<usize> {
        use crate::tracklist::Edit as E;
        let (mut n, has_deck) = self.set.lock().ok().map(|s| {
            (
                crate::tracklist::entries(&s).len(),
                crate::tracklist::can_add(&s),
            )
        })?;
        if !has_deck || edits.is_empty() {
            return None;
        }
        for edit in &edits {
            let fits = match edit {
                E::Move { from, to } => *from < n && *to <= n && *to != *from && *to != *from + 1,
                E::Insert { at, .. } => *at <= n,
                E::Swap { at, .. } | E::Remove { at } => *at < n,
                E::Transition { at, .. } => *at > 0 && *at < n,
            };
            if !fits {
                return None;
            }
            match edit {
                E::Insert { .. } => n += 1,
                E::Remove { .. } => n -= 1,
                _ => {}
            }
        }
        let mut first = None;
        self.edit_arrangements(|tracks, timeline| {
            for edit in edits {
                let at = crate::tracklist::apply(tracks, timeline, edit);
                first = first.or(at);
            }
        });
        first
    }

    /// Changes `track`'s Arrangement clips and lanes (an undo step), then
    /// tidies them (sorted, overlaps cut) and sends the set to the audio
    /// thread. False for a track that isn't there.
    pub fn edit_arrangement(
        &self,
        track: usize,
        f: impl FnOnce(&mut Vec<Placed>, &mut Vec<Lane>),
    ) -> bool {
        let Ok(mut set) = self.set.lock() else {
            return false;
        };
        // A frozen track plays its render: unfreeze it to edit.
        if track >= set.len() || set[track].frozen.is_some() {
            return false;
        }
        self.checkpoint(&set, Edit::Arrangement(track));
        let t = &mut set[track];
        f(&mut t.arrangement, &mut t.automation);
        crate::arrangement::tidy(&mut t.arrangement);
        for lane in &mut t.automation {
            lane.points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        }
        t.automation.retain(|l| !l.points.is_empty());
        self.send(Command::Program(Program::compile(&set)));
        drop(set);
        self.bump();
        true
    }

    /// Changes the Arrangement on any tracks and the song's timeline as one
    /// undo step that never joins another (a clip moved, split, deleted;
    /// a locator added), then tidies every track and sends the set and
    /// the timeline to the audio thread.
    pub fn edit_arrangements(&self, f: impl FnOnce(&mut [Track], &mut Timeline)) {
        let Ok(mut set) = self.set.lock() else {
            return;
        };
        self.checkpoint(&set, Edit::Other);
        let Ok(mut timeline) = self.timeline.lock() else {
            return;
        };
        f(&mut set, &mut timeline);
        timeline.tidy();
        for t in set.iter_mut() {
            crate::arrangement::tidy(&mut t.arrangement);
            for lane in &mut t.automation {
                lane.points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
            }
            t.automation.retain(|l| !l.points.is_empty());
        }
        self.send(Command::Timeline(Box::new(timeline.clone())));
        drop(timeline);
        self.send(Command::Program(Program::compile(&set)));
        drop(set);
        self.bump();
    }

    // ----------------------------------------------------- take lanes

    /// `track`'s take lanes, oldest first (see [`crate::takes`]).
    pub fn takes(&self, track: usize) -> Vec<crate::takes::Take> {
        self.set
            .lock()
            .ok()
            .and_then(|s| s.get(track).map(|t| t.takes.clone()))
            .unwrap_or_default()
    }

    /// Changes `track`'s comp and takes as one undo step. False, and no
    /// change, for a track that isn't there or is frozen, or that `fits`
    /// says no to.
    fn edit_takes(
        &self,
        track: usize,
        fits: impl FnOnce(&Track) -> bool,
        f: impl FnOnce(&mut Vec<Placed>, &mut Vec<crate::takes::Take>) -> bool,
    ) -> bool {
        let fits = self
            .set
            .lock()
            .is_ok_and(|s| s.get(track).is_some_and(|t| t.frozen.is_none() && fits(t)));
        if !fits {
            return false;
        }
        let mut done = false;
        self.edit_arrangements(|tracks, _| {
            let t = &mut tracks[track];
            done = f(&mut t.arrangement, &mut t.takes);
        });
        done
    }

    /// Keeps `track`'s comp as it is now as a new take, to try other
    /// versions against. Its name; None when the comp is empty.
    pub fn new_take(&self, track: usize) -> Option<String> {
        let mut name = None;
        self.edit_takes(
            track,
            |t| !t.arrangement.is_empty(),
            |comp, takes| {
                let n = crate::takes::next_name(takes);
                crate::takes::keep(takes, crate::takes::Take::new(&n, comp.clone()));
                name = Some(n);
                true
            },
        );
        name
    }

    /// Plays take `take` from song beat `a` to `b` in `track`'s comp.
    pub fn pick_take(&self, track: usize, take: usize, a: f64, b: f64) -> bool {
        let fits = |t: &Track| take < t.takes.len() && b > a;
        self.edit_takes(track, fits, |comp, takes| match takes.get(take) {
            Some(t) => {
                crate::takes::pick(comp, t, a.max(0.0), b);
                true
            }
            _ => false,
        })
    }

    /// Takes take lane `take` off `track`; the comp keeps what it has.
    pub fn remove_take(&self, track: usize, take: usize) -> bool {
        self.edit_takes(
            track,
            |t| take < t.takes.len(),
            |_, takes| {
                takes.remove(take);
                true
            },
        )
    }

    /// Where the Arrangement's last clip ends, in beats (0 when empty).
    pub fn song_end(&self) -> f64 {
        self.set.lock().map_or(0.0, |s| {
            s.iter()
                .filter_map(|t| t.arrangement.last().map(|p| p.end()))
                .fold(0.0, f64::max)
        })
    }

    pub fn timeline(&self) -> Timeline {
        self.timeline.lock().map(|t| t.clone()).unwrap_or_default()
    }

    /// Changes the tempo lane, locators or loop brace and sends them to
    /// the audio thread.
    pub fn edit_timeline(&self, f: impl FnOnce(&mut Timeline)) {
        let Ok(mut t) = self.timeline.lock() else {
            return;
        };
        f(&mut t);
        t.tidy();
        self.send(Command::Timeline(Box::new(t.clone())));
        drop(t);
        self.bump();
    }

    /// Moves the song position to `beat`: at once while playing, else
    /// where play starts.
    pub fn locate(&self, beat: f64) {
        self.send(Command::Locate(beat.max(0.0)));
        self.bump();
    }

    /// The previous (or, with `next`, the next) locator from the song
    /// position, and moves there. A locator less than a beat behind
    /// counts as here, so pressing twice steps back past it.
    pub fn jump_to_locator(&self, next: bool) -> Option<f64> {
        let now = self.monitor.beat();
        let t = self.timeline.lock().ok()?;
        let beat = if next {
            t.locators.iter().find(|l| l.beat > now + 1e-6)?.beat
        } else {
            t.locators.iter().rev().find(|l| l.beat < now - 1.0)?.beat
        };
        drop(t);
        self.locate(beat);
        Some(beat)
    }

    /// Every track plays the Arrangement again.
    pub fn back_to_arrangement(&self) {
        self.send(Command::BackToArrangement);
        self.bump();
    }

    // ------------------------------------------------------------ undo

    /// Keeps the set as it is before an edit, for undo. Edits to the same
    /// thing close together are one step.
    fn checkpoint(&self, set: &[Track], what: Edit) {
        self.checkpoint_shift(set, what, None);
    }

    /// [`Controls::checkpoint`] for an edit that puts a scene in or takes
    /// one out (`shift`).
    fn checkpoint_shift(&self, set: &[Track], what: Edit, shift: Option<(usize, bool)>) {
        let scenes = self.scenes();
        let Ok(mut h) = self.undo.lock() else {
            return;
        };
        let now = std::time::Instant::now();
        let joined = what != Edit::Other
            && h.last
                .is_some_and(|(w, at)| w == what && now.duration_since(at) < UNDO_JOIN);
        h.last = Some((what, now));
        if joined && shift.is_none() {
            return;
        }
        let timeline = self.timeline();
        h.undo.push(Step {
            set: set.to_vec(),
            timeline,
            scenes,
            shift,
        });
        if h.undo.len() > UNDO_STEPS {
            h.undo.remove(0);
        }
        h.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        self.undo.lock().is_ok_and(|h| !h.undo.is_empty())
    }

    pub fn can_redo(&self) -> bool {
        self.undo.lock().is_ok_and(|h| !h.redo.is_empty())
    }

    /// Takes back the last clip or mixer edit (or, with `redo`, puts back
    /// the last one taken back). Device edits aren't in it. Returns whether
    /// there was one.
    pub fn undo(&self, redo: bool) -> bool {
        self.end_recording(false);
        let Ok(mut set) = self.set.lock() else {
            return false;
        };
        let Ok(mut h) = self.undo.lock() else {
            return false;
        };
        let Some(step) = (if redo { h.redo.pop() } else { h.undo.pop() }) else {
            return false;
        };
        let Step {
            set: back,
            timeline,
            scenes,
            shift,
        } = step;
        let now = std::mem::replace(&mut *set, back);
        let now_scenes = self
            .scenes
            .lock()
            .map(|mut s| std::mem::replace(&mut *s, scenes))
            .unwrap_or_default();
        let now_timeline = match self.timeline.lock() {
            Ok(mut t) => {
                let before = std::mem::replace(&mut *t, timeline);
                self.send(Command::Timeline(Box::new(t.clone())));
                before
            }
            Err(_) => Timeline::default(),
        };
        let now = Step {
            set: now,
            timeline: now_timeline,
            scenes: now_scenes,
            shift,
        };
        if redo {
            h.undo.push(now);
        } else {
            h.redo.push(now);
        }
        h.last = None;
        drop(h);
        match shift {
            // Redo makes the edit again; undo makes the opposite one.
            Some((at, insert)) => {
                let insert = if redo { insert } else { !insert };
                self.send(Command::Scenes {
                    at,
                    insert,
                    program: Program::compile(&set),
                });
                self.scenes_moved(at, insert);
            }
            None => self.send(Command::Program(Program::compile(&set))),
        }
        self.send(Command::Audible(crate::engine::audible(&set)));
        drop(set);
        self.bump();
        true
    }

    // ------------------------------------------------------- recording

    /// The slot being recorded into: track and scene.
    pub fn recording(&self) -> Option<(usize, usize)> {
        self.recording
            .lock()
            .ok()
            .and_then(|r| r.as_ref().map(|r| (r.track, r.scene)))
            .or_else(|| {
                self.take
                    .lock()
                    .ok()
                    .and_then(|k| k.as_ref().map(|k| (k.track, k.scene)))
            })
    }

    /// Where audio recordings into slots are written: the set's folder's
    /// "Recorded" folder, as the app picks it.
    pub fn set_take_folder(&self, folder: std::path::PathBuf) {
        if let Ok(mut f) = self.take_folder.lock() {
            *f = folder;
        }
    }

    /// Records an audio track's input into an empty slot: the clip starts
    /// on the next launch point (at once when the song is stopped), and
    /// ends at Fixed Length or when it is stopped (or recorded again).
    fn record_audio(&self, track: usize, scene: usize) -> bool {
        if self.has_clip(track, scene) {
            return false;
        }
        let playing = self.monitor.playing();
        let start = if playing {
            crate::engine::next_launch(self.monitor.beat(), self.quantize())
        } else {
            0.0
        };
        let fixed = self.fixed_length().map(|b| b as f64 * 4.0);
        {
            let Ok(mut set) = self.set.lock() else {
                return false;
            };
            self.checkpoint(&set, Edit::Record);
            set[track].slots[scene] = Some(Clip::new(
                "Recording",
                fixed.unwrap_or(OPEN_LENGTH),
                Vec::new(),
            ));
            self.send(Command::Program(Program::compile(&set)));
        }
        let size = (self.monitor.rate() * TAKE_RING_SECONDS) as usize * 2;
        let (tx, rx) = rtrb::RingBuffer::new(size);
        self.send(Command::RecordAudio(Some(crate::engine::TakeTap {
            track,
            from: start,
            ring: Box::new(tx),
        })));
        if !playing {
            self.set_playing(true);
        }
        self.launch(track, scene);
        if let Ok(mut k) = self.take.lock() {
            *k = Some(AudioTake {
                track,
                scene,
                start,
                fixed,
                ring: rx,
                samples: Vec::new(),
            });
        }
        self.bump();
        true
    }

    /// Moves what the audio thread recorded into the take; stops it at
    /// Fixed Length or when its clip stopped. Called every few ms.
    fn take_tick(&self) {
        let beat = self.monitor.beat();
        let done = {
            let Ok(mut guard) = self.take.lock() else {
                return;
            };
            let Some(k) = guard.as_mut() else { return };
            let n = k.ring.slots();
            if let Ok(chunk) = k.ring.read_chunk(n) {
                let (a, b) = chunk.as_slices();
                k.samples.extend_from_slice(a);
                k.samples.extend_from_slice(b);
                chunk.commit_all();
            }
            let full = k.fixed.is_some_and(|len| beat >= k.start + len - 1e-6);
            let stopped = beat > k.start + 0.5
                && self.monitor.slot(k.track, k.scene) != crate::engine::SlotState::Playing;
            full || stopped
        };
        if done {
            self.end_take(true);
        }
    }

    /// Ends an audio recording: the clip gets its length (whole bars, or
    /// Fixed Length's), and the recording is written beside the set and
    /// played warped to the song's tempo. `keep` false drops the clip.
    fn end_take(&self, keep: bool) {
        let Some(mut k) = self.take.lock().ok().and_then(|mut k| k.take()) else {
            return;
        };
        self.send(Command::RecordAudio(None));
        let n = k.ring.slots();
        if let Ok(chunk) = k.ring.read_chunk(n) {
            let (a, b) = chunk.as_slices();
            k.samples.extend_from_slice(a);
            k.samples.extend_from_slice(b);
            chunk.commit_all();
        }
        let rate = self.monitor.rate();
        let tempo = self.monitor.tempo().max(1.0);
        let seconds = k.samples.len() as f64 / 2.0 / rate;
        let recorded = seconds * tempo / 60.0;
        let beats = k
            .fixed
            .unwrap_or_else(|| (recorded / 4.0).ceil().max(1.0) * 4.0);
        let written = (keep && !k.samples.is_empty())
            .then(|| self.write_take(&k, rate))
            .flatten();
        let Ok(mut set) = self.set.lock() else {
            return;
        };
        let Some(slot) = set.get_mut(k.track).and_then(|t| t.slots.get_mut(k.scene)) else {
            return;
        };
        match written {
            Some(path) => {
                let frames: Vec<[f32; 2]> = k.samples.as_chunks::<2>().0.to_vec();
                let mut clip = Clip::new(
                    path.file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Recording"),
                    beats,
                    Vec::new(),
                );
                clip.audio = Some(crate::clip::AudioClip {
                    path,
                    data: Some(Arc::new(opendj_engine::track::Audio::from_frames(
                        rate as u32,
                        frames,
                    ))),
                    stream: None,
                    // Recorded at the song's tempo: beat b is b beats of
                    // seconds in.
                    warp: vec![(0.0, 0.0), (beats, beats * 60.0 / tempo)],
                    start: 0.0,
                    gain: 1.0,
                    vinyl: false,
                    pitch: 0.0,
                    begin: None,
                    once: false,
                });
                *slot = Some(clip);
            }
            None => *slot = None,
        }
        self.send(Command::Program(Program::compile(&set)));
        drop(set);
        self.bump();
    }

    /// Writes a take as a 32-bit float WAV in the recordings folder, named
    /// after its track; None if it can't be written.
    fn write_take(&self, k: &AudioTake, rate: f64) -> Option<std::path::PathBuf> {
        let folder = self.take_folder.lock().ok()?.clone();
        std::fs::create_dir_all(&folder).ok()?;
        let name = self
            .tracks()
            .get(k.track)
            .map_or_else(|| "Audio".to_string(), |t| t.name.clone());
        let name: String = name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let path = (1..10_000)
            .map(|n| folder.join(format!("{} {n}.wav", name.trim())))
            .find(|p| !p.exists())?;
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: rate as u32,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(&path, spec).ok()?;
        for v in &k.samples {
            w.write_sample(*v).ok()?;
        }
        w.finalize().ok()?;
        Some(path)
    }

    /// Bars a new recording stops at (Fixed Length), None when it is off.
    pub fn fixed_length(&self) -> Option<u32> {
        match self.fixed_bars.load(Ordering::Relaxed) {
            0 => None,
            n => Some(n),
        }
    }

    pub fn set_fixed_length(&self, bars: Option<u32>) {
        self.fixed_bars.store(bars.unwrap_or(0), Ordering::Relaxed);
        self.bump();
    }

    /// Record on a slot: into an empty one a new clip, from the next launch
    /// point (the song starts if it was stopped); on a note clip, notes
    /// played are added to it as it loops (overdub). On the slot being
    /// recorded, recording stops and the clip plays on. False when the slot
    /// can't take notes (a stage or audio clip, an audio track).
    pub fn record(&self, track: usize, scene: usize) -> bool {
        if self.recording() == Some((track, scene)) {
            self.end_recording(true);
            return true;
        }
        self.end_recording(true);
        let tracks = self.tracks();
        let Some(info) = tracks.get(track) else {
            return false;
        };
        if scene >= self.scene_count() || self.frozen(track) {
            return false;
        }
        if info.sound == Sound::Audio {
            return self.record_audio(track, scene);
        }
        let new = !self.has_clip(track, scene);
        if !new && self.notes(track, scene).is_none() {
            return false;
        }
        let playing = self.monitor.playing();
        // Overdubbing a clip that already plays starts at once.
        let already = self.monitor.slot(track, scene) == crate::engine::SlotState::Playing;
        let start = if already {
            self.monitor.beat()
        } else if playing {
            crate::engine::next_launch(self.monitor.beat(), self.quantize())
        } else {
            0.0
        };
        let fixed = self.fixed_length().map(|b| b as f64 * 4.0);
        if new {
            let Ok(mut set) = self.set.lock() else {
                return false;
            };
            self.checkpoint(&set, Edit::Record);
            set[track].slots[scene] = Some(Clip::new(
                "Recording",
                fixed.unwrap_or(OPEN_LENGTH),
                Vec::new(),
            ));
            self.send(Command::Program(Program::compile(&set)));
        } else if let Ok(set) = self.set.lock() {
            self.checkpoint(&set, Edit::Record);
        }
        if !already {
            if !playing {
                self.set_playing(true);
            }
            self.launch(track, scene);
        }
        if let Ok(mut r) = self.recording.lock() {
            *r = Some(Recording {
                track,
                scene,
                start,
                new,
                fixed: fixed.filter(|_| new),
                held: Vec::new(),
            });
        }
        self.bump();
        true
    }

    /// Stops recording. A new clip takes its length: the bars recorded
    /// (at least one), or Fixed Length's. `keep` false drops a new clip
    /// (undo while recording).
    fn end_recording(&self, keep: bool) {
        self.end_take(keep);
        let Some(mut r) = self.recording.lock().ok().and_then(|mut r| r.take()) else {
            return;
        };
        let beat = self.monitor.beat();
        // Notes still held end now.
        for (pitch, at, velocity, on) in std::mem::take(&mut r.held) {
            self.add_recorded(&r, pitch, at, velocity, (beat - on).max(0.05));
        }
        if r.new && keep {
            let elapsed = (beat - r.start).max(0.0);
            let beats = r
                .fixed
                .unwrap_or_else(|| ((elapsed / 4.0).ceil().max(1.0)) * 4.0);
            if let Ok(mut set) = self.set.lock() {
                if let Some(Some(c)) = set.get_mut(r.track).and_then(|t| t.slots.get_mut(r.scene)) {
                    c.beats = beats;
                    c.name = "Clip".into();
                    for n in &mut c.notes {
                        n.length = n.length.min(beats - n.start).max(0.01);
                    }
                    c.notes.retain(|n| n.start < beats);
                }
                self.send(Command::Program(Program::compile(&set)));
            }
        }
        self.bump();
    }

    /// Stops recording when a fixed-length recording has its length, or
    /// its clip stopped; called every few milliseconds.
    pub fn record_tick(&self) {
        self.take_tick();
        let beat = self.monitor.beat();
        let done = self.recording.lock().ok().is_some_and(|r| {
            r.as_ref().is_some_and(|r| {
                let full = r.fixed.is_some_and(|len| beat >= r.start + len - 1e-6);
                // The clip was stopped, or the song.
                let stopped = beat > r.start + 0.5
                    && self.monitor.slot(r.track, r.scene) != crate::engine::SlotState::Playing;
                full || stopped
            })
        });
        if done {
            self.end_recording(true);
        }
    }

    /// A live note on `track`, into the slot being recorded.
    fn record_note(&self, track: usize, pitch: u8, velocity: f32) {
        let Ok(mut guard) = self.recording.lock() else {
            return;
        };
        let Some(r) = guard.as_mut().filter(|r| r.track == track) else {
            return;
        };
        let beat = self.monitor.beat();
        if velocity > 0.0 {
            // Before the clip starts (the count to the launch point): not
            // recorded.
            let state = self.monitor.slot(r.track, r.scene);
            if state != crate::engine::SlotState::Playing || beat < r.start - 0.05 {
                return;
            }
            let Some(at) = self.clip_position(r) else {
                return;
            };
            r.held.retain(|h| h.0 != pitch);
            r.held.push((pitch, at, velocity, beat));
            return;
        }
        let Some(i) = r.held.iter().position(|h| h.0 == pitch) else {
            return;
        };
        let (_, at, v, on) = r.held.remove(i);
        let r = r.clone();
        drop(guard);
        self.add_recorded(&r, pitch, at, v, (beat - on).max(0.05));
    }

    /// Where in the recorded clip the song is now, in clip beats.
    fn clip_position(&self, r: &Recording) -> Option<f64> {
        let (beats, start) = self.with_clip(r.track, r.scene, |c| (c.beats, c.loop_start))?;
        let p = self.monitor.progress(r.track) as f64;
        // What the player hears is late by the wait for the track with
        // the most latency: the note belongs where it was heard.
        let late = self.monitor.late_beats();
        if r.new {
            Some((self.monitor.beat() - late - r.start).max(0.0))
        } else if p >= 0.0 && beats > 0.0 {
            Some(start + (p * beats - late).rem_euclid(beats))
        } else if p >= 0.0 {
            Some(start)
        } else {
            None
        }
    }

    fn add_recorded(&self, r: &Recording, pitch: u8, at: f64, velocity: f32, length: f64) {
        let Ok(mut set) = self.set.lock() else {
            return;
        };
        let Some(Some(c)) = set.get_mut(r.track).and_then(|t| t.slots.get_mut(r.scene)) else {
            return;
        };
        c.notes.push(Note {
            start: at,
            length,
            pitch,
            velocity: velocity.clamp(0.0, 1.0),
            chance: 1.0,
            muted: false,
        });
        c.notes.sort_by(|a, b| a.start.total_cmp(&b.start));
        self.send(Command::Program(Program::compile(&set)));
        drop(set);
        self.bump();
    }

    // ---------------------------------------------- Arrangement Record

    /// Whether Arrangement Record is on.
    pub fn arrangement_recording(&self) -> bool {
        self.arr_record.lock().is_ok_and(|r| r.is_some())
    }

    /// Arrangement Record on or off. While on and the song plays, each
    /// Session clip played goes into the Arrangement where it played, as
    /// a looped clip; they land as one undo step when it goes off or the
    /// song stops.
    pub fn set_arrangement_record(&self, on: bool) {
        if on {
            if let Ok(mut r) = self.arr_record.lock() {
                r.get_or_insert_with(ArrRecord::default);
            }
        } else {
            self.arrangement_record_tick();
            let taken = self.arr_record.lock().ok().and_then(|mut r| r.take());
            if let Some(mut r) = taken {
                let end = r.last_beat;
                let open: Vec<usize> = r.open.keys().copied().collect();
                for t in open {
                    r.close(t, end);
                }
                self.write_takes(r.done);
            }
        }
        self.bump();
    }

    /// Follows the Session while Arrangement Record is on; called every
    /// few milliseconds.
    pub fn arrangement_record_tick(&self) {
        let Ok(mut guard) = self.arr_record.lock() else {
            return;
        };
        let Some(r) = guard.as_mut() else { return };
        let m = &self.monitor;
        let beat = m.beat();
        if !m.playing() {
            // The song stopped: what played so far lands, and recording
            // goes on from the next play.
            if !r.open.is_empty() {
                let end = r.last_beat;
                let open: Vec<usize> = r.open.keys().copied().collect();
                for t in open {
                    r.close(t, end);
                }
                let done = std::mem::take(&mut r.done);
                drop(guard);
                self.write_takes(done);
            }
            return;
        }
        r.last_beat = beat;
        let tracks = self.tracks().len();
        for t in 0..tracks {
            let now = m.session_clip(t);
            let open = r.open.get(&t).map(|o| (o.scene, o.anchor));
            if now.map(|(s, a)| (s, a.to_bits())) == open.map(|(s, a)| (s, a.to_bits())) {
                continue;
            }
            // It switched (or stopped) on its launch point, or just now.
            let switched = m.switched(t);
            let at = if switched.is_finite() && switched <= beat + 1e-6 {
                switched
            } else {
                beat
            };
            if open.is_some() {
                r.close(t, at);
            }
            if let Some((scene, anchor)) = now {
                let clip = self
                    .set
                    .lock()
                    .ok()
                    .and_then(|s| s.get(t)?.slots.get(scene)?.clone());
                if let Some(clip) = clip {
                    let start = at.max(anchor).min(beat);
                    r.open.insert(
                        t,
                        Take {
                            scene,
                            anchor,
                            start,
                            clip,
                        },
                    );
                }
            }
        }
    }

    /// Writes recorded takes into the Arrangement as one undo step, each
    /// clearing what was under it.
    fn write_takes(&self, done: Vec<(usize, Placed)>) {
        if done.is_empty() {
            return;
        }
        self.edit_arrangements(|tracks, _| {
            for (t, p) in done {
                let Some(track) = tracks.get_mut(t) else {
                    continue;
                };
                crate::arrangement::clear(&mut track.arrangement, p.start, p.end());
                track.arrangement.push(p);
            }
        });
    }

    // ------------------------------------------------- mute and solo

    /// Whether the track's activator is off.
    pub fn muted(&self, track: usize) -> bool {
        self.set
            .lock()
            .ok()
            .and_then(|s| s.get(track).map(|t| t.muted))
            .unwrap_or(false)
    }

    pub fn soloed(&self, track: usize) -> bool {
        self.set
            .lock()
            .ok()
            .and_then(|s| s.get(track).map(|t| t.solo))
            .unwrap_or(false)
    }

    /// Whether any track is soloed.
    pub fn any_solo(&self) -> bool {
        self.set.lock().is_ok_and(|s| s.iter().any(|t| t.solo))
    }

    /// Switches the track's activator.
    pub fn toggle_mute(&self, track: usize) {
        self.edit_mixer(|set| {
            if let Some(t) = set.get_mut(track) {
                t.muted = !t.muted;
            }
        });
    }

    /// Solos the track or takes its solo off. `add` keeps the other solos;
    /// otherwise soloing a track takes theirs off.
    pub fn toggle_solo(&self, track: usize, add: bool) {
        self.edit_mixer(|set| {
            let Some(on) = set.get(track).map(|t| !t.solo) else {
                return;
            };
            if !add {
                for t in set.iter_mut() {
                    t.solo = false;
                }
            }
            set[track].solo = on;
        });
    }

    fn edit_mixer(&self, f: impl FnOnce(&mut Vec<Track>)) {
        let Ok(mut set) = self.set.lock() else {
            return;
        };
        self.checkpoint(&set, Edit::Mixer);
        f(&mut set);
        self.send(Command::Audible(crate::engine::audible(&set)));
        drop(set);
        self.bump();
    }

    // ------------------------------------------------------- scenes

    /// The scenes' names and colours, one per slot row.
    pub fn scenes(&self) -> Vec<Scene> {
        self.scenes.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// How many slot rows (scenes) the set has.
    pub fn scene_count(&self) -> usize {
        self.scenes.lock().map_or(0, |s| s.len())
    }

    /// Names and colours the set opened with; rows past the set's slots
    /// are dropped and missing ones added unnamed.
    pub fn set_scenes(&self, mut scenes: Vec<Scene>) {
        let rows = self
            .set
            .lock()
            .map_or(0, |s| s.iter().map(|t| t.slots.len()).max().unwrap_or(0));
        scenes.resize(rows, Scene::default());
        if let Ok(mut s) = self.scenes.lock() {
            *s = scenes;
        }
        self.bump();
    }

    /// A scene's name as the grid shows it: its own, else its number.
    pub fn scene_name(&self, scene: usize) -> String {
        match self.scenes.lock().ok().and_then(|s| s.get(scene).cloned()) {
            Some(s) if !s.name.is_empty() => s.name,
            _ => (scene + 1).to_string(),
        }
    }

    /// Puts an empty scene in at `at` (the rows from there on move down
    /// one), or with `copy` a copy of scene `copy`'s clips. False once the
    /// set has [`MAX_SCENES`].
    fn put_scene(&self, at: usize, copy: Option<usize>) -> bool {
        let Ok(mut set) = self.set.lock() else {
            return false;
        };
        let rows = self.scene_count();
        if rows >= MAX_SCENES || at > rows {
            return false;
        }
        self.checkpoint_shift(&set, Edit::Other, Some((at, true)));
        for t in set.iter_mut() {
            t.slots.resize(rows, None);
            let clip = copy.and_then(|c| t.slots.get(c).cloned().flatten());
            t.slots.insert(at, clip);
        }
        if let Ok(mut s) = self.scenes.lock() {
            let scene = copy.and_then(|c| s.get(c).cloned()).unwrap_or_default();
            let at = at.min(s.len());
            s.insert(at, scene);
        }
        self.send(Command::Scenes {
            at,
            insert: true,
            program: Program::compile(&set),
        });
        drop(set);
        self.scenes_moved(at, true);
        self.bump();
        true
    }

    /// An empty scene at `at`.
    pub fn insert_scene(&self, at: usize) -> bool {
        self.put_scene(at, None)
    }

    /// A copy of `scene` (its clips, name and colour) just below it, which
    /// is selected.
    pub fn duplicate_scene(&self, scene: usize) -> bool {
        if scene >= self.scene_count() || !self.put_scene(scene + 1, Some(scene)) {
            return false;
        }
        self.select(self.selected_track(), Some(scene + 1));
        true
    }

    /// Takes scene `scene` out with its clips (the rows below move up
    /// one); its clips playing stop. False for the set's last scene.
    pub fn delete_scene(&self, scene: usize) -> bool {
        self.end_recording(true);
        let Ok(mut set) = self.set.lock() else {
            return false;
        };
        let rows = self.scene_count();
        if rows <= 1 || scene >= rows {
            return false;
        }
        self.checkpoint_shift(&set, Edit::Other, Some((scene, false)));
        for t in set.iter_mut() {
            if scene < t.slots.len() {
                t.slots.remove(scene);
            }
        }
        if let Ok(mut s) = self.scenes.lock() {
            if scene < s.len() {
                s.remove(scene);
            }
        }
        self.send(Command::Scenes {
            at: scene,
            insert: false,
            program: Program::compile(&set),
        });
        drop(set);
        self.scenes_moved(scene, false);
        self.bump();
        true
    }

    /// Names scene `scene`; an empty name shows its number.
    pub fn rename_scene(&self, scene: usize, name: &str) {
        self.edit_scene(scene, |s| s.name = name.trim().to_string());
    }

    /// Colours scene `scene`, or takes its colour away.
    pub fn set_scene_color(&self, scene: usize, color: Option<u32>) {
        self.edit_scene(scene, |s| s.color = color);
    }

    fn edit_scene(&self, scene: usize, f: impl FnOnce(&mut Scene)) {
        let Ok(set) = self.set.lock() else {
            return;
        };
        if scene >= self.scene_count() {
            return;
        }
        self.checkpoint(&set, Edit::Other);
        drop(set);
        if let Ok(mut s) = self.scenes.lock() {
            if let Some(s) = s.get_mut(scene) {
                f(s);
            }
        }
        self.bump();
    }

    /// Keeps the selected scene, a recording and Arrangement Record's
    /// takes on their rows once a scene went in at `at` (`insert`) or
    /// came out there.
    fn scenes_moved(&self, at: usize, insert: bool) {
        let moved = |s: usize| -> Option<usize> {
            if s < at {
                Some(s)
            } else if insert {
                Some(s + 1)
            } else if s == at {
                None
            } else {
                Some(s - 1)
            }
        };
        if let Some(s) = self.selected_scene() {
            let rows = self.scene_count();
            let s = moved(s).unwrap_or(at).min(rows.saturating_sub(1));
            self.selected_scene.store(s as i32, Ordering::Relaxed);
        }
        if let Ok(mut rec) = self.recording.lock() {
            if let Some(r) = rec.as_mut() {
                match moved(r.scene) {
                    Some(s) => r.scene = s,
                    None => *rec = None,
                }
            }
        }
        if let Ok(mut arr) = self.arr_record.lock() {
            if let Some(a) = arr.as_mut() {
                for take in a.open.values_mut() {
                    if let Some(s) = moved(take.scene) {
                        take.scene = s;
                    }
                }
            }
        }
    }

    // -------------------------------------------------------- clips

    /// The first empty slot on the track from `from` down.
    pub fn next_empty(&self, track: usize, from: usize) -> Option<usize> {
        let set = self.set.lock().ok()?;
        let slots = &set.get(track)?.slots;
        (from..slots.len()).find(|&s| slots[s].is_none())
    }

    /// What a slot shows: its clip's name, loop length in beats and own
    /// colour; None when it is empty.
    pub fn slot_view(&self, track: usize, scene: usize) -> Option<(String, f64, Option<u32>)> {
        let set = self.set.lock().ok()?;
        let c = set.get(track)?.slots.get(scene)?.as_ref()?;
        Some((c.name.clone(), c.beats, c.color))
    }

    /// The clip in a slot, as the set has it.
    pub fn clip(&self, track: usize, scene: usize) -> Option<Clip> {
        let set = self.set.lock().ok()?;
        set.get(track)?.slots.get(scene)?.clone()
    }

    /// Puts `clip` in a slot over what is there, or with None empties it.
    /// Recordings only go to audio tracks and note clips only to the
    /// others; a frozen track takes nothing. One undo step.
    pub fn put_clip(&self, track: usize, scene: usize, clip: Option<Clip>) -> bool {
        if self.frozen(track) {
            return false;
        }
        if clip.is_none() && self.recording() == Some((track, scene)) {
            self.end_recording(false);
        }
        let Ok(mut set) = self.set.lock() else {
            return false;
        };
        let fits = set.get(track).is_some_and(|t| {
            scene < t.slots.len()
                && clip
                    .as_ref()
                    .is_none_or(|c| (t.sound == Sound::Audio) == c.audio.is_some())
        });
        if !fits {
            return false;
        }
        self.checkpoint(&set, Edit::Other);
        set[track].slots[scene] = clip;
        self.send(Command::Program(Program::compile(&set)));
        drop(set);
        self.bump();
        true
    }

    /// Moves a slot's clip to another slot (over what is there), or with
    /// `copy` copies it. One undo step.
    pub fn move_clip(&self, from: (usize, usize), to: (usize, usize), copy: bool) -> bool {
        if from == to || self.frozen(from.0) || self.frozen(to.0) {
            return false;
        }
        let Ok(mut set) = self.set.lock() else {
            return false;
        };
        let Some(mut clip) = set
            .get(from.0)
            .and_then(|t| t.slots.get(from.1).cloned().flatten())
        else {
            return false;
        };
        // On another track it keeps the colour it showed.
        if from.0 != to.0 && clip.color.is_none() {
            clip.color = set[from.0].color;
        }
        let fits = set.get(to.0).is_some_and(|t| {
            to.1 < t.slots.len() && (t.sound == Sound::Audio) == clip.audio.is_some()
        });
        if !fits {
            return false;
        }
        self.checkpoint(&set, Edit::Other);
        if !copy {
            set[from.0].slots[from.1] = None;
        }
        set[to.0].slots[to.1] = Some(clip);
        self.send(Command::Program(Program::compile(&set)));
        drop(set);
        self.bump();
        true
    }

    /// Copies a slot's clip into the next empty slot below it (a scene is
    /// put in when there is none), selects it and returns its scene.
    pub fn duplicate_clip(&self, track: usize, scene: usize) -> Option<usize> {
        self.clip(track, scene)?;
        let to = match self.next_empty(track, scene + 1) {
            Some(s) => s,
            None => {
                let at = self.scene_count();
                if !self.insert_scene(at) {
                    return None;
                }
                at
            }
        };
        if !self.move_clip((track, scene), (track, to), true) {
            return None;
        }
        self.select(track, Some(to));
        Some(to)
    }

    /// Names a slot's clip.
    pub fn rename_clip(&self, track: usize, scene: usize, name: &str) -> bool {
        let name = name.trim().to_string();
        self.edit_clip(track, scene, |c| c.name = name)
    }

    /// Colours a slot's clip, or with None gives it the track's colour.
    pub fn set_clip_color(&self, track: usize, scene: usize, color: Option<u32>) -> bool {
        self.edit_clip(track, scene, |c| c.color = color)
    }

    /// Changes a slot's clip's launch settings as one undo step.
    pub fn set_launch(&self, track: usize, scene: usize, f: impl FnOnce(&mut Launch)) -> bool {
        self.edit_clip(track, scene, |c| f(&mut c.launch))
    }

    /// Makes one change to the audio clip in a slot from its editor (see
    /// [`AudioSet`]), as one undo step with the changes just before it.
    pub fn set_audio(&self, track: usize, scene: usize, set: crate::clip::AudioSet) -> bool {
        let changes = self
            .clip(track, scene)
            .is_some_and(|mut c| c.set_audio(set));
        changes
            && self.edit_clip(track, scene, |c| {
                c.set_audio(set);
            })
    }

    /// Changes a slot's clip as one undo step; false for an empty slot.
    fn edit_clip(&self, track: usize, scene: usize, f: impl FnOnce(&mut Clip)) -> bool {
        let Ok(mut set) = self.set.lock() else {
            return false;
        };
        if set
            .get(track)
            .and_then(|t| t.slots.get(scene))
            .is_none_or(Option::is_none)
        {
            return false;
        }
        self.checkpoint(&set, Edit::Clip(track, scene));
        if let Some(c) = set[track].slots[scene].as_mut() {
            f(c);
        }
        self.send(Command::Program(Program::compile(&set)));
        drop(set);
        self.bump();
        true
    }

    /// Copies the clip in `from_track`'s slot `from` to `to_track`'s slot
    /// `to`, over what is there. Recordings only go to audio tracks, and
    /// note clips only to the others.
    pub fn copy_clip(&self, from_track: usize, from: usize, to_track: usize, to: usize) -> bool {
        if (from_track, from) == (to_track, to) {
            return false;
        }
        let Ok(mut set) = self.set.lock() else {
            return false;
        };
        let Some(clip) = set
            .get(from_track)
            .and_then(|t| t.slots.get(from).cloned().flatten())
        else {
            return false;
        };
        let fits = set.get(to_track).is_some_and(|t| {
            (t.sound == Sound::Audio) == clip.audio.is_some() && to < t.slots.len()
        });
        if !fits {
            return false;
        }
        self.checkpoint(&set, Edit::Other);
        set[to_track].slots[to] = Some(clip);
        self.send(Command::Program(Program::compile(&set)));
        drop(set);
        self.bump();
        true
    }

    /// Doubles a note clip's loop: what plays in it is copied after it,
    /// over any notes there.
    pub fn double_loop(&self, track: usize, scene: usize) -> bool {
        if !self
            .with_clip(track, scene, |c| c.stages.is_none() && c.audio.is_none())
            .unwrap_or(false)
        {
            return false;
        }
        self.edit_notes(track, scene, |c| {
            let (from, len) = (c.loop_start, c.beats);
            let (to, end) = (from + len, from + 2.0 * len);
            c.notes.retain(|n| n.start < to || n.start >= end);
            let copies: Vec<Note> = c
                .notes
                .iter()
                .filter(|n| n.start >= from && n.start < to)
                .map(|n| Note {
                    start: n.start + len,
                    ..*n
                })
                .collect();
            c.notes.extend(copies);
            c.beats = 2.0 * len;
        })
    }

    pub fn quantize(&self) -> Quantize {
        match self.quantize.load(Ordering::Relaxed) {
            1 => Quantize::Beat,
            2 => Quantize::Off,
            _ => Quantize::Bar,
        }
    }

    pub fn next_quantize(&self) -> Quantize {
        let q = self.quantize().next();
        self.quantize.store(
            match q {
                Quantize::Bar => 0,
                Quantize::Beat => 1,
                Quantize::Off => 2,
            },
            Ordering::Relaxed,
        );
        self.send(Command::Quantize(q));
        self.bump();
        q
    }

    /// Plays `pitch` on `track`'s instrument now; velocity 0 ends it.
    pub fn note(&self, track: usize, pitch: u8, velocity: f32) {
        if track < self.tracks().len() {
            self.send(Command::Note {
                track,
                pitch,
                velocity,
            });
            self.record_note(track, pitch, velocity);
        }
    }

    // ------------------------------------------------------- selection

    pub fn selected_track(&self) -> usize {
        self.selected_track.load(Ordering::Relaxed)
    }

    pub fn selected_scene(&self) -> Option<usize> {
        usize::try_from(self.selected_scene.load(Ordering::Relaxed)).ok()
    }

    pub fn select(&self, track: usize, scene: Option<usize>) {
        if track < self.tracks().len() {
            self.selected_track.store(track, Ordering::Relaxed);
        }
        self.selected_scene.store(
            scene.map_or(-1, |s| s.min(self.scene_count().saturating_sub(1)) as i32),
            Ordering::Relaxed,
        );
        self.bump();
    }

    pub fn select_track(&self, track: usize) {
        self.select(track, self.selected_scene());
    }

    // ----------------------------------------------------------- mixer

    pub fn mix(&self, track: usize, which: Mix) -> f32 {
        self.mix
            .get(track)
            .map_or(0.0, |m| load(&m[which as usize]))
    }

    pub fn set_mix(&self, track: usize, which: Mix, value: f32) {
        let Some(m) = self.mix.get(track) else { return };
        let v = value.clamp(0.0, 1.0);
        store(&m[which as usize], v);
        match which {
            Mix::Volume => self.send(Command::Volume {
                track,
                gain: fader_gain(v),
            }),
            Mix::Pan => self.send(Command::Pan { track, pan: v }),
            // To returns A and B, when the set has them.
            Mix::SendA => self.send(Command::Send {
                track,
                bus: 0,
                level: v,
            }),
            Mix::SendB => self.send(Command::Send {
                track,
                bus: 1,
                level: v,
            }),
        }
        self.bump();
    }

    /// Return `bus`'s fader (0..1), or none while `muted`.
    pub fn set_return_volume(&self, bus: usize, value: f32, muted: bool) {
        let gain = if muted {
            0.0
        } else {
            fader_gain(value.clamp(0.0, 1.0))
        };
        self.send(Command::ReturnVolume { bus, gain });
        self.bump();
    }

    pub fn main_volume(&self) -> f32 {
        load(&self.main)
    }

    pub fn set_main_volume(&self, value: f32) {
        let v = value.clamp(0.0, 1.0);
        store(&self.main, v);
        self.send(Command::MainVolume(fader_gain(v)));
        self.bump();
    }

    /// The main mix's pan, 0 (left) to 1 (right).
    pub fn set_main_pan(&self, pan: f32) {
        self.send(Command::MainPan(pan.clamp(0.0, 1.0)));
        self.bump();
    }

    /// Return `bus`'s pan, 0 (left) to 1 (right).
    pub fn set_return_pan(&self, bus: usize, pan: f32) {
        self.send(Command::ReturnPan {
            bus,
            pan: pan.clamp(0.0, 1.0),
        });
        self.bump();
    }

    /// Plays track `track` in the headphones (before its fader and mute),
    /// or stops.
    pub fn set_cue(&self, track: usize, on: bool) {
        self.send(Command::Cue { track, on });
        self.bump();
    }

    // ----------------------------------------------------- instruments

    pub fn param(&self, track: usize, index: usize) -> f32 {
        self.params
            .get(track)
            .and_then(|p| p.get(index))
            .map_or(0.0, load)
    }

    pub fn set_param(&self, track: usize, index: usize, value: f32) {
        let Some(a) = self.params.get(track).and_then(|p| p.get(index)) else {
            return;
        };
        let v = value.clamp(0.0, 1.0);
        store(a, v);
        self.send(Command::Param {
            track,
            index,
            value: v,
        });
        self.bump();
    }

    /// Knob `index` of `track` at `value`, as text.
    pub fn param_text_at(&self, track: usize, index: usize, value: f32) -> String {
        let drums = self.tracks().get(track).is_some_and(|t| t.drums());
        sound::param_text(drums, index, value)
    }

    /// Knob `index` of `track` as text.
    pub fn param_text(&self, track: usize, index: usize) -> String {
        let drums = self.tracks().get(track).is_some_and(|t| t.drums());
        sound::param_text(drums, index, self.param(track, index))
    }

    pub fn param_name(&self, track: usize, index: usize) -> &'static str {
        let drums = self.tracks().get(track).is_some_and(|t| t.drums());
        sound::params(drums)[index.min(PARAMS - 1)]
    }
}

/// The chains, locked for an edit: each change goes to the list and to the
/// audio thread together.
pub struct ChainEdit<'a> {
    chains: &'a mut Vec<Vec<DeviceInfo>>,
    controls: &'a Controls,
}

impl ChainEdit<'_> {
    pub fn chain(&self, track: usize) -> &[DeviceInfo] {
        self.chains.get(track).map_or(&[], |c| c.as_slice())
    }

    /// Puts `device` in `track`'s chain at `at` (or its end); `slot` is
    /// what plays it, None for a plug-in that is still starting. Returns
    /// where it went.
    pub fn insert(
        &mut self,
        track: usize,
        at: usize,
        device: DeviceInfo,
        slot: Option<Box<crate::engine::PluginSlot>>,
    ) -> Option<usize> {
        let chain = self.chains.get_mut(track)?;
        let at = at.min(chain.len());
        chain.insert(at, device);
        self.controls.send(Command::Insert { track, at, slot });
        Some(at)
    }

    /// Takes the device at `at` out of `track`'s chain.
    pub fn remove(&mut self, track: usize, at: usize) -> Option<DeviceInfo> {
        let chain = self.chains.get_mut(track)?;
        if at >= chain.len() {
            return None;
        }
        let d = chain.remove(at);
        self.controls.send(Command::Remove { track, at });
        Some(d)
    }

    /// Swaps the device at `at` for `device` in the same place; `slot`
    /// plays it. Returns the one it replaced.
    pub fn replace(
        &mut self,
        track: usize,
        at: usize,
        device: DeviceInfo,
        slot: Option<Box<crate::engine::PluginSlot>>,
    ) -> Option<DeviceInfo> {
        let place = self.chains.get_mut(track)?.get_mut(at)?;
        let old = std::mem::replace(place, device);
        self.controls.send(Command::Replace { track, at, slot });
        Some(old)
    }

    /// Moves a device: to another place in its chain, or to `to_track`'s
    /// chain at `to`. `to` counts places once the device has left.
    pub fn move_device(&mut self, track: usize, from: usize, to_track: usize, to: usize) -> bool {
        if to_track >= self.chains.len() || from >= self.chain(track).len() {
            return false;
        }
        let d = self.chains[track].remove(from);
        let to = to.min(self.chains[to_track].len());
        self.chains[to_track].insert(to, d);
        if to_track == track {
            if to != from {
                self.controls.send(Command::Move { track, from, to });
            }
        } else {
            self.controls.send(Command::Transfer {
                from_track: track,
                from,
                to_track,
                to,
            });
        }
        true
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_dropped_device_lands_on_a_track_that_can_take_it() {
        // MIDI, audio, MIDI.
        let tracks = [false, true, false];
        assert_eq!(landing(&tracks, 0, true), Landing::Track(0));
        assert_eq!(landing(&tracks, 1, false), Landing::Track(1));
        // An instrument on an audio track: a new MIDI track beside it.
        assert_eq!(
            landing(&tracks, 1, true),
            Landing::NewTrack {
                at: 2,
                audio: false
            }
        );
        // After the last track: a new one, of the kind the device needs.
        assert_eq!(
            landing(&tracks, 3, true),
            Landing::NewTrack {
                at: 3,
                audio: false
            }
        );
        assert_eq!(
            landing(&tracks, 9, false),
            Landing::NewTrack { at: 3, audio: true }
        );
    }

    use super::*;
    use crate::clip::SCENES;

    #[test]
    fn faders_and_text() {
        assert_eq!(fader_gain(0.0), 0.0);
        assert!((fader_gain(UNITY) - 1.0).abs() < 1e-5);
        assert_eq!(fader_text(UNITY), "0.0");
        assert_eq!(pan_text(0.5), "C");
        assert_eq!(pan_text(0.25), "25L");
        assert_eq!(pan_text(1.0), "50R");
    }

    #[test]
    fn changes_reach_the_audio_thread() {
        let set = crate::clip::demo_set();
        let (tx, mut rx) = rtrb::RingBuffer::new(16);
        let monitor = crate::engine::Studio::new(&set, 48_000.0, 120.0).1.monitor;
        let c = Controls::new(&set, &[0; 4], tx, monitor);
        let v0 = c.version();
        c.set_mix(1, Mix::Pan, 0.2);
        c.set_param(0, 1, 0.3);
        assert!(c.version() > v0);
        assert!(matches!(rx.pop(), Ok(Command::Pan { track: 1, .. })));
        assert!(matches!(
            rx.pop(),
            Ok(Command::Param {
                track: 0,
                index: 1,
                ..
            })
        ));
        assert_eq!(c.param_name(0, 1), "Length");
        assert!(c.has_clip(0, 0));
    }

    #[test]
    fn takes_comp_and_undo() {
        use crate::arrangement::Placed;
        use crate::clip::Clip;
        let mut set = crate::clip::demo_set();
        set[0].arrangement = vec![Placed::new(0.0, 8.0, Clip::new("one", 8.0, Vec::new()))];
        let (tx, _rx) = rtrb::RingBuffer::new(256);
        let monitor = crate::engine::Studio::new(&set, 48_000.0, 120.0).1.monitor;
        let c = Controls::new(&set, &[0; 4], tx, monitor);
        // No take from an empty comp, and no undo step for it.
        assert_eq!(c.new_take(1), None);
        assert!(!c.can_undo());
        assert_eq!(c.new_take(0).as_deref(), Some("Take 1"));
        // Play something else, then pick the first pass back in the middle.
        c.edit_arrangement(0, |clips, _| {
            clips[0].clip.name = "two".into();
        });
        assert!(c.pick_take(0, 0, 2.0, 4.0));
        let names: Vec<_> = c
            .arrangement(0)
            .iter()
            .map(|p| p.clip.name.clone())
            .collect();
        assert_eq!(names, ["two", "one", "two"]);
        assert!(!c.pick_take(0, 3, 0.0, 1.0));
        assert!(c.undo(false));
        assert_eq!(c.arrangement(0).len(), 1);
        assert!(c.remove_take(0, 0));
        assert!(c.takes(0).is_empty());
    }

    /// An audio track's input recorded into an empty slot: a WAV of whole
    /// bars, warped to the song, that plays back.
    #[test]
    fn records_audio_into_a_slot() {
        use crate::engine::{SlotState, Studio};
        let mut set = vec![Track::new("Mic", Sound::Audio, vec![None; SCENES])];
        set[0].io.audio_in = Some((0, false));
        set[0].io.armed = true;
        let (mut studio, remote) = Studio::new(&set, 48_000.0, 120.0);
        let (mut tx, rx) = rtrb::RingBuffer::new(48_000);
        studio.set_input(rx, 1);
        let c = Controls::new(&set, &[0; 4], remote.commands, remote.monitor.clone());
        let dir = std::env::temp_dir().join(format!("studio-take-{}", std::process::id()));
        c.set_take_folder(dir.clone());
        let m = remote.monitor;
        assert!(c.record(0, 2));
        assert_eq!(c.recording(), Some((0, 2)));
        let mut out = vec![[0.0f32; 2]; 256];
        // One and a half bars at 120 BPM: 3 seconds of a steady 0.25.
        for _ in 0..(3 * 48_000 / 256) {
            for _ in 0..256 {
                let _ = tx.push(0.25);
            }
            studio.process(&mut out);
            c.record_tick();
        }
        assert_eq!(m.slot(0, 2), SlotState::Playing);
        // Recording again stops it.
        assert!(c.record(0, 2));
        assert_eq!(c.recording(), None);
        let clip = c.clip(0, 2).expect("recorded clip");
        assert_eq!(clip.beats, 8.0, "two whole bars");
        let a = clip.audio.expect("audio");
        assert!(a.path.starts_with(&dir) && a.path.exists(), "{:?}", a.path);
        assert_eq!(a.warp, vec![(0.0, 0.0), (8.0, 4.0)]);
        let wav = hound::WavReader::open(&a.path).expect("wav");
        let frames = wav.duration() as f64;
        assert!((frames / 48_000.0 - 3.0).abs() < 0.05, "{frames}");
        let data = a.data.expect("decoded");
        assert_eq!(data.sample_rate, 48_000);
        let _ = std::fs::remove_dir_all(dir);
        // MIDI-style refusals: a slot with a clip isn't recorded over.
        assert!(!c.record(0, 2));
    }

    #[test]
    fn scenes_go_in_and_out_with_the_clips_playing() {
        use crate::engine::{SlotState, Studio};
        let set = crate::clip::demo_set();
        let (mut studio, remote) = Studio::new(&set, 48_000.0, 120.0);
        let c = Controls::new(&set, &[0; 4], remote.commands, remote.monitor.clone());
        let m = remote.monitor;
        let mut out = vec![[0.0f32; 2]; 256];
        let mut run = |studio: &mut Studio, blocks: usize| {
            for _ in 0..blocks {
                studio.process(&mut out);
            }
        };
        c.set_scenes(vec![Scene {
            name: "Intro".into(),
            color: None,
        }]);
        assert_eq!(c.scene_count(), SCENES);
        assert_eq!(
            (c.scene_name(0), c.scene_name(1)),
            ("Intro".into(), "2".into())
        );
        let name = |t, s| c.clip_info(t, s).map(|(n, _)| n);
        let second = name(0, 1);
        c.launch(0, 1);
        run(&mut studio, 400);
        assert_eq!(m.slot(0, 1), SlotState::Playing);
        // A scene above it: the clip plays on, a row down.
        assert!(c.insert_scene(0));
        run(&mut studio, 2);
        assert_eq!(c.scene_count(), SCENES + 1);
        assert_eq!(name(0, 2), second);
        assert_eq!(m.slot(0, 2), SlotState::Playing);
        assert_eq!(m.slot(0, 0), SlotState::Empty);
        assert_eq!(c.scene_name(1), "Intro");
        // Duplicated: a copy below, selected; the original keeps playing.
        assert!(c.duplicate_scene(2));
        run(&mut studio, 2);
        assert_eq!((name(0, 3), c.selected_scene()), (second.clone(), Some(3)));
        assert_eq!(m.slot(0, 2), SlotState::Playing);
        // Undo takes the copy out, then the empty scene; the clip follows.
        assert!(c.undo(false) && c.undo(false));
        run(&mut studio, 2);
        assert_eq!(c.scene_count(), SCENES);
        assert_eq!(m.slot(0, 1), SlotState::Playing);
        assert_eq!(c.scene_name(0), "Intro");
        assert!(c.undo(true));
        run(&mut studio, 2);
        assert_eq!(m.slot(0, 2), SlotState::Playing);
        // Its own scene taken out: it stops at the next launch point.
        assert!(c.delete_scene(2));
        run(&mut studio, 400);
        assert_eq!(c.scene_count(), SCENES);
        assert!((0..SCENES).all(|s| m.slot(0, s) != SlotState::Playing));
        c.rename_scene(0, "  Verse ");
        assert_eq!(c.scene_name(0), "Verse");
        // The last scene stays.
        while c.scene_count() > 1 {
            assert!(c.delete_scene(0));
        }
        assert!(!c.delete_scene(0));
        assert!(c.snapshot().iter().all(|t| t.slots.len() == 1));
    }

    #[test]
    fn mute_solo_tap_tempo_and_clip_copies() {
        let mut set = crate::clip::demo_set();
        set[0].slots[6] = None;
        set[0].slots[7] = None;
        let (tx, mut rx) = rtrb::RingBuffer::new(64);
        let monitor = crate::engine::Studio::new(&set, 48_000.0, 120.0).1.monitor;
        let c = Controls::new(&set, &[0; 4], tx, monitor);
        c.toggle_mute(1);
        assert!(c.muted(1));
        assert!(matches!(rx.pop(), Ok(Command::Audible(0b1101))));
        c.toggle_solo(2, false);
        c.toggle_solo(3, true);
        assert!(c.soloed(2) && c.soloed(3) && c.any_solo());
        // Soloing alone takes the others' solos off.
        c.toggle_solo(0, false);
        assert!(c.soloed(0) && !c.soloed(2) && !c.soloed(3));
        assert!(c.snapshot()[1].muted && c.snapshot()[0].solo);

        // Taps half a second apart: 120 BPM.
        let t0 = std::time::Instant::now();
        let half = std::time::Duration::from_millis(500);
        assert_eq!(c.tap_tempo(t0), None);
        assert_eq!(c.tap_tempo(t0 + half).map(|b| b.round()), Some(120.0));
        assert_eq!(c.tap_tempo(t0 + half * 2).map(|b| b.round()), Some(120.0));
        // After a long pause the count starts again.
        assert_eq!(c.tap_tempo(t0 + half * 10), None);

        c.toggle_metronome();
        assert!(c.metronome());

        // Copy into the first empty slot, then double its loop.
        let (beats, notes) = c.notes(0, 0).expect("a note clip");
        let to = c.next_empty(0, 0).expect("an empty slot");
        assert!(c.copy_clip(0, 0, 0, to));
        assert!(!c.copy_clip(0, 0, 0, 0), "not onto itself");
        assert_eq!(
            c.notes(0, to).map(|(b, n)| (b, n.len())),
            Some((beats, notes.len()))
        );
        assert!(c.double_loop(0, to));
        let (b2, n2) = c.notes(0, to).expect("still a note clip");
        assert_eq!(b2, beats * 2.0);
        assert_eq!(n2.len(), notes.len() * 2);
        assert!(n2.iter().any(|n| n.start >= beats));
        assert!(!c.double_loop(0, c.next_empty(0, 0).expect("empty")));
    }

    /// A studio and its controls, with the audio thread run by hand.
    fn live(set: &[Track]) -> (crate::engine::Studio, Controls) {
        let (studio, r) = crate::engine::Studio::new(set, 48_000.0, 120.0);
        let c = Controls::new(set, &[0; 4], r.commands, r.monitor);
        (studio, c)
    }

    /// Runs the studio on until the song's beat is past `beat`.
    fn until(studio: &mut crate::engine::Studio, c: &Controls, beat: f64) {
        let mut out = vec![[0.0f32; 2]; 256];
        for _ in 0..20_000 {
            studio.process(&mut out);
            c.record_tick();
            if c.monitor.beat() >= beat {
                return;
            }
        }
        panic!("the song never got to beat {beat}");
    }

    #[test]
    fn arrangement_record_writes_the_session_clips_played() {
        let mut t = Track::new("Keys", Sound::Lead, vec![None; SCENES]);
        t.slots[0] = Some(Clip::new("A", 4.0, vec![Note::new(0.0, 1.0, 60, 1.0)]));
        t.slots[1] = Some(Clip::new("B", 2.0, vec![Note::new(0.0, 1.0, 62, 1.0)]));
        let (mut studio, c) = live(&[t]);
        let tick = |studio: &mut crate::engine::Studio, beat: f64| {
            let mut out = vec![[0.0f32; 2]; 256];
            for _ in 0..20_000 {
                studio.process(&mut out);
                c.arrangement_record_tick();
                if c.monitor.beat() >= beat {
                    return;
                }
            }
            panic!("never got to {beat}");
        };
        c.set_arrangement_record(true);
        c.launch(0, 0);
        c.set_playing(true);
        tick(&mut studio, 6.0);
        // B from the next bar, then stopped a bar later.
        c.launch(0, 1);
        tick(&mut studio, 10.0);
        c.stop(0);
        tick(&mut studio, 13.0);
        c.set_arrangement_record(false);
        let arr = c.arrangement(0);
        let got: Vec<(&str, f64, f64, bool)> = arr
            .iter()
            .map(|p| (p.clip.name.as_str(), p.start, p.length, p.looped))
            .collect();
        assert_eq!(got, [("A", 0.0, 8.0, true), ("B", 8.0, 4.0, true)]);
        assert!(!c.arrangement_recording());
        // One undo takes them all out.
        assert!(c.undo(false));
        assert!(c.arrangement(0).is_empty());
    }

    #[test]
    fn recording_makes_a_clip_of_the_bars_played() {
        let mut set = crate::clip::demo_set();
        set[0].slots[7] = None;
        let (mut studio, c) = live(&set);
        assert!(c.record(0, 7));
        assert_eq!(c.recording(), Some((0, 7)));
        until(&mut studio, &c, 1.0);
        c.note(0, 60, 0.8);
        until(&mut studio, &c, 1.5);
        c.note(0, 60, 0.0);
        until(&mut studio, &c, 5.0);
        c.note(0, 64, 0.5);
        until(&mut studio, &c, 5.25);
        c.note(0, 64, 0.0);
        // Record again: it stops and the clip takes two bars.
        assert!(c.record(0, 7));
        assert_eq!(c.recording(), None);
        let (beats, notes) = c.notes(0, 7).expect("a note clip");
        assert_eq!(beats, 8.0);
        assert_eq!(notes.len(), 2);
        assert!((notes[0].start - 1.0).abs() < 0.05, "{:?}", notes[0]);
        assert!((notes[0].length - 0.5).abs() < 0.05, "{:?}", notes[0]);
        assert_eq!(notes[1].pitch, 64);
        assert!((notes[1].start - 5.0).abs() < 0.05);
        // Undo takes the recording away; redo brings it back.
        assert!(c.undo(false));
        assert!(!c.has_clip(0, 7));
        assert!(c.undo(true));
        assert_eq!(c.notes(0, 7).map(|n| n.1.len()), Some(2));
    }

    /// Under delay compensation everything is heard late, so a note
    /// played to what is heard is recorded that much earlier.
    #[test]
    fn a_recorded_note_lands_where_it_was_heard() {
        let mut set = crate::clip::demo_set();
        set[0].slots[7] = None;
        set[1].devices = vec![crate::clip::DeviceInfo {
            name: "Limiter".into(),
            kind: "Built-in".into(),
            on: true,
            plugin: None,
            builtin: Some(crate::devices::Settings::Limiter(
                crate::limiter::LimiterSettings {
                    lookahead: 2,
                    ..Default::default()
                },
            )),
        }];
        let (mut studio, c) = live(&set);
        studio.engine.compensate = true;
        assert!(c.record(0, 7));
        until(&mut studio, &c, 1.0);
        // 287 frames at 120 BPM and 48 kHz.
        let late = c.monitor.late_beats();
        assert!((late - 287.0 / 24_000.0).abs() < 1e-9, "{late}");
        assert_eq!(c.monitor.heard(), c.monitor.beat() - late);
        let played = c.monitor.beat();
        c.note(0, 60, 0.8);
        until(&mut studio, &c, 1.5);
        c.note(0, 60, 0.0);
        assert!(c.record(0, 7));
        let (_, notes) = c.notes(0, 7).expect("a note clip");
        assert!(
            (notes[0].start - (played - late)).abs() < 1e-9,
            "{:?}",
            notes[0]
        );
    }

    #[test]
    fn fixed_length_stops_the_recording_and_overdub_adds_notes() {
        let mut set = crate::clip::demo_set();
        set[0].slots[7] = None;
        let (mut studio, c) = live(&set);
        c.set_fixed_length(Some(1));
        assert!(c.record(0, 7));
        until(&mut studio, &c, 2.0);
        c.note(0, 62, 1.0);
        until(&mut studio, &c, 2.5);
        c.note(0, 62, 0.0);
        until(&mut studio, &c, 4.1);
        assert_eq!(c.recording(), None, "a bar in, it stopped");
        assert_eq!(c.notes(0, 7).map(|n| (n.0, n.1.len())), Some((4.0, 1)));
        // Overdub: the clip loops on, and a note played lands in it.
        assert!(c.record(0, 7));
        until(&mut studio, &c, 7.0);
        c.note(0, 67, 1.0);
        until(&mut studio, &c, 7.5);
        c.note(0, 67, 0.0);
        assert!(c.record(0, 7));
        let (beats, notes) = c.notes(0, 7).expect("still there");
        assert_eq!(beats, 4.0);
        let n = notes.iter().find(|n| n.pitch == 67).expect("overdubbed");
        assert!((n.start - 3.0).abs() < 0.05, "{n:?}");
    }

    #[test]
    fn undo_joins_quick_edits_to_the_same_clip() {
        let set = crate::clip::demo_set();
        let (_studio, c) = live(&set);
        let before = c.notes(0, 0).map(|n| n.1.len());
        for _ in 0..3 {
            c.edit_notes(0, 0, |clip| clip.notes.pop().map(|_| ()).unwrap_or(()));
        }
        c.toggle_mute(1);
        assert!(c.undo(false), "the mute");
        assert!(!c.muted(1));
        assert!(c.undo(false), "the three edits, as one");
        assert_eq!(c.notes(0, 0).map(|n| n.1.len()), before);
        assert!(!c.undo(false));
    }

    #[test]
    fn arrangement_edits_undo_one_at_a_time_with_their_locators() {
        use crate::arrangement::{Locator, Placed};
        let set = crate::clip::demo_set();
        let (_studio, c) = live(&set);
        let clip = crate::clip::Clip::new("c", 4.0, vec![]);
        for k in 0..2 {
            c.edit_arrangements(|tracks, t| {
                tracks[0]
                    .arrangement
                    .push(Placed::new(k as f64 * 8.0, 8.0, clip.clone()));
                t.locators.push(Locator {
                    name: format!("{k}"),
                    beat: k as f64 * 8.0,
                });
            });
        }
        assert_eq!(c.arrangement(0).len(), 2);
        assert!(c.undo(false), "the second edit alone");
        assert_eq!(c.arrangement(0).len(), 1);
        assert_eq!(c.timeline().locators.len(), 1);
        assert!(c.undo(true));
        assert_eq!(c.timeline().locators.len(), 2);
    }

    #[test]
    fn a_tracklist_edit_is_one_undo_step() {
        use crate::arrangement::Placed;
        use crate::tracklist::Edit;
        let song = |name: &str, length: f64| {
            let mut clip = crate::clip::Clip::new(name, length, vec![]);
            clip.audio = Some(crate::clip::AudioClip {
                path: format!("{name}.wav").into(),
                data: None,
                stream: None,
                warp: Vec::new(),
                start: 0.0,
                gain: 1.0,
                vinyl: false,
                pitch: 0.0,
                begin: None,
                once: false,
            });
            Placed::new(0.0, length, clip)
        };
        // Songs play on audio tracks only: the demo set has none.
        let (_demo, c) = live(&crate::clip::demo_set());
        let first = Edit::Insert {
            at: 0,
            placed: song("a", 64.0),
            mix: crate::tracklist::MIX_BEATS,
        };
        assert_eq!(c.edit_tracklist(first), None);
        let decks: Vec<Track> = (1..=2)
            .map(|n| Track::new(&format!("Deck {n}"), Sound::Audio, vec![None; SCENES]))
            .collect();
        let (_studio, c) = live(&decks);
        assert_eq!(
            c.edit_tracklist(Edit::Insert {
                at: 0,
                placed: song("a", 64.0),
                mix: crate::tracklist::MIX_BEATS
            }),
            Some(0)
        );
        assert_eq!(
            c.edit_tracklist(Edit::Insert {
                at: 1,
                placed: song("b", 64.0),
                mix: crate::tracklist::MIX_BEATS
            }),
            Some(1)
        );
        let names = |c: &Controls| -> Vec<String> {
            c.songs().into_iter().map(|(_, p)| p.clip.name).collect()
        };
        assert_eq!(names(&c), ["a", "b"]);
        // Nowhere to go: no change, no undo step.
        assert_eq!(c.edit_tracklist(Edit::Move { from: 0, to: 1 }), None);
        assert_eq!(c.edit_tracklist(Edit::Move { from: 1, to: 0 }), Some(0));
        assert_eq!(names(&c), ["b", "a"]);
        assert!(c.undo(false));
        assert_eq!(names(&c), ["a", "b"]);
    }

    #[test]
    fn a_snapshot_keeps_the_mixer_and_knobs_and_opens_with_them() {
        let set = crate::clip::demo_set();
        let (tx, _rx) = rtrb::RingBuffer::new(64);
        let monitor = crate::engine::Studio::new(&set, 48_000.0, 120.0).1.monitor;
        let c = Controls::new(&set, &[0; 4], tx, monitor);
        c.set_mix(2, Mix::Volume, 0.4);
        c.set_mix(2, Mix::SendB, 0.6);
        c.set_param(1, 3, 0.25);
        c.edit_io(3, |io| io.armed = true);
        let saved = c.snapshot();
        assert_eq!(saved[2].volume, Some(0.4));
        assert_eq!(saved[2].sends, [0.0, 0.6]);
        assert_eq!(saved[1].params.map(|p| p[3]), Some(0.25));
        assert!(saved[3].io.armed);

        let (tx, _rx) = rtrb::RingBuffer::new(64);
        let monitor = crate::engine::Studio::new(&saved, 48_000.0, 120.0)
            .1
            .monitor;
        let again = Controls::new(&saved, &[0; 4], tx, monitor);
        assert_eq!(again.mix(2, Mix::SendB), 0.6);
        assert_eq!(again.param(1, 3), 0.25);
        assert!(again.io(3).armed);
    }
}

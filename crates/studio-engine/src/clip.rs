//! MIDI clips and the demo set the test app opens with.

use crate::sound::{CLAP, CLOSED_HAT, KICK, OPEN_HAT, PARAMS, RIM, SNARE};
use crate::steps::{self, Layer, Stages};
use opendj_engine::track::Audio;
use std::path::PathBuf;
use std::sync::Arc;

/// A note in a clip, in beats from the clip's start.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Note {
    pub start: f64,
    pub length: f64,
    pub pitch: u8,
    pub velocity: f32,
    /// The chance it plays each time round, 0..1.
    pub chance: f32,
    /// Deactivated: kept in the clip but silent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
}

impl Note {
    pub fn new(start: f64, length: f64, pitch: u8, velocity: f32) -> Note {
        Note {
            start,
            length,
            pitch,
            velocity,
            chance: 1.0,
            muted: false,
        }
    }

    pub fn end(&self) -> f64 {
        self.start + self.length
    }
}

/// Where a stage clip sets the instrument's knobs: each lock or, for
/// `None`, the knob as the track has it.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Lock {
    pub start: f64,
    pub values: [Option<f32>; PARAMS],
    /// How far towards the locked values, 0..1.
    pub amount: f32,
}

/// A looping MIDI clip.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Clip {
    pub name: String,
    /// Loop length in beats.
    pub beats: f64,
    /// Where the loop starts, in beats from the clip's start (note clips
    /// only). Notes before or after the loop stay in the clip, silent.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub loop_start: f64,
    /// Sorted by start, in beats from the clip's start.
    pub notes: Vec<Note>,
    /// Knob changes by stage (stage clips only), sorted by start.
    pub locks: Vec<Lock>,
    /// Where each stage starts and which it is (stage clips only).
    pub stage_starts: Vec<(f64, u8)>,
    /// What it was made from, when it is a stage clip.
    pub stages: Option<Box<Stages>>,
    /// The recording it plays, when it is an audio clip.
    pub audio: Option<AudioClip>,
    /// Its own colour (0xRRGGBB); None shows the track's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    /// How its launch button plays it and what comes after it.
    #[serde(default, skip_serializing_if = "Launch::is_default")]
    pub launch: Launch,
}

/// What a clip's launch button does while it is held and let go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LaunchMode {
    /// Press starts it; letting go does nothing.
    #[default]
    Trigger,
    /// Plays while held, stops when let go.
    Gate,
    /// Press starts it, the next press stops it.
    Toggle,
    /// Starts again on every launch point while held, stops when let go.
    Repeat,
}

impl LaunchMode {
    pub const ALL: [LaunchMode; 4] = [
        LaunchMode::Trigger,
        LaunchMode::Gate,
        LaunchMode::Toggle,
        LaunchMode::Repeat,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LaunchMode::Trigger => "Trigger",
            LaunchMode::Gate => "Gate",
            LaunchMode::Toggle => "Toggle",
            LaunchMode::Repeat => "Repeat",
        }
    }
}

/// A clip's own launch quantization, as Live lists them: the grid in
/// beats (4/4 bars) and its name. Grid 0 is None.
pub const LAUNCH_GRIDS: [(f64, &str); 14] = [
    (0.0, "None"),
    (32.0, "8 Bars"),
    (16.0, "4 Bars"),
    (8.0, "2 Bars"),
    (4.0, "1 Bar"),
    (2.0, "1/2"),
    (4.0 / 3.0, "1/2T"),
    (1.0, "1/4"),
    (2.0 / 3.0, "1/4T"),
    (0.5, "1/8"),
    (1.0 / 3.0, "1/8T"),
    (0.25, "1/16"),
    (1.0 / 6.0, "1/16T"),
    (0.125, "1/32"),
];

/// What a follow action does when its time comes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FollowAction {
    /// The clip plays on.
    #[default]
    None,
    Stop,
    /// The clip starts again.
    Again,
    Previous,
    Next,
    First,
    Last,
    /// Any clip on the track, this one too.
    Any,
    /// Any other clip on the track.
    Other,
    /// The clip in this scene (0-based).
    Jump(usize),
}

impl FollowAction {
    /// The actions without a scene, in the order menus list them.
    pub const ALL: [FollowAction; 9] = [
        FollowAction::None,
        FollowAction::Stop,
        FollowAction::Again,
        FollowAction::Previous,
        FollowAction::Next,
        FollowAction::First,
        FollowAction::Last,
        FollowAction::Any,
        FollowAction::Other,
    ];

    pub fn label(self) -> String {
        match self {
            FollowAction::None => "No Action".into(),
            FollowAction::Stop => "Stop".into(),
            FollowAction::Again => "Play Again".into(),
            FollowAction::Previous => "Previous".into(),
            FollowAction::Next => "Next".into(),
            FollowAction::First => "First".into(),
            FollowAction::Last => "Last".into(),
            FollowAction::Any => "Any".into(),
            FollowAction::Other => "Other".into(),
            FollowAction::Jump(s) => format!("Jump to {}", s + 1),
        }
    }
}

/// What happens when a clip has played for a while: action A or B, picked
/// by chance.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Follow {
    /// Beats after the launch; 0 follows the clip's length (`times` loops).
    pub after: f64,
    /// Loops of the clip before the action, when `after` is 0.
    pub times: u32,
    pub a: FollowAction,
    pub b: FollowAction,
    /// The chance of A, 0..1; B gets the rest.
    pub chance_a: f32,
}

impl Default for Follow {
    fn default() -> Follow {
        Follow {
            after: 0.0,
            times: 1,
            a: FollowAction::Next,
            b: FollowAction::None,
            chance_a: 1.0,
        }
    }
}

impl Follow {
    /// Beats from the launch to the action, for a clip `beats` long.
    pub fn beats(&self, beats: f64) -> f64 {
        if self.after > 0.0 {
            self.after
        } else {
            beats * self.times.max(1) as f64
        }
    }
}

impl Follow {
    /// How long it waits, as the launch settings say it.
    pub fn time_label(&self) -> String {
        if self.after > 0.0 {
            let bars = self.after / 4.0;
            if bars >= 1.0 && bars.fract() == 0.0 {
                format!("{bars} bar{}", if bars == 1.0 { "" } else { "s" })
            } else {
                format!("{} beats", self.after)
            }
        } else if self.times <= 1 {
            "1 loop".into()
        } else {
            format!("{} loops", self.times)
        }
    }
}

/// The follow times a stepper goes through: loops of the clip (`after` 0)
/// or bars.
pub const FOLLOW_TIMES: [(f64, u32); 9] = [
    (0.0, 1),
    (0.0, 2),
    (0.0, 4),
    (4.0, 1),
    (8.0, 1),
    (16.0, 1),
    (32.0, 1),
    (64.0, 1),
    (128.0, 1),
];

/// The chances of action A a stepper goes through.
pub const FOLLOW_CHANCES: [f32; 5] = [1.0, 0.75, 0.5, 0.25, 0.0];

/// A clip's launch settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Launch {
    #[serde(default)]
    pub mode: LaunchMode,
    /// Its own launch grid in beats (0 starts at once); None follows the
    /// set's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantize: Option<f64>,
    /// Takes over the play position of the clip it replaces.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub legato: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow: Option<Follow>,
}

impl Launch {
    pub fn is_default(&self) -> bool {
        *self == Launch::default()
    }

    /// Steps one setting back (`step` < 0) or on, wrapping round: "mode"
    /// (to mode `step`), "legato" and "follow" (on when `step` is 1),
    /// "quantize", "after", "a", "b" or "chance". `jumps`: the scenes a
    /// follow action can jump to.
    pub fn step(&mut self, what: &str, step: i32, jumps: &[usize]) {
        fn turn<T: PartialEq + Copy>(list: &[T], now: T, step: i32) -> T {
            let n = list.len() as i32;
            let at = list.iter().position(|v| *v == now).map_or(0, |i| i as i32);
            list[(at + step.signum()).rem_euclid(n.max(1)) as usize]
        }
        match what {
            "mode" => self.mode = LaunchMode::ALL[(step.max(0) as usize).min(3)],
            "legato" => self.legato = step == 1,
            "follow" => self.follow = (step == 1).then(Follow::default),
            "quantize" => {
                // Global, then Live's grids.
                let list: Vec<Option<f64>> = std::iter::once(None)
                    .chain(LAUNCH_GRIDS.iter().map(|g| Some(g.0)))
                    .collect();
                self.quantize = turn(&list, self.quantize, step);
            }
            _ => {
                let f = self.follow.get_or_insert_with(Follow::default);
                match what {
                    "after" => {
                        let now = if f.after > 0.0 {
                            (f.after, 1)
                        } else {
                            (0.0, f.times.max(1))
                        };
                        (f.after, f.times) = turn(&FOLLOW_TIMES, now, step);
                    }
                    "a" | "b" => {
                        let list: Vec<FollowAction> = FollowAction::ALL
                            .iter()
                            .copied()
                            .chain(jumps.iter().map(|&k| FollowAction::Jump(k)))
                            .collect();
                        let now = if what == "a" { &mut f.a } else { &mut f.b };
                        *now = turn(&list, *now, step);
                    }
                    "chance" => {
                        let near = FOLLOW_CHANCES
                            .iter()
                            .copied()
                            .min_by(|x, y| {
                                (x - f.chance_a).abs().total_cmp(&(y - f.chance_a).abs())
                            })
                            .unwrap_or(1.0);
                        f.chance_a = turn(&FOLLOW_CHANCES, near, step);
                    }
                    _ => {}
                }
            }
        }
    }

    /// The name of its launch grid: Global or one of [`LAUNCH_GRIDS`].
    pub fn quantize_label(&self) -> &'static str {
        match self.quantize {
            None => "Global",
            Some(g) => LAUNCH_GRIDS
                .iter()
                .find(|(b, _)| (b - g).abs() < 1e-6)
                .map_or("Global", |(_, l)| l),
        }
    }
}

/// An audio clip: a file played through a warp map, so its beats land on
/// the set's beats at any tempo.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct AudioClip {
    pub path: PathBuf,
    /// Decoded before the set plays; None when the file is missing.
    #[serde(skip)]
    pub data: Option<Arc<Audio>>,
    /// Played from disk instead, for a long recording on the Arrangement.
    #[serde(skip)]
    pub stream: Option<Arc<crate::stream::Stream>>,
    /// Warp markers: (beat in the clip, second in the file), sorted. With
    /// fewer than two, the file plays at its own speed.
    pub warp: Vec<(f64, f64)>,
    /// The clip's loop start, in clip beats.
    pub start: f64,
    pub gain: f32,
    /// Played as a record would: the file at the warp markers' place
    /// every frame, its pitch following the speed, backwards too (a
    /// scratch rebuilt from the track). Else time-stretched at its pitch.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vinyl: bool,
    /// Transposed by this many semitones (cents as the fraction), at the
    /// same speed.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub pitch: f32,
    /// The start marker, in clip beats: where a launch starts playing,
    /// when that isn't the loop's start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub begin: Option<f64>,
    /// Loop off: plays to the loop's end once and is silent after.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
}

fn is_zero_f32(v: &f32) -> bool {
    *v == 0.0
}

/// The shortest loop an audio clip keeps, in beats.
pub const MIN_AUDIO_LOOP: f64 = 0.0625;
/// How far an audio clip transposes, in semitones each way (as Live).
pub const MAX_PITCH: f32 = 48.0;
/// An audio clip's loudest gain: +24 dB (as Live).
pub const MAX_CLIP_GAIN: f32 = 15.848_932;

/// One change to an audio clip from its editor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AudioSet {
    /// The loop brace: its start and length, in clip beats.
    Loop { start: f64, beats: f64 },
    /// The start marker, in clip beats.
    Begin(f64),
    /// Loop on or off.
    Looped(bool),
    /// Linear gain.
    Gain(f32),
    /// Semitones, cents as the fraction.
    Pitch(f32),
    /// The file's tempo read as twice (`true`) or half what it was: the
    /// clip plays half or twice as fast (Live's ×2 and ÷2).
    Tempo(bool),
}

impl AudioClip {
    /// The second in the file at clip beat `beat`, following the warp
    /// markers wherever they go (backwards too), held past the ends.
    pub fn place(&self, beat: f64) -> f64 {
        let w = &self.warp;
        match w.len() {
            0 => 0.0,
            1 => w[0].1,
            n => {
                let i = w.partition_point(|p| p.0 <= beat).clamp(1, n - 1);
                let (a, b) = (w[i - 1], w[i]);
                let f = ((beat - a.0) / (b.0 - a.0).max(1e-12)).clamp(0.0, 1.0);
                a.1 + (b.1 - a.1) * f
            }
        }
    }

    /// The clip beat heard `elapsed` beats after a launch, for a loop
    /// `beats` long: from the start marker up to the loop's end, then
    /// round the loop; None once a clip with its loop off has ended.
    pub fn heard(&self, elapsed: f64, beats: f64) -> Option<f64> {
        let end = self.start + beats;
        let at = self.begin.unwrap_or(self.start).min(end) + elapsed.max(0.0);
        if at < end {
            Some(at)
        } else if self.once || beats <= 0.0 {
            None
        } else {
            Some(self.start + (at - self.start).rem_euclid(beats))
        }
    }

    /// The clip beat `elapsed` beats after a launch were its loop on.
    pub fn lap(&self, elapsed: f64, beats: f64) -> f64 {
        let at = self.begin() + elapsed.max(0.0);
        if beats > 0.0 && at >= self.start + beats {
            self.start + (at - self.start).rem_euclid(beats)
        } else {
            at
        }
    }

    /// The start marker: where a launch starts playing.
    pub fn begin(&self) -> f64 {
        self.begin.unwrap_or(self.start)
    }

    /// The file's tempo as its first two warp markers have it; None for
    /// an unwarped clip.
    pub fn file_tempo(&self) -> Option<f64> {
        let (a, b) = (self.warp.first()?, self.warp.get(1)?);
        let seconds = b.1 - a.1;
        (seconds > 1e-9).then_some((b.0 - a.0) / seconds * 60.0)
    }

    /// The clip beat at second `sec` of the file (the warp markers
    /// extended past their ends); None for an unwarped clip, whose beats
    /// follow the song's tempo.
    pub fn beat_at(&self, sec: f64) -> Option<f64> {
        let w = &self.warp;
        if w.len() < 2 {
            return None;
        }
        let i = w
            .windows(2)
            .position(|p| sec < p[1].1)
            .unwrap_or(w.len() - 2);
        let (a, b) = (w[i], w[i + 1]);
        let per = (b.0 - a.0) / (b.1 - a.1).max(1e-9);
        Some(a.0 + (sec - a.1) * per)
    }

    /// The file's length in seconds, when it is decoded or streamed.
    pub fn file_seconds(&self) -> Option<f64> {
        match (&self.data, &self.stream) {
            (Some(d), _) => Some(d.len() as f64 / d.sample_rate as f64),
            (None, Some(s)) => Some(s.len as f64 / s.sample_rate as f64),
            (None, None) => None,
        }
    }

    /// The clip beats the file covers: from its first sample to its last.
    /// None for an unwarped clip or a file not read.
    pub fn file_beats(&self) -> Option<(f64, f64)> {
        Some((self.beat_at(0.0)?, self.beat_at(self.file_seconds()?)?))
    }

    /// The second in the file at clip beat `beat`, and seconds per beat
    /// there, following the warp markers (extended past the ends).
    pub fn seconds(&self, beat: f64, tempo: f64) -> (f64, f64) {
        let w = &self.warp;
        if w.len() < 2 {
            let per = 60.0 / tempo.max(1.0);
            return (beat * per, per);
        }
        let i = w
            .windows(2)
            .position(|p| beat < p[1].0)
            .unwrap_or(w.len() - 2);
        let (a, b) = (w[i], w[i + 1]);
        let per = (b.1 - a.1) / (b.0 - a.0).max(1e-9);
        (a.1 + (beat - a.0) * per, per)
    }
}

impl Clip {
    /// Makes one change to an audio clip, kept within the file and
    /// Live's ranges; false for a note clip or a change that changes
    /// nothing.
    pub fn set_audio(&mut self, set: AudioSet) -> bool {
        let Some(a) = self.audio.as_mut() else {
            return false;
        };
        let finite = match set {
            AudioSet::Loop { start, beats } => start.is_finite() && beats.is_finite(),
            AudioSet::Begin(beat) => beat.is_finite(),
            AudioSet::Gain(v) | AudioSet::Pitch(v) => v.is_finite(),
            AudioSet::Looped(_) | AudioSet::Tempo(_) => true,
        };
        if !finite {
            return false;
        }
        let before = (a.start, self.beats, a.begin, a.once, a.gain, a.pitch);
        let file = a.file_beats();
        match set {
            AudioSet::Loop { start, beats } => {
                let (lo, hi) = file.unwrap_or((0.0, f64::INFINITY));
                let beats = beats.max(MIN_AUDIO_LOOP).min((hi - lo).max(MIN_AUDIO_LOOP));
                let start = start.clamp(lo, (hi - beats).max(lo));
                // The start marker stays where it is in the file, unless
                // the loop moved past it.
                let begin = a.begin().min(start + beats - MIN_AUDIO_LOOP);
                a.begin = (begin != start).then_some(begin);
                a.start = start;
                self.beats = beats;
            }
            AudioSet::Begin(beat) => {
                let lo = file.map_or(0.0, |f| f.0);
                let beat = beat.clamp(lo, (a.start + self.beats - MIN_AUDIO_LOOP).max(lo));
                a.begin = (beat != a.start).then_some(beat);
            }
            AudioSet::Looped(on) => a.once = !on,
            AudioSet::Gain(g) => a.gain = g.clamp(0.0, MAX_CLIP_GAIN),
            AudioSet::Pitch(p) => a.pitch = p.clamp(-MAX_PITCH, MAX_PITCH),
            AudioSet::Tempo(double) => {
                if a.warp.len() < 2 {
                    return false;
                }
                // The markers keep their place in the file and move in
                // beats, from the first one; the loop stays on its beats.
                let k = if double { 2.0 } else { 0.5 };
                let first = a.warp[0].0;
                for m in &mut a.warp {
                    m.0 = first + (m.0 - first) * k;
                }
            }
        }
        before != (a.start, self.beats, a.begin, a.once, a.gain, a.pitch)
            || matches!(set, AudioSet::Tempo(_))
    }

    pub fn new(name: &str, beats: f64, mut notes: Vec<Note>) -> Clip {
        notes.retain(|n| n.start >= 0.0 && n.start < beats && n.length > 0.0);
        notes.sort_by(|a, b| a.start.total_cmp(&b.start));
        Clip {
            name: name.to_string(),
            beats,
            loop_start: 0.0,
            notes,
            locks: Vec::new(),
            stage_starts: Vec::new(),
            stages: None,
            audio: None,
            color: None,
            launch: Launch::default(),
        }
    }
}

impl Clip {
    /// A note clip whose loop starts `loop_start` beats in; notes outside
    /// the loop are kept.
    pub fn with_loop(name: &str, loop_start: f64, beats: f64, mut notes: Vec<Note>) -> Clip {
        notes.retain(|n| n.start >= 0.0 && n.length > 0.0);
        notes.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut clip = Clip::new(name, f64::INFINITY, notes);
        clip.beats = beats;
        clip.loop_start = loop_start.max(0.0);
        clip
    }

    /// The clip as the audio thread plays it: its loop from beat 0, with
    /// deactivated notes and notes outside the loop left out. Stage and
    /// audio clips come back as they are.
    pub fn playable(&self) -> Clip {
        if self.stages.is_some() || self.audio.is_some() {
            return self.clone();
        }
        let (lo, hi) = (self.loop_start, self.loop_start + self.beats);
        let notes = self
            .notes
            .iter()
            .filter(|n| !n.muted && n.start >= lo - 1e-9 && n.start < hi - 1e-9)
            .map(|n| Note {
                start: (n.start - lo).max(0.0),
                ..*n
            })
            .collect();
        Clip {
            name: self.name.clone(),
            beats: self.beats,
            loop_start: 0.0,
            notes,
            locks: self.locks.clone(),
            stage_starts: self.stage_starts.clone(),
            stages: None,
            audio: None,
            color: self.color,
            launch: self.launch,
        }
    }
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// What plays a track's notes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    /// A Groove Box kit, by name.
    Drums(&'static str),
    Bass,
    Pad,
    Lead,
    /// An audio track: its clips are recordings.
    Audio,
}

/// A device on a track, as a set lists it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DeviceInfo {
    pub name: String,
    /// "Live", "AU", "VST3", "VST" or "Built-in".
    pub kind: String,
    /// Switched on in the set.
    pub on: bool,
    /// A plug-in the studio can run in its place.
    pub plugin: Option<PluginRef>,
    /// The studio's own device that plays it, with the set's settings.
    pub builtin: Option<crate::devices::Settings>,
}

/// Which plug-in a device is, and the sound it was saved with.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PluginRef {
    pub name: String,
    pub vendor: String,
    pub format: PluginFormat,
    /// Plays notes (rather than processing sound).
    pub instrument: bool,
    /// The plug-in's own saved state, as the plug-in host loads it: an
    /// Audio Unit's ClassInfo property list, or a VST3's component and
    /// controller states packed together.
    #[serde(default, with = "crate::set_file::bytes")]
    pub state: Option<Arc<Vec<u8>>>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PluginFormat {
    /// An Audio Unit by its `type:subtype:manufacturer` codes.
    Au(String),
    /// A VST3 class by its id (32 hex digits).
    Vst3(String),
    /// Whatever installed plug-in carries this name (VST3, then CLAP, then
    /// AU): for a device swapped for another plug-in.
    Named,
    /// Plug-in `id` in the `.clap` file `file` (one openDJ's scan found).
    Clap { file: PathBuf, id: String },
    /// Class `id` in the `.vst3` bundle `file` (one openDJ's scan found).
    Vst3File { file: PathBuf, id: String },
}

/// A Drum Rack: a sample on each pad.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Kit {
    pub pads: Vec<Pad>,
}

/// One pad of a Drum Rack, as Simpler plays its sample.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Pad {
    pub note: u8,
    pub name: String,
    pub path: PathBuf,
    /// Simpler's volume and the pad's (and its rack's) faders, as a gain.
    pub gain: f32,
    /// -1 (left) to 1 (right).
    pub pan: f32,
    /// Semitones, with Simpler's fine tune.
    pub transpose: f32,
    /// How much velocity lowers the volume, 0..1 (Simpler's Vel > Vol).
    pub velocity: f32,
    /// Pads in the same group (not 0) cut each other off.
    pub choke: u8,
    /// Where it plays from and to, in seconds of the file.
    pub start: f64,
    pub end: Option<f64>,
    /// Switched on and not muted.
    pub on: bool,
    /// Decoded at the engine's rate.
    #[serde(skip)]
    pub sample: Option<Arc<opendj_engine::sampler::Sample>>,
}

impl std::fmt::Debug for Pad {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Pad")
            .field("note", &self.note)
            .field("name", &self.name)
            .field("path", &self.path)
            .field("gain", &self.gain)
            .field("loaded", &self.sample.is_some())
            .finish()
    }
}

/// When a track plays what comes in, as Live's Monitor switch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Monitoring {
    /// Always, and an audio track's clips are quiet.
    In,
    /// When the track is armed (an audio track: and plays no clip).
    #[default]
    Auto,
    Off,
}

impl Monitoring {
    pub const ALL: [Monitoring; 3] = [Monitoring::In, Monitoring::Auto, Monitoring::Off];
}

/// Where a track's sound goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AudioTo {
    #[default]
    Main,
    /// A pair of the sound card's outputs, by its first channel (0-based).
    Ext(u16),
    /// Nowhere but the sends.
    SendsOnly,
}

/// Where a track takes notes from.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MidiFrom {
    /// Every MIDI input (but Push, which plays the selected track itself).
    #[default]
    All,
    /// One input, by name as the set or the computer names it.
    Port(String),
    None,
}

/// A track's inputs and outputs, as Live's I/O section.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Io {
    /// The sound card input: first channel (0-based) and whether it is a
    /// stereo pair. Audio tracks only.
    pub audio_in: Option<(u16, bool)>,
    pub monitor: Monitoring,
    pub armed: bool,
    pub audio_to: AudioTo,
    pub midi_from: MidiFrom,
    /// 0..16; None takes every channel.
    pub midi_channel: Option<u8>,
    /// A MIDI output and channel (0..16) the track's notes go to, in place
    /// of its own sound. MIDI tracks only.
    pub midi_to: Option<(String, u8)>,
}

impl Io {
    /// A new track's: an audio track listens to input 1.
    pub fn new(audio: bool) -> Io {
        Io {
            audio_in: audio.then_some((0, false)),
            ..Io::default()
        }
    }

    /// The input channel as Live shows it: "1", or "1/2" for a pair.
    pub fn in_channel_text(&self) -> String {
        match self.audio_in {
            Some((c, false)) => format!("{}", c + 1),
            Some((c, true)) => format!("{}/{}", c + 1, c + 2),
            None => String::new(),
        }
    }

    /// What the track listens to, in a few words.
    pub fn input_text(&self, audio: bool) -> String {
        if audio {
            match self.audio_in {
                Some(_) => format!("In {}", self.in_channel_text()),
                None => String::new(),
            }
        } else {
            let ch = match self.midi_channel {
                Some(c) => format!(", channel {}", c + 1),
                None => String::new(),
            };
            match &self.midi_from {
                MidiFrom::All => format!("All MIDI inputs{ch}"),
                MidiFrom::Port(p) => format!("{p}{ch}"),
                MidiFrom::None => String::new(),
            }
        }
    }
}

/// A track: a column of clip slots.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Track {
    pub name: String,
    pub sound: Sound,
    pub slots: Vec<Option<Clip>>,
    /// Its own colour (0xRRGGBB), when the set gives one.
    pub color: Option<u32>,
    /// Fader position (0..1) and pan (0..1), when the set gives them.
    pub volume: Option<f32>,
    pub pan: f32,
    /// Send A and Send B (0..1).
    #[serde(default)]
    pub sends: [f32; 2],
    /// Its activator is off: the track is quiet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
    /// Soloed: while any track is, only soloed ones sound.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub solo: bool,
    /// The built-in sound's knobs, when the set gives them.
    #[serde(default)]
    pub params: Option<[f32; crate::sound::PARAMS]>,
    /// Its devices in order, for show until they can load.
    pub devices: Vec<DeviceInfo>,
    /// Where it listens and where its sound goes.
    pub io: Io,
    /// A Drum Rack's pads, played in place of the built-in kit.
    pub kit: Option<Arc<Kit>>,
    /// Its clips on the Arrangement, sorted by start, not overlapping.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arrangement: Vec<crate::arrangement::Placed>,
    /// Its automation lanes on the Arrangement.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub automation: Vec<crate::arrangement::Lane>,
    /// Frozen: the track as it was, while this one plays a render of it
    /// (see [`crate::freeze`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frozen: Option<Box<Track>>,
    /// Take lanes under its Arrangement: other versions to comp from (see
    /// [`crate::takes`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub takes: Vec<crate::takes::Take>,
}

impl Track {
    pub fn new(name: &str, sound: Sound, slots: Vec<Option<Clip>>) -> Track {
        Track {
            name: name.into(),
            sound,
            slots,
            color: None,
            volume: None,
            pan: 0.5,
            sends: [0.0; 2],
            muted: false,
            solo: false,
            params: None,
            devices: Vec::new(),
            io: Io::new(sound == Sound::Audio),
            kit: None,
            arrangement: Vec::new(),
            automation: Vec::new(),
            frozen: None,
            takes: Vec::new(),
        }
    }
}

/// The demo set's track count.
pub const TRACKS: usize = 4;
/// The most tracks a set can have.
pub const MAX_TRACKS: usize = 32;
/// The scenes a new set starts with.
pub const SCENES: usize = 8;
/// The most scenes a set can have.
pub const MAX_SCENES: usize = 128;

/// A scene's own name and colour (its clips are in the tracks' slots).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Scene {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
}

fn n(start: f64, length: f64, pitch: u8, velocity: f32) -> Note {
    Note {
        start,
        length,
        pitch,
        velocity,
        chance: 1.0,
        muted: false,
    }
}

/// A drum pattern from rows of 16 steps (`x` loud, `o` soft), one bar per
/// 16 steps.
fn drums(name: &str, rows: &[(u8, &str)]) -> Clip {
    let steps = rows.iter().map(|(_, s)| s.len()).max().unwrap_or(16);
    let mut notes = Vec::new();
    for &(pitch, row) in rows {
        for (i, c) in row.chars().enumerate() {
            let velocity = match c {
                'x' => 1.0,
                'o' => 0.55,
                _ => continue,
            };
            notes.push(n(i as f64 * 0.25, 0.2, pitch, velocity));
        }
    }
    Clip::new(name, steps as f64 / 4.0, notes)
}

/// A note line: (beat, length, pitch) triples at one velocity.
fn line(name: &str, beats: f64, velocity: f32, notes: &[(f64, f64, u8)]) -> Clip {
    Clip::new(
        name,
        beats,
        notes
            .iter()
            .map(|&(s, l, p)| n(s, l, p, velocity))
            .collect(),
    )
}

/// Chords: (beat, length, pitches).
fn chords(name: &str, beats: f64, chords: &[(f64, f64, &[u8])]) -> Clip {
    let mut notes = Vec::new();
    for &(s, l, ps) in chords {
        for &p in ps {
            notes.push(n(s, l, p, 0.8));
        }
    }
    Clip::new(name, beats, notes)
}

// A minor: Am F C G.
const AM: &[u8] = &[57, 60, 64];
const F: &[u8] = &[53, 57, 60];
const C: &[u8] = &[55, 60, 64];
const G: &[u8] = &[55, 59, 62];

/// A stage clip from (degree, gates) per stage, two pulses each.
fn stages(name: &str, sound: Sound, rows: [(u8, u8); 8], tweak: impl Fn(&mut Stages)) -> Clip {
    let mut s = Stages::default();
    for (stage, (degree, gates)) in s.stages.iter_mut().zip(rows) {
        steps::press(stage, Layer::Pitch, degree, false, false);
        stage.gates = gates;
    }
    tweak(&mut s);
    s.clip(name, sound, &crate::scale::Key::default())
}

/// Four tracks of eight scenes in A minor at 124 BPM: drums, bass, chords,
/// lead.
pub fn demo_set() -> Vec<Track> {
    let k = KICK;
    let drums_col = vec![
        Some(drums("Kick", &[(k, "x---x---x---x---")])),
        Some(drums(
            "Kick + hats",
            &[(k, "x---x---x---x---"), (CLOSED_HAT, "--x---x---x---x-")],
        )),
        Some(drums(
            "Groove",
            &[
                (k, "x---x---x---x---"),
                (CLAP, "----x-------x---"),
                (CLOSED_HAT, "o-x-o-x-o-x-o-xo"),
                (OPEN_HAT, "--------------x-"),
            ],
        )),
        Some(drums(
            "Broken",
            &[
                (k, "x-----x---x--x--"),
                (SNARE, "----x-------x--o"),
                (CLOSED_HAT, "x-x-x-x-x-x-x-x-"),
            ],
        )),
        Some(drums(
            "Claps",
            &[
                (k, "x---x---x---x---"),
                (CLAP, "----x--o----x---"),
                (RIM, "--o----o--o---o-"),
                (OPEN_HAT, "--x---x---x---x-"),
            ],
        )),
        Some(drums(
            "Rolling",
            &[
                (k, "x---x---x---x---"),
                (CLAP, "----x-------x---"),
                (CLOSED_HAT, "xoxoxoxoxoxoxoxo"),
                (RIM, "---o--o----o--o-"),
            ],
        )),
        Some(drums(
            "Fill",
            &[
                (k, "x---x---x---x-x-"),
                (SNARE, "------o-o-oxoxxx"),
                (CLOSED_HAT, "x-x-x-x---------"),
            ],
        )),
        Some(stages(
            "Steps",
            Sound::Drums("Punch"),
            [
                (0, 1),
                (2, 1),
                (1, 1),
                (2, 3),
                (0, 1),
                (2, 1),
                (1, 1),
                (3, 1),
            ],
            |s| s.stages[3].chance = 0.6,
        )),
    ];
    // Bass, two bars, roots of Am F C G.
    let roots = [45u8, 41, 48, 43];
    let per_beat = |name: &str, pattern: &[(f64, f64, i8)]| {
        let mut notes = Vec::new();
        for (bar, &root) in roots.iter().enumerate() {
            for &(s, l, o) in pattern {
                notes.push((bar as f64 * 4.0 + s, l, (root as i8 + o) as u8));
            }
        }
        line(name, 16.0, 0.9, &notes)
    };
    let bass_col = vec![
        Some(stages(
            "Steps",
            Sound::Bass,
            [
                (0, 1),
                (0, 2),
                (4, 1),
                (3, 3),
                (0, 1),
                (6, 2),
                (5, 1),
                (4, 1),
            ],
            |s| {
                // The cutoff opens on the sixth stage.
                s.stages[5].locks[0] = Some(0.75);
                s.stages[3].tie = true;
            },
        )),
        Some(per_beat("Roots", &[(0.0, 3.5, 0)])),
        Some(per_beat(
            "Offbeat",
            &[(0.5, 0.4, 0), (1.5, 0.4, 0), (2.5, 0.4, 0), (3.5, 0.4, 0)],
        )),
        Some(per_beat(
            "Walk",
            &[(0.0, 0.9, 0), (1.0, 0.9, 7), (2.0, 0.9, 12), (3.0, 0.9, 10)],
        )),
        Some(per_beat(
            "Octaves",
            &[
                (0.0, 0.2, 0),
                (0.5, 0.2, 12),
                (1.0, 0.2, 0),
                (1.5, 0.2, 12),
                (2.0, 0.2, 0),
                (2.5, 0.2, 12),
                (3.0, 0.2, 0),
                (3.5, 0.2, 12),
            ],
        )),
        Some(per_beat(
            "Sixteenths",
            &[
                (0.0, 0.2, 0),
                (0.25, 0.2, 0),
                (0.75, 0.2, 12),
                (1.5, 0.2, 0),
                (2.0, 0.2, 3),
                (2.5, 0.2, 0),
                (3.0, 0.2, 10),
                (3.5, 0.2, 0),
            ],
        )),
        Some(per_beat("Roots", &[(0.0, 3.5, 0)])),
        Some(line("Drone", 16.0, 0.8, &[(0.0, 15.5, 33)])),
    ];
    let chord_col = vec![
        None,
        None,
        Some(chords(
            "Pad",
            16.0,
            &[(0.0, 3.9, AM), (4.0, 3.9, F), (8.0, 3.9, C), (12.0, 3.9, G)],
        )),
        Some(chords(
            "Stabs",
            16.0,
            &[
                (0.5, 0.3, AM),
                (2.5, 0.3, AM),
                (4.5, 0.3, F),
                (6.5, 0.3, F),
                (8.5, 0.3, C),
                (10.5, 0.3, C),
                (12.5, 0.3, G),
                (14.5, 0.3, G),
            ],
        )),
        Some(chords(
            "Pad",
            16.0,
            &[(0.0, 3.9, AM), (4.0, 3.9, F), (8.0, 3.9, C), (12.0, 3.9, G)],
        )),
        Some(chords(
            "Pulse",
            16.0,
            &(0..16)
                .map(|b| {
                    let c = [AM, F, C, G][b / 4];
                    (b as f64 + 0.5, 0.25, c)
                })
                .collect::<Vec<_>>(),
        )),
        Some(chords("Hold", 16.0, &[(0.0, 15.9, AM)])),
        None,
    ];
    let arp = |name: &str, octave: u8, steps: &[u8]| {
        let mut notes = Vec::new();
        for (bar, chord) in [AM, F, C, G].iter().enumerate() {
            for (i, &s) in steps.iter().enumerate() {
                let p = chord[s as usize % 3] + 12 * (octave + s / 3);
                notes.push((bar as f64 * 4.0 + i as f64 * 0.5, 0.4, p));
            }
        }
        line(name, 16.0, 0.75, &notes)
    };
    let lead_col = vec![
        None,
        None,
        None,
        Some(arp("Arp up", 1, &[0, 1, 2, 3, 2, 1, 0, 1])),
        Some(arp("Arp wide", 1, &[0, 2, 4, 2, 1, 3, 5, 3])),
        Some(line(
            "Hook",
            8.0,
            0.8,
            &[
                (0.0, 0.5, 76),
                (0.75, 0.25, 74),
                (1.0, 1.0, 72),
                (2.5, 0.5, 71),
                (3.0, 1.0, 69),
                (4.0, 0.5, 76),
                (4.75, 0.25, 77),
                (5.0, 1.5, 76),
                (6.5, 0.5, 74),
                (7.0, 1.0, 72),
            ],
        )),
        Some(arp("Arp fast", 2, &[0, 1, 2, 1, 0, 1, 2, 1])),
        None,
    ];
    vec![
        Track::new("Drums", Sound::Drums("Punch"), drums_col),
        Track::new("Bass", Sound::Bass, bass_col),
        Track::new("Chords", Sound::Pad, chord_col),
        Track::new("Lead", Sound::Lead, lead_col),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_settings_step_round() {
        let mut l = Launch::default();
        l.step("quantize", -1, &[]);
        assert_eq!(l.quantize_label(), "1/32");
        l.step("quantize", 1, &[]);
        assert_eq!(l.quantize_label(), "Global");
        l.step("mode", 3, &[]);
        assert_eq!(l.mode, LaunchMode::Repeat);
        l.step("follow", 1, &[]);
        let f = l.follow.unwrap();
        assert_eq!(
            (f.a, f.time_label()),
            (FollowAction::Next, "1 loop".to_string())
        );
        l.step("after", 1, &[]);
        l.step("after", 1, &[]);
        l.step("after", 1, &[]);
        assert_eq!(l.follow.unwrap().time_label(), "1 bar");
        l.step("b", -1, &[5]);
        assert_eq!(l.follow.unwrap().b.label(), "Jump to 6");
        l.step("chance", 1, &[]);
        assert_eq!(l.follow.unwrap().chance_a, 0.75);
        l.step("follow", 0, &[]);
        assert!(l.follow.is_none());
    }

    #[test]
    fn demo_set_is_four_by_eight() {
        let set = demo_set();
        assert_eq!(set.len(), TRACKS);
        for t in &set {
            assert_eq!(t.slots.len(), SCENES, "{}", t.name);
            for c in t.slots.iter().flatten() {
                assert!(!c.notes.is_empty(), "{} {}", t.name, c.name);
                assert!(c.notes.windows(2).all(|w| w[0].start <= w[1].start));
            }
        }
    }

    #[test]
    fn drum_rows_become_sixteenths() {
        let c = drums("t", &[(KICK, "x---o---")]);
        assert_eq!(c.beats, 2.0);
        assert_eq!(c.notes.len(), 2);
        assert_eq!(c.notes[1].start, 1.0);
        assert_eq!(c.notes[1].velocity, 0.55);
    }

    #[test]
    fn plays_its_loop_without_deactivated_notes() {
        let mut muted = Note::new(2.5, 0.25, 64, 1.0);
        muted.muted = true;
        let notes = vec![
            Note::new(0.0, 1.0, 60, 1.0), // before the loop
            Note::new(2.0, 0.5, 62, 1.0),
            muted,
            Note::new(5.75, 0.25, 65, 1.0),
            Note::new(6.0, 0.25, 67, 1.0), // after it
        ];
        let clip = Clip::with_loop("c", 2.0, 4.0, notes);
        assert_eq!(clip.notes.len(), 5);
        let p = clip.playable();
        let at: Vec<(f64, u8)> = p.notes.iter().map(|n| (n.start, n.pitch)).collect();
        assert_eq!(at, vec![(0.0, 62), (3.75, 65)]);
        assert_eq!((p.beats, p.loop_start), (4.0, 0.0));
    }

    #[test]
    fn saves_new_fields_only_when_set() {
        let clip = Clip::new("c", 4.0, vec![Note::new(0.0, 1.0, 60, 1.0)]);
        let text = serde_json::to_string(&clip).unwrap();
        assert!(!text.contains("muted") && !text.contains("loop_start"));
        let back: Clip = serde_json::from_str(&text).unwrap();
        assert_eq!(back.notes, clip.notes);
        let mut c2 = Clip::with_loop("c", 1.0, 4.0, clip.notes.clone());
        c2.notes[0].muted = true;
        let back: Clip = serde_json::from_str(&serde_json::to_string(&c2).unwrap()).unwrap();
        assert!(back.notes[0].muted);
        assert_eq!(back.loop_start, 1.0);
    }
}

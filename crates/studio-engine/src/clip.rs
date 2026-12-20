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
}

impl AudioClip {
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
pub const MAX_TRACKS: usize = 16;
pub const SCENES: usize = 8;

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

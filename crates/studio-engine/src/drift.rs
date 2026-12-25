//! Drift: the studio's analog-style synth, after Live's Drift. Two
//! oscillators (the first with a Shape knob) and noise, a resonant
//! low-pass and a high-pass, two envelopes (the second can cycle), an LFO,
//! three modulation slots, and Poly, Mono, Stereo and Unison voices. Drift
//! nudges each voice's pitch and cutoff a little, as analog parts do.
//!
//! Bass, Pad and Lead are its presets ([`DriftSettings::bass`] and so on).
//! Voices live in a fixed array and are stolen when all are busy; a stolen
//! voice fades out in a spare one, so nothing allocates or clicks.

use fundsp::svf::SvfCoefs;
use opendj_plugin_host::shm::Midi;

use crate::devices::{from_db, Param, Unit};
use crate::kit::Smooth;

pub const WAVES: &[&str] = &[
    "Saw",
    "Shark Tooth",
    "Triangle",
    "Rectangle",
    "Pulse",
    "Sine",
    "Saturated",
];
/// What can move a knob: the same list in every slot.
pub const SOURCES: &[&str] = &[
    "Env 1",
    "Env 2",
    "LFO",
    "Key",
    "Velocity",
    "Mod Wheel",
    "Pressure",
    "Slide",
];
/// What a modulation slot moves.
pub const TARGETS: &[&str] = &[
    "None",
    "Osc 1 Gain",
    "Osc 1 Shape",
    "Osc 2 Gain",
    "Osc 2 Detune",
    "Noise Gain",
    "LP Freq",
    "LP Res",
    "HP Freq",
    "LFO Rate",
    "Cycle Rate",
    "Volume",
];
pub const LFO_WAVES: &[&str] = &[
    "Sine", "Triangle", "Saw Up", "Saw Down", "Square", "S&H", "Wander", "Lin Env", "Exp Env",
];
pub const MODES: &[&str] = &["Poly", "Mono", "Stereo", "Unison"];
pub const ENV2_MODES: &[&str] = &["Envelope", "Cycling"];
pub const VOICE_COUNTS: [usize; 5] = [4, 8, 16, 24, 32];
const VOICE_NAMES: &[&str] = &["4", "8", "16", "24", "32"];

/// Voices a note sounds on, by mode.
const PER_NOTE: [usize; 4] = [1, 1, 2, 4];
/// Room for 32 notes in Poly plus spares for stolen voices fading out.
pub const MAX_VOICES: usize = 40;
/// A gain at or under this is off.
const OFF_DB: f32 = -70.0;
/// Frames between filter updates.
const STRIDE: usize = 16;
/// The mix of all voices, before Volume.
const LEVEL: f32 = 0.3;
const BEND: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DriftSettings {
    pub osc1_on: bool,
    /// See [`WAVES`].
    pub osc1_wave: u8,
    pub osc1_octave: i8,
    /// 0..1.
    pub osc1_shape: f32,
    pub osc1_gain_db: f32,
    /// What moves the Shape (see [`SOURCES`]), and how much (-1..1).
    pub shape_src: u8,
    pub shape_amt: f32,
    pub osc2_on: bool,
    pub osc2_wave: u8,
    pub osc2_octave: i8,
    /// Cents (-700..700).
    pub osc2_detune: f32,
    pub osc2_gain_db: f32,
    pub noise_on: bool,
    pub noise_gain_db: f32,
    /// What moves both oscillators' pitch, and how much (-1..1, two
    /// octaves at full).
    pub pitch_src: u8,
    pub pitch_amt: f32,
    pub lp_hz: f32,
    /// 0..1.1 (past 1 it rings).
    pub lp_res: f32,
    pub hp_hz: f32,
    /// How far the cutoff follows the key, 0..1.
    pub key_track: f32,
    /// Two cutoff modulations: source and amount (-1..1, nine octaves).
    pub filter_src: [u8; 2],
    pub filter_amt: [f32; 2],
    /// Envelope 1 (the volume): attack, decay, sustain (0..1), release;
    /// times in ms.
    pub env1: [f32; 4],
    pub env2_cycling: bool,
    pub env2: [f32; 4],
    /// Envelope 2's speed while it cycles.
    pub cycle_hz: f32,
    /// See [`LFO_WAVES`].
    pub lfo_wave: u8,
    pub lfo_hz: f32,
    /// 0..1.
    pub lfo_amount: f32,
    pub lfo_retrigger: bool,
    /// Three slots: source, target (see [`TARGETS`]), amount (-1..1).
    pub mod_src: [u8; 3],
    pub mod_dst: [u8; 3],
    pub mod_amt: [f32; 3],
    /// See [`MODES`].
    pub mode: u8,
    /// An index of [`VOICE_COUNTS`].
    pub voices: u8,
    /// How much each voice wanders, 0..1.
    pub drift: f32,
    /// Stereo and Unison: detune and width, 0..1.
    pub spread: f32,
    /// Mono: the slide to a new note, ms.
    pub glide_ms: f32,
    /// How much quieter a soft note is, 0..1.
    pub vel_volume: f32,
    pub volume_db: f32,
    pub transpose: f32,
}

impl Default for DriftSettings {
    fn default() -> Self {
        DriftSettings {
            osc1_on: true,
            osc1_wave: 0,
            osc1_octave: 0,
            osc1_shape: 0.0,
            osc1_gain_db: 0.0,
            shape_src: 0,
            shape_amt: 0.0,
            osc2_on: true,
            osc2_wave: 0,
            osc2_octave: 0,
            osc2_detune: 7.0,
            osc2_gain_db: -6.0,
            noise_on: false,
            noise_gain_db: -20.0,
            pitch_src: 2,
            pitch_amt: 0.0,
            lp_hz: 4_000.0,
            lp_res: 0.15,
            hp_hz: 10.0,
            key_track: 0.5,
            filter_src: [1, 2],
            filter_amt: [0.15, 0.0],
            env1: [2.0, 600.0, 0.8, 200.0],
            env2_cycling: false,
            env2: [2.0, 400.0, 0.0, 300.0],
            cycle_hz: 1.0,
            lfo_wave: 0,
            lfo_hz: 2.0,
            lfo_amount: 1.0,
            lfo_retrigger: false,
            mod_src: [2, 4, 5],
            mod_dst: [0; 3],
            mod_amt: [0.0; 3],
            mode: 0,
            voices: 2,
            drift: 0.3,
            spread: 0.3,
            glide_ms: 0.0,
            vel_volume: 0.5,
            volume_db: 0.0,
            transpose: 0.0,
        }
    }
}

impl DriftSettings {
    /// A round, short mono bass: saw and a sub-octave square, the filter
    /// closing quickly.
    pub fn bass() -> Self {
        DriftSettings {
            osc1_wave: 0,
            osc2_wave: 3,
            osc2_octave: -1,
            osc2_detune: 0.0,
            osc2_gain_db: -3.0,
            lp_hz: 400.0,
            lp_res: 0.3,
            key_track: 0.3,
            filter_amt: [0.35, 0.0],
            env1: [1.0, 400.0, 0.7, 60.0],
            env2: [1.0, 220.0, 0.0, 120.0],
            mode: 1,
            glide_ms: 40.0,
            drift: 0.15,
            ..Default::default()
        }
    }

    /// A slow, wide pad: two detuned saws in Stereo, the filter breathing
    /// with the LFO.
    pub fn pad() -> Self {
        DriftSettings {
            osc1_wave: 0,
            osc1_shape: 0.4,
            osc2_detune: 12.0,
            osc2_gain_db: -2.0,
            lp_hz: 1_800.0,
            lp_res: 0.2,
            filter_amt: [0.1, 0.06],
            env1: [600.0, 1_500.0, 0.85, 1_800.0],
            env2: [900.0, 2_000.0, 0.5, 1_800.0],
            lfo_hz: 0.3,
            mode: 2,
            spread: 0.6,
            drift: 0.5,
            vel_volume: 0.3,
            volume_db: -4.0,
            ..Default::default()
        }
    }

    /// A bright mono lead: a rectangle and a saw a fifth up, gliding, with
    /// vibrato on the mod wheel.
    pub fn lead() -> Self {
        DriftSettings {
            osc1_wave: 3,
            osc1_shape: 0.2,
            osc2_wave: 0,
            osc2_detune: 700.0,
            osc2_gain_db: -9.0,
            pitch_src: 5,
            pitch_amt: 0.02,
            lp_hz: 3_000.0,
            lp_res: 0.35,
            filter_amt: [0.2, 0.0],
            env1: [5.0, 300.0, 0.9, 150.0],
            env2: [5.0, 500.0, 0.3, 200.0],
            lfo_hz: 5.5,
            mode: 1,
            glide_ms: 60.0,
            drift: 0.2,
            volume_db: -3.0,
            ..Default::default()
        }
    }

    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.osc1_on {
            parts.push(WAVES[self.osc1_wave as usize % WAVES.len()]);
        }
        if self.osc2_on {
            parts.push(WAVES[self.osc2_wave as usize % WAVES.len()]);
        }
        if self.noise_on {
            parts.push("Noise");
        }
        if parts.is_empty() {
            parts.push("No oscillator on");
        }
        format!(
            "{} · {}",
            parts.join(" + "),
            MODES[self.mode as usize % MODES.len()]
        )
    }

    pub fn params(&self) -> Vec<Param> {
        let gain = |n: &str, v: f32| Param::knob(n, v, OFF_DB, 6.0, Unit::Db);
        let src = |n: &str, v: u8| Param::choice(n, v as usize, SOURCES);
        let amt = |n: &str, v: f32| Param::knob(n, v, -1.0, 1.0, Unit::Percent).bipolar();
        let time = |n: &str, v: f32, lo: f32| Param::knob(n, v, lo, 60_000.0, Unit::Ms).log();
        let mut p = vec![
            Param::toggle("Osc 1", self.osc1_on),
            Param::choice("Osc 1 Wave", self.osc1_wave as usize, WAVES),
            Param::knob("Osc 1 Oct", self.osc1_octave as f32, -2.0, 3.0, Unit::Count),
            Param::knob("Shape", self.osc1_shape, 0.0, 1.0, Unit::Percent),
            gain("Osc 1 Gain", self.osc1_gain_db),
            src("Shape Src", self.shape_src),
            amt("Shape Mod", self.shape_amt),
            Param::toggle("Osc 2", self.osc2_on),
            Param::choice("Osc 2 Wave", self.osc2_wave as usize, WAVES),
            Param::knob("Osc 2 Oct", self.osc2_octave as f32, -3.0, 2.0, Unit::Count),
            Param::knob("Osc 2 Detune", self.osc2_detune, -700.0, 700.0, Unit::Cents).bipolar(),
            gain("Osc 2 Gain", self.osc2_gain_db),
            Param::toggle("Noise", self.noise_on),
            gain("Noise Gain", self.noise_gain_db),
            src("Pitch Src", self.pitch_src),
            amt("Pitch Mod", self.pitch_amt),
            Param::knob("LP Freq", self.lp_hz, 20.0, 20_000.0, Unit::Hz).log(),
            Param::knob("Resonance", self.lp_res, 0.0, 1.1, Unit::Percent),
            Param::knob("HP Freq", self.hp_hz, 10.0, 20_000.0, Unit::Hz).log(),
            Param::knob("Key Track", self.key_track, 0.0, 1.0, Unit::Percent),
            src("Filter Src 1", self.filter_src[0]),
            amt("Filter Mod 1", self.filter_amt[0]),
            src("Filter Src 2", self.filter_src[1]),
            amt("Filter Mod 2", self.filter_amt[1]),
            time("Attack", self.env1[0], 0.1),
            time("Decay", self.env1[1], 1.0),
            Param::knob("Sustain", self.env1[2], 0.0, 1.0, Unit::Percent),
            time("Release", self.env1[3], 1.0),
            Param::choice("Env 2 Mode", self.env2_cycling as usize, ENV2_MODES),
            time("Env 2 Attack", self.env2[0], 0.1),
            time("Env 2 Decay", self.env2[1], 1.0),
            Param::knob("Env 2 Sustain", self.env2[2], 0.0, 1.0, Unit::Percent),
            time("Env 2 Release", self.env2[3], 1.0),
            Param::knob("Cycle Rate", self.cycle_hz, 0.17, 1_700.0, Unit::Hz).log(),
            Param::choice("LFO Wave", self.lfo_wave as usize, LFO_WAVES),
            Param::knob("LFO Rate", self.lfo_hz, 0.17, 1_700.0, Unit::Hz).log(),
            Param::knob("LFO Amount", self.lfo_amount, 0.0, 1.0, Unit::Percent),
            Param::toggle("LFO Retrig", self.lfo_retrigger),
        ];
        for k in 0..3 {
            let n = k + 1;
            p.push(src(&format!("Mod {n} Src"), self.mod_src[k]));
            p.push(Param::choice(
                format!("Mod {n} Dest"),
                self.mod_dst[k] as usize,
                TARGETS,
            ));
            p.push(amt(&format!("Mod {n} Amt"), self.mod_amt[k]));
        }
        p.extend([
            Param::choice("Mode", self.mode as usize, MODES),
            Param::choice("Voices", self.voices as usize, VOICE_NAMES),
            Param::knob("Drift", self.drift, 0.0, 1.0, Unit::Percent),
            Param::knob("Spread", self.spread, 0.0, 1.0, Unit::Percent),
            Param::knob("Glide", self.glide_ms, 0.0, 2_000.0, Unit::Ms),
            Param::knob("Vel > Vol", self.vel_volume, 0.0, 1.0, Unit::Percent),
            Param::knob("Volume", self.volume_db, OFF_DB, 6.0, Unit::Db),
            Param::knob("Transpose", self.transpose, -48.0, 48.0, Unit::Semitones).bipolar(),
        ]);
        p
    }

    /// Changes one setting (see [`DriftSettings::params`]). Never
    /// allocates.
    pub fn set(&mut self, i: usize, v: f32) {
        let pick = |n: usize| v.round().clamp(0.0, (n - 1) as f32) as u8;
        let unit = v.clamp(-1.0, 1.0);
        let gain = v.clamp(OFF_DB, 6.0);
        let ms = |lo: f32| v.clamp(lo, 60_000.0);
        match i {
            0 => self.osc1_on = v >= 0.5,
            1 => self.osc1_wave = pick(WAVES.len()),
            2 => self.osc1_octave = v.round().clamp(-2.0, 3.0) as i8,
            3 => self.osc1_shape = v.clamp(0.0, 1.0),
            4 => self.osc1_gain_db = gain,
            5 => self.shape_src = pick(SOURCES.len()),
            6 => self.shape_amt = unit,
            7 => self.osc2_on = v >= 0.5,
            8 => self.osc2_wave = pick(WAVES.len()),
            9 => self.osc2_octave = v.round().clamp(-3.0, 2.0) as i8,
            10 => self.osc2_detune = v.clamp(-700.0, 700.0),
            11 => self.osc2_gain_db = gain,
            12 => self.noise_on = v >= 0.5,
            13 => self.noise_gain_db = gain,
            14 => self.pitch_src = pick(SOURCES.len()),
            15 => self.pitch_amt = unit,
            16 => self.lp_hz = v.clamp(20.0, 20_000.0),
            17 => self.lp_res = v.clamp(0.0, 1.1),
            18 => self.hp_hz = v.clamp(10.0, 20_000.0),
            19 => self.key_track = v.clamp(0.0, 1.0),
            20 => self.filter_src[0] = pick(SOURCES.len()),
            21 => self.filter_amt[0] = unit,
            22 => self.filter_src[1] = pick(SOURCES.len()),
            23 => self.filter_amt[1] = unit,
            24 => self.env1[0] = ms(0.1),
            25 => self.env1[1] = ms(1.0),
            26 => self.env1[2] = v.clamp(0.0, 1.0),
            27 => self.env1[3] = ms(1.0),
            28 => self.env2_cycling = v >= 0.5,
            29 => self.env2[0] = ms(0.1),
            30 => self.env2[1] = ms(1.0),
            31 => self.env2[2] = v.clamp(0.0, 1.0),
            32 => self.env2[3] = ms(1.0),
            33 => self.cycle_hz = v.clamp(0.17, 1_700.0),
            34 => self.lfo_wave = pick(LFO_WAVES.len()),
            35 => self.lfo_hz = v.clamp(0.17, 1_700.0),
            36 => self.lfo_amount = v.clamp(0.0, 1.0),
            37 => self.lfo_retrigger = v >= 0.5,
            38..=46 => {
                let k = (i - 38) / 3;
                match (i - 38) % 3 {
                    0 => self.mod_src[k] = pick(SOURCES.len()),
                    1 => self.mod_dst[k] = pick(TARGETS.len()),
                    _ => self.mod_amt[k] = unit,
                }
            }
            47 => self.mode = pick(MODES.len()),
            48 => self.voices = pick(VOICE_COUNTS.len()),
            49 => self.drift = v.clamp(0.0, 1.0),
            50 => self.spread = v.clamp(0.0, 1.0),
            51 => self.glide_ms = v.clamp(0.0, 2_000.0),
            52 => self.vel_volume = v.clamp(0.0, 1.0),
            53 => self.volume_db = gain,
            54 => self.transpose = v.round().clamp(-48.0, 48.0),
            _ => {}
        }
    }

    /// The panel's knobs, eight across: oscillator 1, oscillator 2 and the
    /// voices, the filter, both envelopes, the LFO and the voice character,
    /// then the modulation slots. The on switches sit on the left.
    pub fn knob_layout() -> (Vec<usize>, usize) {
        (
            vec![
                1, 2, 3, 4, 5, 6, 14, 15, //
                8, 9, 10, 11, 13, 47, 48, 54, //
                16, 17, 18, 19, 20, 21, 22, 23, //
                24, 25, 26, 27, 29, 30, 31, 32, //
                28, 33, 34, 35, 36, 49, 50, 51, //
                38, 39, 40, 41, 42, 43, 52, 53, //
                44, 45, 46,
            ],
            8,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy)]
struct Env {
    stage: Stage,
    level: f32,
}

impl Env {
    const IDLE: Env = Env {
        stage: Stage::Idle,
        level: 0.0,
    };

    /// One frame on: `c` holds the attack, decay and release steps.
    #[inline]
    fn tick(&mut self, c: &[f32; 3], sustain: f32, fast: Option<f32>) -> f32 {
        match self.stage {
            Stage::Attack => {
                self.level += (1.2 - self.level) * c[0];
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level += (sustain - self.level) * c[1];
                if (self.level - sustain).abs() < 1e-4 {
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => self.level = sustain,
            Stage::Release => {
                self.level -= self.level * fast.unwrap_or(c[2]);
                if self.level < 1e-4 {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                }
            }
            Stage::Idle => {}
        }
        self.level
    }
}

#[derive(Clone, Copy)]
struct Voice {
    key: u8,
    velocity: f32,
    age: u64,
    /// Fading out after a steal.
    fast: bool,
    env1: Env,
    env2: Env,
    /// Where envelope 2 is in its cycle.
    cycle: f64,
    /// Semitones now (glides in Mono), and where it's going.
    pitch: f64,
    target: f64,
    phase: [f64; 2],
    lfo: f64,
    /// The LFO's held value (S&H) and its wander, now and to.
    held: f32,
    wander: [f32; 2],
    /// Its own detune (cents) and cutoff offset (octaves): drift, and its
    /// place in Stereo or Unison.
    cents: f64,
    cutoff: f32,
    /// Its slow pitch wander.
    sway: f64,
    sway_hz: f64,
    pan: [f32; 2],
    lp: [[f64; 2]; 2],
    hp: [[f64; 2]; 2],
    /// The filters' coefficients: a1, a2, a3, m0, m1, m2.
    lp_c: [f64; 6],
    hp_c: [f64; 6],
    /// Worked out every [`STRIDE`] frames: the oscillators' phase steps,
    /// and the LFO's and the cycling envelope's.
    dt: [f64; 2],
    lfo_step: f64,
    cycle_step: f64,
    count: usize,
}

impl Voice {
    const IDLE: Voice = Voice {
        key: 0,
        velocity: 0.0,
        age: 0,
        fast: false,
        env1: Env::IDLE,
        env2: Env::IDLE,
        cycle: 0.0,
        pitch: 0.0,
        target: 0.0,
        phase: [0.0; 2],
        lfo: 0.0,
        held: 0.0,
        wander: [0.0; 2],
        cents: 0.0,
        cutoff: 0.0,
        sway: 0.0,
        sway_hz: 0.5,
        pan: [1.0; 2],
        lp: [[0.0; 2]; 2],
        hp: [[0.0; 2]; 2],
        lp_c: [0.0; 6],
        hp_c: [0.0; 6],
        dt: [0.0; 2],
        lfo_step: 0.0,
        cycle_step: 0.0,
        count: 0,
    };

    fn sounding(&self) -> bool {
        self.env1.stage != Stage::Idle
    }

    fn held(&self) -> bool {
        matches!(
            self.env1.stage,
            Stage::Attack | Stage::Decay | Stage::Sustain
        )
    }
}

/// PolyBLEP: the step's correction near a jump at phase 0.
#[inline]
fn blep(t: f64, dt: f64) -> f64 {
    if t < dt {
        let x = t / dt;
        2.0 * x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}

#[inline]
fn saw(p: f64, dt: f64) -> f64 {
    2.0 * p - 1.0 - blep(p, dt)
}

/// A rectangle high for `w` of the cycle, without its DC.
#[inline]
fn rect(p: f64, dt: f64, w: f64) -> f64 {
    let naive = if p < w { 1.0 } else { -1.0 };
    // Without its DC, and scaled so a thin pulse peaks at 1 like the rest.
    let dc = 2.0 * w - 1.0;
    (naive + blep(p, dt) - blep((p - w).rem_euclid(1.0), dt) - dc) / (1.0 + dc.abs())
}

/// One sample of wave `wave` at phase `p` (0..1), `dt` the phase step,
/// `s` the Shape.
#[inline]
fn wave(wave: u8, p: f64, dt: f64, s: f64) -> f64 {
    use std::f64::consts::{FRAC_PI_2, PI, TAU};
    match wave {
        // A second saw an octave up joins as Shape turns.
        0 => (1.0 - 0.5 * s) * saw(p, dt) + 0.5 * s * saw((2.0 * p).fract(), 2.0 * dt),
        // A ramp that rises slowly and falls fast; Shape leans it to a saw.
        1 => {
            let w = 0.7 + 0.29 * s;
            if p < w {
                -1.0 + 2.0 * p / w
            } else {
                1.0 - 2.0 * (p - w) / (1.0 - w)
            }
        }
        // A triangle, folded over itself as Shape turns.
        2 => {
            let tri = 1.0 - 4.0 * (p - 0.5).abs();
            (FRAC_PI_2 * tri * (1.0 + 3.0 * s)).sin()
        }
        3 => rect(p, dt, 0.5 - 0.45 * s),
        4 => rect(p, dt, 0.12 - 0.1 * s),
        // A sine, bent brighter (phase distortion) as Shape turns.
        5 => (TAU * p + s * PI * (TAU * p).sin()).sin(),
        _ => {
            let drive = 1.0 + 9.0 * s;
            (drive * (TAU * p).sin()).tanh() / drive.tanh()
        }
    }
}

pub struct Drift {
    pub(crate) s: DriftSettings,
    rate: f64,
    voices: Box<[Voice; MAX_VOICES]>,
    notes: u64,
    seed: u32,
    volume: Smooth,
    /// ln Hz, gliding.
    lp: Smooth,
    hp: Smooth,
    /// The free-running LFO a voice starts from when it doesn't retrigger.
    free: f64,
    bend: f64,
    wheel: f32,
    pressure: f32,
}

impl Drift {
    pub fn new(s: &DriftSettings, rate: f64) -> Drift {
        Drift {
            s: *s,
            rate,
            voices: Box::new([Voice::IDLE; MAX_VOICES]),
            notes: 0,
            seed: 0x2545_F491,
            volume: Smooth::knob(from_db(s.volume_db), rate),
            lp: Smooth::knob(s.lp_hz.ln(), rate),
            hp: Smooth::knob(s.hp_hz.ln(), rate),
            free: 0.0,
            bend: 0.0,
            wheel: 0.0,
            pressure: 0.0,
        }
    }

    pub fn set(&mut self, i: usize, v: f32) {
        self.s.set(i, v);
        self.volume.set(from_db(self.s.volume_db));
        self.lp.set(self.s.lp_hz.ln());
        self.hp.set(self.s.hp_hz.ln());
    }

    /// -1..1.
    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    fn pitch_of(&self, key: u8) -> f64 {
        key as f64 + self.s.transpose as f64
    }

    /// Voices the mode allows (the rest are spares for fading steals).
    fn allowed(&self) -> usize {
        let per = PER_NOTE[self.s.mode as usize % PER_NOTE.len()];
        let notes = if self.s.mode == 1 {
            1
        } else {
            VOICE_COUNTS[self.s.voices as usize % VOICE_COUNTS.len()]
        };
        (notes * per).min(MAX_VOICES - 8)
    }

    fn note_on(&mut self, key: u8, velocity: f32) {
        let mode = self.s.mode as usize % PER_NOTE.len();
        let allowed = self.allowed();
        // Mono: a held note slides (or restarts) to the new key.
        if mode == 1 {
            if let Some(v) = self.voices[..allowed].iter_mut().find(|v| v.held()) {
                v.key = key;
                v.velocity = velocity;
                v.target = key as f64 + self.s.transpose as f64;
                if self.s.glide_ms <= 0.0 {
                    v.pitch = v.target;
                }
                return;
            }
        }
        let per = PER_NOTE[mode];
        self.notes += 1;
        let drift = self.s.drift;
        let spread = self.s.spread;
        let pitch = self.pitch_of(key);
        let lfo_start = if self.s.lfo_retrigger { 0.0 } else { self.free };
        for u in 0..per {
            let slot = self.voices[..allowed]
                .iter()
                .position(|v| !v.sounding())
                .unwrap_or_else(|| {
                    (0..allowed)
                        .min_by_key(|&i| self.voices[i].age)
                        .unwrap_or(0)
                });
            if self.voices[slot].sounding() {
                // The stolen voice fades out in a spare.
                if let Some(spare) = self.voices[allowed..].iter().position(|v| !v.sounding()) {
                    let mut old = self.voices[slot];
                    old.env1.stage = Stage::Release;
                    old.fast = true;
                    self.voices[allowed + spare] = old;
                }
            }
            // Its place across the stereo field and the detune.
            let x = if per == 1 {
                0.0
            } else {
                u as f32 / (per - 1) as f32 * 2.0 - 1.0
            };
            let detune = x * spread * if per == 2 { 12.0 } else { 25.0 };
            let pan = (x * spread + 1.0) * std::f32::consts::FRAC_PI_4;
            let sway_hz = 0.2 + 0.3 * (self.random() as f64 + 1.0);
            let mut v = Voice {
                key,
                velocity,
                age: self.notes,
                env1: Env {
                    stage: Stage::Attack,
                    level: 0.0,
                },
                env2: Env {
                    stage: Stage::Attack,
                    level: 0.0,
                },
                pitch,
                target: pitch,
                cents: (detune + self.random() * drift * 12.0) as f64,
                cutoff: self.random() * drift * 0.3,
                sway: self.random() as f64,
                sway_hz,
                pan: [
                    pan.cos() * std::f32::consts::SQRT_2,
                    pan.sin() * std::f32::consts::SQRT_2,
                ],
                lfo: lfo_start,
                ..Voice::IDLE
            };
            // Voices of one note start apart, so they don't sum to one
            // louder wave.
            if u > 0 {
                v.phase = [
                    (self.random() as f64 + 1.0) * 0.5,
                    (self.random() as f64 + 1.0) * 0.5,
                ];
            }
            v.held = self.random();
            v.wander = [0.0, self.random()];
            self.voices[slot] = v;
        }
    }

    fn note_off(&mut self, key: u8) {
        for v in self.voices.iter_mut().filter(|v| v.key == key && v.held()) {
            v.env1.stage = Stage::Release;
            v.env2.stage = Stage::Release;
        }
    }

    fn event(&mut self, m: &Midi) {
        match (m.data[0] & 0xF0, m.data[1], m.data[2]) {
            (0x90, k, v) if v > 0 => self.note_on(k, v as f32 / 127.0),
            (0x90, k, _) | (0x80, k, _) => self.note_off(k),
            (0xE0, lsb, msb) => {
                let v = ((msb as i32) << 7 | lsb as i32) - 8192;
                self.bend = v as f64 / 8192.0 * BEND;
            }
            (0xD0, p, _) => self.pressure = p as f32 / 127.0,
            (0xB0, 1, v) => self.wheel = v as f32 / 127.0,
            (0xB0, 120 | 123, _) => {
                let hard = m.data[1] == 120;
                for v in self.voices.iter_mut().filter(|v| v.sounding()) {
                    v.env1.stage = Stage::Release;
                    v.env2.stage = Stage::Release;
                    v.fast |= hard;
                }
            }
            _ => {}
        }
    }

    /// Plays the block's notes (`midi`, at their frames) into `buf`,
    /// adding.
    pub fn play(&mut self, midi: &[Midi], buf: &mut [[f32; 2]]) {
        let s = self.s;
        let rate = self.rate;
        let r32 = rate as f32;
        let coef = |ms: f32| 1.0 - (-1.0 / (ms.max(0.05) * 0.001 * r32)).exp();
        // Release times are how long a note takes to fall 60 dB.
        let c1 = [coef(s.env1[0]), coef(s.env1[1]), coef(s.env1[3] / 6.9)];
        let c2 = [coef(s.env2[0]), coef(s.env2[1]), coef(s.env2[3] / 6.9)];
        let fast = coef(3.0);
        let glide = if s.glide_ms > 0.0 {
            coef(s.glide_ms) as f64
        } else {
            1.0
        };
        let gains = [
            if s.osc1_on { gain(s.osc1_gain_db) } else { 0.0 },
            if s.osc2_on { gain(s.osc2_gain_db) } else { 0.0 },
            if s.noise_on {
                gain(s.noise_gain_db)
            } else {
                0.0
            },
        ];
        let per = PER_NOTE[s.mode as usize % PER_NOTE.len()];
        let width = 1.0 / (per as f32).sqrt();
        let octs = [s.osc1_octave as f64 * 12.0, s.osc2_octave as f64 * 12.0];
        let nyquist = rate * 0.45;
        let mut next = 0;
        for (i, f) in buf.iter_mut().enumerate() {
            while next < midi.len() && midi[next].frame as usize <= i {
                let m = midi[next];
                self.event(&m);
                next += 1;
            }
            let volume = self.volume.tick();
            let lp = self.lp.tick();
            let hp = self.hp.tick();
            self.free = (self.free + s.lfo_hz as f64 / rate).fract();
            let (wheel, pressure, bend) = (self.wheel, self.pressure, self.bend);
            let mut out = [0.0f32; 2];
            for k in 0..MAX_VOICES {
                if !self.voices[k].sounding() {
                    continue;
                }
                let noise = self.random();
                let v = &mut self.voices[k];
                let e1 = v.env1.tick(&c1, s.env1[2], v.fast.then_some(fast));
                if v.env1.stage == Stage::Idle {
                    v.fast = false;
                    continue;
                }
                let e2 = if s.env2_cycling {
                    0.5 - 0.5 * (v.cycle * std::f64::consts::TAU).cos() as f32
                } else {
                    v.env2.tick(&c2, s.env2[2], None)
                };
                // The LFO.
                let p = v.lfo;
                let lfo = s.lfo_amount
                    * match s.lfo_wave {
                        0 => (p * std::f64::consts::TAU).sin() as f32,
                        1 => 1.0 - 4.0 * (p as f32 - 0.5).abs(),
                        2 => 2.0 * p as f32 - 1.0,
                        3 => 1.0 - 2.0 * p as f32,
                        4 => {
                            if p < 0.5 {
                                1.0
                            } else {
                                -1.0
                            }
                        }
                        5 => v.held,
                        6 => v.wander[0],
                        // Once through, then still.
                        7 => 1.0 - p as f32,
                        _ => (-5.0 * p as f32).exp(),
                    };
                let sources = [
                    e1,
                    e2,
                    lfo,
                    (v.key as f32 - 60.0) / 60.0,
                    v.velocity,
                    wheel,
                    pressure,
                    0.0,
                ];
                let src = |i: u8| sources[i as usize % sources.len()];
                // The modulation slots' sum on each target.
                let mut m = [0.0f32; 12];
                for slot in 0..3 {
                    let d = s.mod_dst[slot] as usize % m.len();
                    m[d] += src(s.mod_src[slot]) * s.mod_amt[slot];
                }
                v.pitch += (v.target - v.pitch) * glide;
                if v.count == 0 {
                    v.count = STRIDE;
                    v.lfo_step = s.lfo_hz as f64 * 2f64.powf(m[9] as f64 * 5.0) / rate;
                    v.cycle_step = s.cycle_hz as f64 * 2f64.powf(m[10] as f64 * 5.0) / rate;
                    let cents =
                        v.cents + (v.sway * std::f64::consts::TAU).sin() * s.drift as f64 * 4.0;
                    let base = v.pitch
                        + bend
                        + cents / 100.0
                        + (src(s.pitch_src) * s.pitch_amt) as f64 * 24.0;
                    let detune = s.osc2_detune as f64 / 100.0 + m[4] as f64 * 7.0;
                    for (o, dt) in v.dt.iter_mut().enumerate() {
                        let semis = base + octs[o] + if o == 1 { detune } else { 0.0 };
                        *dt = (440.0 * 2f64.powf((semis - 69.0) / 12.0)).min(nyquist) / rate;
                    }
                    let oct = (v.key as f32 - 60.0) / 12.0 * s.key_track
                        + 9.0
                            * (src(s.filter_src[0]) * s.filter_amt[0]
                                + src(s.filter_src[1]) * s.filter_amt[1]
                                + m[6])
                        + v.cutoff;
                    let hz =
                        ((lp + oct * std::f32::consts::LN_2).exp() as f64).clamp(20.0, nyquist);
                    let res = (s.lp_res + m[7]).clamp(0.0, 1.1) as f64;
                    let q = 0.5 + res * res * 30.0;
                    let c = SvfCoefs::lowpass(rate, hz, q);
                    v.lp_c = [c.a1, c.a2, c.a3, c.m0, c.m1, c.m2];
                    let hz = ((hp + 9.0 * m[8] * std::f32::consts::LN_2).exp() as f64)
                        .clamp(10.0, nyquist);
                    let c = SvfCoefs::highpass(rate, hz, 0.707);
                    v.hp_c = [c.a1, c.a2, c.a3, c.m0, c.m1, c.m2];
                }
                v.count -= 1;
                let step = v.lfo_step;
                let wrapped = v.lfo + step >= 1.0;
                v.lfo = if s.lfo_wave >= 7 {
                    (v.lfo + step).min(1.0)
                } else {
                    (v.lfo + step).fract()
                };
                if wrapped {
                    v.held = noise;
                    v.wander[1] = noise;
                }
                v.wander[0] += (v.wander[1] - v.wander[0]) * (step as f32 * 4.0).min(1.0);
                v.cycle = (v.cycle + v.cycle_step).fract();
                v.sway = (v.sway + v.sway_hz / rate).fract();
                let shape =
                    (s.osc1_shape + src(s.shape_src) * s.shape_amt + m[2]).clamp(0.0, 1.0) as f64;
                let mut x = 0.0f64;
                for o in 0..2 {
                    let g = gains[o] * (1.0 + m[if o == 0 { 1 } else { 3 }]).max(0.0);
                    if g <= 0.0 {
                        continue;
                    }
                    let dt = v.dt[o];
                    let w = if o == 0 { s.osc1_wave } else { s.osc2_wave };
                    let sh = if o == 0 { shape } else { 0.0 };
                    x += wave(w, v.phase[o], dt, sh) * g as f64;
                    v.phase[o] = (v.phase[o] + dt).fract();
                }
                let ng = gains[2] * (1.0 + m[5]).max(0.0);
                if ng > 0.0 {
                    x += (noise * ng) as f64;
                }
                // Mono through both filters, then out across its place.
                let y = svf(&mut v.hp[0], &v.hp_c, svf(&mut v.lp[0], &v.lp_c, x));
                let vel = 1.0 - s.vel_volume * (1.0 - v.velocity);
                let level = (1.0 + m[11]).clamp(0.0, 2.0);
                let y = y as f32 * e1 * vel * level * width;
                out[0] += y * v.pan[0];
                out[1] += y * v.pan[1];
            }
            f[0] += out[0] * volume * LEVEL;
            f[1] += out[1] * volume * LEVEL;
        }
    }

    /// Notes sounding now (not counting stolen ones fading out).
    pub fn sounding(&self) -> usize {
        self.voices
            .iter()
            .filter(|v| v.sounding() && !v.fast)
            .count()
    }
}

fn gain(db: f32) -> f32 {
    if db <= OFF_DB {
        0.0
    } else {
        from_db(db)
    }
}

/// One frame through a state-variable filter (Simper's trapezoidal form).
#[inline]
fn svf(st: &mut [f64; 2], c: &[f64; 6], x: f64) -> f64 {
    let [a1, a2, a3, m0, m1, m2] = *c;
    let v3 = x - st[1];
    let v1 = a1 * st[0] + a2 * v3;
    let v2 = st[1] + a2 * st[0] + a3 * v3;
    st[0] = 2.0 * v1 - st[0];
    st[1] = 2.0 * v2 - st[1];
    m0 * x + m1 * v1 + m2 * v2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(frame: u32, key: u8) -> Midi {
        Midi::note_on(frame, 0, key, 100)
    }

    fn off(frame: u32, key: u8) -> Midi {
        Midi::note_off(frame, 0, key)
    }

    fn run(d: &mut Drift, midi: &[Midi], frames: usize) -> Vec<[f32; 2]> {
        let mut buf = vec![[0.0f32; 2]; frames];
        d.play(midi, &mut buf);
        buf
    }

    fn peak(b: &[[f32; 2]]) -> f32 {
        b.iter().fold(0.0, |m, f| m.max(f[0].abs()).max(f[1].abs()))
    }

    #[test]
    fn plays_and_releases() {
        let mut d = Drift::new(&DriftSettings::default(), 48_000.0);
        let a = run(&mut d, &[on(0, 60)], 9_600);
        assert!(peak(&a[4_800..]) > 0.02, "{}", peak(&a));
        assert!(peak(&a) < 1.0);
        let _ = run(&mut d, &[off(0, 60)], 48_000);
        assert_eq!(d.sounding(), 0);
        let quiet = run(&mut d, &[], 480);
        assert_eq!(peak(&quiet), 0.0);
    }

    #[test]
    fn every_setting_reads_back() {
        for s in [
            DriftSettings::default(),
            DriftSettings::bass(),
            DriftSettings::pad(),
            DriftSettings::lead(),
        ] {
            let mut t = s;
            for (i, p) in s.params().iter().enumerate() {
                t.set(i, p.value);
            }
            assert_eq!(t, s);
        }
    }

    #[test]
    fn every_wave_sounds_and_stays_in_range() {
        for (w, name) in WAVES.iter().enumerate() {
            for shape in [0.0, 0.5, 1.0] {
                let mut p = 0.0;
                let dt = 220.0 / 48_000.0;
                let mut hi = 0.0f64;
                let mut sum = 0.0;
                for _ in 0..48_000 {
                    let x = wave(w as u8, p, dt, shape);
                    hi = hi.max(x.abs());
                    sum += x;
                    p = (p + dt).fract();
                }
                assert!(hi > 0.3 && hi < 1.6, "{name} {shape}: {hi}");
                assert!((sum / 48_000.0).abs() < 0.1, "{name} {shape}: DC");
            }
        }
    }

    #[test]
    fn mono_glides_to_the_next_note() {
        let mut d = Drift::new(&DriftSettings::bass(), 48_000.0);
        run(&mut d, &[on(0, 48)], 4_800);
        run(&mut d, &[on(0, 60)], 10);
        assert_eq!(d.sounding(), 1);
        let v = d.voices.iter().find(|v| v.held()).unwrap();
        assert!(v.pitch < 59.0 && v.pitch > 48.0, "{}", v.pitch);
        run(&mut d, &[], 48_000);
        let v = d.voices.iter().find(|v| v.held()).unwrap();
        assert!((v.pitch - 60.0).abs() < 0.01);
    }

    #[test]
    fn stereo_and_unison_are_wide() {
        for mode in [2u8, 3] {
            let s = DriftSettings {
                mode,
                spread: 1.0,
                ..Default::default()
            };
            let mut d = Drift::new(&s, 48_000.0);
            let b = run(&mut d, &[on(0, 60)], 9_600);
            let side: f32 = b.iter().map(|f| (f[0] - f[1]).abs()).sum();
            assert!(side > 10.0, "{}: {side}", MODES[mode as usize]);
            assert_eq!(d.sounding(), PER_NOTE[mode as usize]);
        }
    }

    #[test]
    fn the_filter_darkens_the_bass() {
        let bright = DriftSettings {
            lp_hz: 20_000.0,
            filter_amt: [0.0; 2],
            ..DriftSettings::bass()
        };
        let edges = |s: &DriftSettings| {
            let mut d = Drift::new(s, 48_000.0);
            let b = run(&mut d, &[on(0, 36)], 9_600);
            // High-frequency energy against the whole.
            let d: f32 = b.windows(2).map(|w| (w[1][0] - w[0][0]).powi(2)).sum();
            d / b.iter().map(|f| f[0] * f[0]).sum::<f32>()
        };
        let dark = DriftSettings {
            filter_amt: [0.0; 2],
            ..DriftSettings::bass()
        };
        assert!(edges(&dark) * 4.0 < edges(&bright));
    }

    #[test]
    fn voices_are_capped_and_steals_fade() {
        let s = DriftSettings {
            voices: 0,
            ..Default::default()
        };
        let mut d = Drift::new(&s, 48_000.0);
        let notes: Vec<Midi> = (0..6).map(|k| on(k * 10, 60 + k as u8)).collect();
        run(&mut d, &notes, 480);
        assert_eq!(d.sounding(), 4);
    }
}

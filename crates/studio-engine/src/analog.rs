//! A two-oscillator analog-style synth in the shape of Live's Analog: two
//! signal chains, each an oscillator (sine, saw, rectangle or noise, with
//! pulse width, a sub-oscillator and a pitch envelope), a filter with its
//! own envelope and an amplifier with its own envelope and pan, an LFO
//! per chain, and a noise generator that feeds either filter. Filter 1
//! can feed filter 2 (in series) and filter 2 can follow filter 1's
//! cutoff. Then glide, unison and vibrato across both.
//!
//! Our own code. Oscillators are polyBLEP, filters are state-variable
//! (24 dB slopes are two in a row), recomputed every [`STRIDE`] frames.

use fundsp::svf::SvfCoefs;
use opendj_plugin_host::shm::Midi;

use crate::devices::{from_db, Param, Unit};
use crate::kit::Smooth;

pub const WAVES: &[&str] = &["Sine", "Saw", "Rectangle", "Noise"];
pub const FILTERS: &[&str] = &[
    "LP12",
    "LP24",
    "BP6",
    "BP12",
    "Notch",
    "HP12",
    "HP24",
    "Formant 6",
    "Formant 12",
];
pub const LFO_WAVES: &[&str] = &["Sine", "Triangle", "Rectangle", "S&H", "Noise"];
pub const VOICE_COUNTS: [usize; 9] = [1, 2, 4, 6, 8, 10, 12, 14, 16];
const MAX_VOICES: usize = 16 * 2 + 8;
const STRIDE: usize = 16;
const LEVEL: f32 = 0.25;
const OFF_DB: f32 = -70.0;

/// One signal chain: oscillator, filter, amplifier and its LFO.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Chain {
    pub osc_on: bool,
    /// See [`WAVES`].
    pub wave: u8,
    pub octave: i8,
    pub semi: i8,
    /// Cents.
    pub detune: f32,
    /// 0..1 (0.5 square).
    pub pulse_width: f32,
    /// A square an octave down, 0..1.
    pub sub: f32,
    pub osc_db: f32,
    /// Into filter 1 (1) or filter 2 (0).
    pub balance: f32,
    /// A pitch envelope: semitones at the start (-48..48), falling over
    /// its time (ms).
    pub pitch_env: f32,
    pub pitch_env_ms: f32,
    /// The LFO's pitch (semitones at full) and pulse-width amounts, -1..1.
    pub lfo_pitch: f32,
    pub lfo_pw: f32,
    pub filter_on: bool,
    /// See [`FILTERS`].
    pub filter: u8,
    pub cutoff: f32,
    /// 0..1.
    pub resonance: f32,
    /// 0..1 saturation into the filter.
    pub drive: f32,
    /// Octaves of cutoff (-1..1 is ±8) from the filter envelope, the key
    /// and the LFO.
    pub env_cutoff: f32,
    pub key_cutoff: f32,
    pub lfo_cutoff: f32,
    /// The filter's envelope: attack, decay, sustain (0..1), release; ms.
    pub filter_env: [f32; 4],
    pub amp_on: bool,
    pub amp_db: f32,
    /// -1..1.
    pub pan: f32,
    pub amp_env: [f32; 4],
    /// The LFO's level (tremolo) and pan amounts, -1..1.
    pub lfo_amp: f32,
    pub lfo_pan: f32,
    pub lfo_on: bool,
    /// See [`LFO_WAVES`].
    pub lfo_wave: u8,
    pub lfo_hz: f32,
}

impl Default for Chain {
    fn default() -> Self {
        Chain {
            osc_on: true,
            wave: 1,
            octave: 0,
            semi: 0,
            detune: 0.0,
            pulse_width: 0.5,
            sub: 0.0,
            osc_db: 0.0,
            balance: 1.0,
            pitch_env: 0.0,
            pitch_env_ms: 100.0,
            lfo_pitch: 0.0,
            lfo_pw: 0.0,
            filter_on: true,
            filter: 1,
            cutoff: 2_000.0,
            resonance: 0.2,
            drive: 0.0,
            env_cutoff: 0.3,
            key_cutoff: 0.0,
            lfo_cutoff: 0.0,
            filter_env: [2.0, 600.0, 0.4, 300.0],
            amp_on: true,
            amp_db: 0.0,
            pan: 0.0,
            amp_env: [2.0, 600.0, 0.8, 300.0],
            lfo_amp: 0.0,
            lfo_pan: 0.0,
            lfo_on: false,
            lfo_wave: 0,
            lfo_hz: 4.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AnalogSettings {
    pub chains: [Chain; 2],
    pub noise_on: bool,
    pub noise_db: f32,
    /// 0 dark .. 1 white.
    pub noise_color: f32,
    /// Into filter 1 (1) or filter 2 (0).
    pub noise_balance: f32,
    /// Filter 1 feeds filter 2 (in series).
    pub f1_to_f2: bool,
    /// Filter 2's cutoff follows filter 1's.
    pub f2_follows: bool,
    /// An index of [`VOICE_COUNTS`].
    pub voices: u8,
    pub glide_ms: f32,
    /// Unison: two voices a note, detuned (cents) apart.
    pub unison: bool,
    pub unison_cents: f32,
    pub vibrato: bool,
    /// Cents at full, Hz.
    pub vibrato_cents: f32,
    pub vibrato_hz: f32,
    pub octave: i8,
    pub transpose: f32,
    pub volume_db: f32,
}

impl Default for AnalogSettings {
    fn default() -> Self {
        AnalogSettings {
            chains: [
                Chain::default(),
                Chain {
                    osc_on: false,
                    amp_on: false,
                    filter_on: false,
                    balance: 0.0,
                    ..Chain::default()
                },
            ],
            noise_on: false,
            noise_db: -12.0,
            noise_color: 0.5,
            noise_balance: 1.0,
            f1_to_f2: false,
            f2_follows: false,
            voices: 3,
            glide_ms: 0.0,
            unison: false,
            unison_cents: 10.0,
            vibrato: false,
            vibrato_cents: 20.0,
            vibrato_hz: 5.0,
            octave: 0,
            transpose: 0.0,
            volume_db: -6.0,
        }
    }
}

/// Settings each chain has, in the order of [`AnalogSettings::params`].
const PER_CHAIN: usize = 33;

impl AnalogSettings {
    /// Two saws a fifth apart into a 24 dB low-pass, a slow filter sweep.
    pub fn brass() -> Self {
        let mut s = AnalogSettings::default();
        s.chains[0].filter_env = [80.0, 400.0, 0.5, 300.0];
        s.chains[0].env_cutoff = 0.4;
        s.chains[0].cutoff = 900.0;
        s.chains[1] = Chain {
            osc_on: true,
            semi: 7,
            detune: 6.0,
            balance: 1.0,
            osc_db: -4.0,
            filter_on: false,
            amp_on: false,
            ..Chain::default()
        };
        s
    }

    /// One voice: a saw with its sub into a closed 24 dB low-pass, a short
    /// filter pluck and a little glide.
    pub fn bass() -> Self {
        let mut s = AnalogSettings {
            voices: 0,
            glide_ms: 40.0,
            ..AnalogSettings::default()
        };
        let c = &mut s.chains[0];
        c.sub = 0.6;
        c.cutoff = 300.0;
        c.resonance = 0.35;
        c.env_cutoff = 0.45;
        c.filter_env = [1.0, 220.0, 0.0, 120.0];
        c.amp_env = [1.0, 400.0, 0.9, 80.0];
        s
    }

    /// Two detuned saws in unison, slow in and out, a soft 12 dB
    /// low-pass breathing with the LFO.
    pub fn pad() -> Self {
        let mut s = AnalogSettings {
            unison: true,
            unison_cents: 14.0,
            ..AnalogSettings::brass()
        };
        let c = &mut s.chains[0];
        c.filter = 0;
        c.cutoff = 1_400.0;
        c.env_cutoff = 0.15;
        c.filter_env = [900.0, 2_000.0, 0.6, 1_500.0];
        c.amp_env = [700.0, 1_500.0, 0.85, 1_800.0];
        c.lfo_on = true;
        c.lfo_hz = 0.3;
        c.lfo_cutoff = 0.08;
        s.chains[1].semi = 12;
        s.chains[1].detune = -8.0;
        s.volume_db = -9.0;
        s
    }

    pub fn summary(&self) -> String {
        let osc: Vec<&str> = self
            .chains
            .iter()
            .filter(|c| c.osc_on)
            .map(|c| WAVES[c.wave as usize % WAVES.len()])
            .collect();
        let f = &self.chains[0];
        format!(
            "{} · {} {:.0} Hz",
            if osc.is_empty() {
                "No oscillator on".into()
            } else {
                osc.join(" + ")
            },
            FILTERS[f.filter as usize % FILTERS.len()],
            f.cutoff
        )
    }

    pub fn params(&self) -> Vec<Param> {
        let mut p = Vec::new();
        for (n, c) in self.chains.iter().enumerate() {
            let k = |name: &str| format!("{} {name}", n + 1);
            p.extend([
                Param::toggle(k("Osc"), c.osc_on),
                Param::choice(k("Wave"), c.wave as usize % WAVES.len(), WAVES),
                Param::knob(k("Octave"), c.octave as f32, -3.0, 3.0, Unit::Count).bipolar(),
                Param::knob(k("Semi"), c.semi as f32, -12.0, 12.0, Unit::Semitones).bipolar(),
                Param::knob(k("Detune"), c.detune, -100.0, 100.0, Unit::Cents).bipolar(),
                Param::knob(k("Width"), c.pulse_width, 0.0, 1.0, Unit::Percent),
                Param::knob(k("Sub"), c.sub, 0.0, 1.0, Unit::Percent),
                Param::knob(k("Osc Level"), c.osc_db, OFF_DB, 0.0, Unit::Db),
                Param::knob(k("To F1"), c.balance, 0.0, 1.0, Unit::Percent),
                Param::knob(k("Pitch Env"), c.pitch_env, -48.0, 48.0, Unit::Semitones).bipolar(),
                Param::knob(k("Pitch Time"), c.pitch_env_ms, 1.0, 5_000.0, Unit::Ms).log(),
                Param::knob(k("LFO Pitch"), c.lfo_pitch, -1.0, 1.0, Unit::Percent).bipolar(),
                Param::knob(k("LFO Width"), c.lfo_pw, -1.0, 1.0, Unit::Percent).bipolar(),
                Param::toggle(k("Filter"), c.filter_on),
                Param::choice(k("Filter Type"), c.filter as usize % FILTERS.len(), FILTERS),
                Param::knob(k("Cutoff"), c.cutoff, 30.0, 18_000.0, Unit::Hz).log(),
                Param::knob(k("Res"), c.resonance, 0.0, 1.0, Unit::Percent),
                Param::knob(k("Drive"), c.drive, 0.0, 1.0, Unit::Percent),
                Param::knob(k("Env > Cut"), c.env_cutoff, -1.0, 1.0, Unit::Percent).bipolar(),
                Param::knob(k("Key > Cut"), c.key_cutoff, -1.0, 1.0, Unit::Percent).bipolar(),
                Param::knob(k("LFO > Cut"), c.lfo_cutoff, -1.0, 1.0, Unit::Percent).bipolar(),
                Param::knob(k("F Attack"), c.filter_env[0], 0.5, 20_000.0, Unit::Ms).log(),
                Param::knob(k("F Decay"), c.filter_env[1], 1.0, 60_000.0, Unit::Ms).log(),
                Param::knob(k("F Sustain"), c.filter_env[2], 0.0, 1.0, Unit::Percent),
                Param::knob(k("F Release"), c.filter_env[3], 1.0, 60_000.0, Unit::Ms).log(),
                Param::toggle(k("Amp"), c.amp_on),
                Param::knob(k("Amp Level"), c.amp_db, OFF_DB, 6.0, Unit::Db),
                Param::knob(k("Pan"), c.pan, -1.0, 1.0, Unit::Percent).bipolar(),
                Param::knob(k("A Attack"), c.amp_env[0], 0.5, 20_000.0, Unit::Ms).log(),
                Param::knob(k("A Decay"), c.amp_env[1], 1.0, 60_000.0, Unit::Ms).log(),
                Param::knob(k("A Sustain"), c.amp_env[2], 0.0, 1.0, Unit::Percent),
                Param::knob(k("A Release"), c.amp_env[3], 1.0, 60_000.0, Unit::Ms).log(),
                Param::knob(k("LFO Rate"), c.lfo_hz, 0.01, 30.0, Unit::Hz).log(),
            ]);
        }
        // The LFOs' switches, shapes and their amp/pan amounts.
        for (n, c) in self.chains.iter().enumerate() {
            let k = |name: &str| format!("{} {name}", n + 1);
            p.extend([
                Param::toggle(k("LFO"), c.lfo_on),
                Param::choice(
                    k("LFO Wave"),
                    c.lfo_wave as usize % LFO_WAVES.len(),
                    LFO_WAVES,
                ),
                Param::knob(k("LFO > Amp"), c.lfo_amp, -1.0, 1.0, Unit::Percent).bipolar(),
                Param::knob(k("LFO > Pan"), c.lfo_pan, -1.0, 1.0, Unit::Percent).bipolar(),
            ]);
        }
        p.extend([
            Param::toggle("Noise", self.noise_on),
            Param::knob("Noise Level", self.noise_db, OFF_DB, 0.0, Unit::Db),
            Param::knob("Noise Color", self.noise_color, 0.0, 1.0, Unit::Percent),
            Param::knob("Noise To F1", self.noise_balance, 0.0, 1.0, Unit::Percent),
            Param::toggle("F1 > F2", self.f1_to_f2),
            Param::toggle("F2 Follows", self.f2_follows),
            Param::knob(
                "Voices",
                self.voices as f32,
                0.0,
                (VOICE_COUNTS.len() - 1) as f32,
                Unit::Count,
            ),
            Param::knob("Glide", self.glide_ms, 0.0, 2_000.0, Unit::Ms),
            Param::toggle("Unison", self.unison),
            Param::knob("Unison Detune", self.unison_cents, 0.0, 50.0, Unit::Cents),
            Param::toggle("Vibrato", self.vibrato),
            Param::knob(
                "Vibrato Amount",
                self.vibrato_cents,
                0.0,
                100.0,
                Unit::Cents,
            ),
            Param::knob("Vibrato Rate", self.vibrato_hz, 0.5, 15.0, Unit::Hz),
            Param::knob("Octave", self.octave as f32, -3.0, 3.0, Unit::Count).bipolar(),
            Param::knob("Transpose", self.transpose, -12.0, 12.0, Unit::Semitones).bipolar(),
            Param::knob("Volume", self.volume_db, -36.0, 6.0, Unit::Db),
        ]);
        p
    }

    /// Knobs eight across: each chain's oscillator, filter and amp rows,
    /// then the globals. Switches and choices sit on the left.
    pub fn knob_layout() -> (Vec<usize>, usize) {
        let mut v = Vec::new();
        for c in 0..2 {
            let b = c * PER_CHAIN;
            v.extend([2, 3, 4, 5, 6, 7, 8, 32].map(|i| b + i));
            v.extend([15, 16, 17, 18, 19, 20, 9, 10].map(|i| b + i));
            v.extend([21, 22, 23, 24, 26, 27, 11, 12].map(|i| b + i));
            v.extend([28, 29, 30, 31].map(|i| b + i));
            let l = 2 * PER_CHAIN + c * 4;
            v.extend([l + 2, l + 3]);
        }
        let g = 2 * PER_CHAIN + 8;
        v.extend([1, 2, 3, 7, 9, 11, 12, 15].map(|i| g + i));
        v.extend([13, 14].map(|i| g + i));
        (v, 8)
    }

    pub fn set(&mut self, i: usize, v: f32) {
        let toggle = v >= 0.5;
        if i < 2 * PER_CHAIN {
            let c = &mut self.chains[i / PER_CHAIN];
            match i % PER_CHAIN {
                0 => c.osc_on = toggle,
                1 => c.wave = (v.round().max(0.0) as usize).min(WAVES.len() - 1) as u8,
                2 => c.octave = v.round().clamp(-3.0, 3.0) as i8,
                3 => c.semi = v.round().clamp(-12.0, 12.0) as i8,
                4 => c.detune = v.clamp(-100.0, 100.0),
                5 => c.pulse_width = v.clamp(0.0, 1.0),
                6 => c.sub = v.clamp(0.0, 1.0),
                7 => c.osc_db = v.clamp(OFF_DB, 0.0),
                8 => c.balance = v.clamp(0.0, 1.0),
                9 => c.pitch_env = v.clamp(-48.0, 48.0),
                10 => c.pitch_env_ms = v.clamp(1.0, 5_000.0),
                11 => c.lfo_pitch = v.clamp(-1.0, 1.0),
                12 => c.lfo_pw = v.clamp(-1.0, 1.0),
                13 => c.filter_on = toggle,
                14 => c.filter = (v.round().max(0.0) as usize).min(FILTERS.len() - 1) as u8,
                15 => c.cutoff = v.clamp(30.0, 18_000.0),
                16 => c.resonance = v.clamp(0.0, 1.0),
                17 => c.drive = v.clamp(0.0, 1.0),
                18 => c.env_cutoff = v.clamp(-1.0, 1.0),
                19 => c.key_cutoff = v.clamp(-1.0, 1.0),
                20 => c.lfo_cutoff = v.clamp(-1.0, 1.0),
                21 => c.filter_env[0] = v.clamp(0.5, 20_000.0),
                22 => c.filter_env[1] = v.clamp(1.0, 60_000.0),
                23 => c.filter_env[2] = v.clamp(0.0, 1.0),
                24 => c.filter_env[3] = v.clamp(1.0, 60_000.0),
                25 => c.amp_on = toggle,
                26 => c.amp_db = v.clamp(OFF_DB, 6.0),
                27 => c.pan = v.clamp(-1.0, 1.0),
                28 => c.amp_env[0] = v.clamp(0.5, 20_000.0),
                29 => c.amp_env[1] = v.clamp(1.0, 60_000.0),
                30 => c.amp_env[2] = v.clamp(0.0, 1.0),
                31 => c.amp_env[3] = v.clamp(1.0, 60_000.0),
                _ => c.lfo_hz = v.clamp(0.01, 30.0),
            }
            return;
        }
        let i = i - 2 * PER_CHAIN;
        if i < 8 {
            let c = &mut self.chains[i / 4];
            match i % 4 {
                0 => c.lfo_on = toggle,
                1 => c.lfo_wave = (v.round().max(0.0) as usize).min(LFO_WAVES.len() - 1) as u8,
                2 => c.lfo_amp = v.clamp(-1.0, 1.0),
                _ => c.lfo_pan = v.clamp(-1.0, 1.0),
            }
            return;
        }
        match i - 8 {
            0 => self.noise_on = toggle,
            1 => self.noise_db = v.clamp(OFF_DB, 0.0),
            2 => self.noise_color = v.clamp(0.0, 1.0),
            3 => self.noise_balance = v.clamp(0.0, 1.0),
            4 => self.f1_to_f2 = toggle,
            5 => self.f2_follows = toggle,
            6 => self.voices = v.round().clamp(0.0, (VOICE_COUNTS.len() - 1) as f32) as u8,
            7 => self.glide_ms = v.clamp(0.0, 2_000.0),
            8 => self.unison = toggle,
            9 => self.unison_cents = v.clamp(0.0, 50.0),
            10 => self.vibrato = toggle,
            11 => self.vibrato_cents = v.clamp(0.0, 100.0),
            12 => self.vibrato_hz = v.clamp(0.5, 15.0),
            13 => self.octave = v.round().clamp(-3.0, 3.0) as i8,
            14 => self.transpose = v.round().clamp(-12.0, 12.0),
            15 => self.volume_db = v.clamp(-36.0, 6.0),
            _ => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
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
    const START: Env = Env {
        stage: Stage::Attack,
        level: 0.0,
    };

    /// One frame: `c` the attack, decay and release steps.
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

    fn release(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
    }
}

#[derive(Clone, Copy)]
struct Voice {
    key: u8,
    velocity: f32,
    age: u64,
    fast: bool,
    /// Semitones now (gliding) and where to.
    pitch: f64,
    target: f64,
    /// Its unison offset, cents.
    cents: f64,
    amp: [Env; 2],
    fenv: [Env; 2],
    /// The pitch envelopes, 1 down to 0.
    pitch_env: [f32; 2],
    phase: [f64; 2],
    sub: [f64; 2],
    lfo: [f64; 2],
    held: [f32; 2],
    /// Two filters, each up to two stages, two state values.
    svf: [[[f64; 2]; 2]; 2],
    /// Per filter, its first (resonant) and second stage.
    coefs: [[[f64; 6]; 2]; 2],
    noise_lp: f32,
    count: usize,
    /// Worked out every [`STRIDE`] frames: the oscillators'
    /// steps and pulse widths.
    dt: [f64; 2],
    width: [f64; 2],
    /// Each amp's left and right gains (pan and the LFO's level and pan).
    pan: [[f32; 2]; 2],
}

impl Voice {
    const IDLE: Voice = Voice {
        key: 0,
        velocity: 0.0,
        age: 0,
        fast: false,
        pitch: 0.0,
        target: 0.0,
        cents: 0.0,
        amp: [Env::IDLE; 2],
        fenv: [Env::IDLE; 2],
        pitch_env: [0.0; 2],
        phase: [0.0; 2],
        sub: [0.0; 2],
        lfo: [0.0; 2],
        held: [0.0; 2],
        svf: [[[0.0; 2]; 2]; 2],
        coefs: [[[0.0; 6]; 2]; 2],
        noise_lp: 0.0,
        count: 0,
        dt: [0.0; 2],
        width: [0.5; 2],
        pan: [[0.0; 2]; 2],
    };

    fn sounding(&self) -> bool {
        self.amp.iter().any(|e| e.stage != Stage::Idle)
    }

    fn held(&self) -> bool {
        self.amp
            .iter()
            .any(|e| matches!(e.stage, Stage::Attack | Stage::Decay | Stage::Sustain))
    }
}

#[inline]
fn blep(t: f64, dt: f64) -> f64 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

/// One sample of an oscillator at phase `p`, step `dt`, pulse width `w`.
#[inline]
fn osc(wave: u8, p: f64, dt: f64, w: f64, noise: f32) -> f64 {
    match wave {
        0 => (p * std::f64::consts::TAU).sin(),
        1 => 2.0 * p - 1.0 - blep(p, dt),
        2 => {
            let naive = if p < w { 1.0 } else { -1.0 };
            naive + blep(p, dt) - blep((p - w).rem_euclid(1.0), dt) - (2.0 * w - 1.0)
        }
        _ => noise as f64,
    }
}

/// One frame through a state-variable filter.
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

fn coefs(kind: u8, rate: f64, hz: f64, res: f64) -> [f64; 6] {
    let q = 0.5 + res * res * 20.0;
    let c = match kind {
        2 | 3 | 7 | 8 => SvfCoefs::bandpass(rate, hz, q.max(0.7)),
        4 => SvfCoefs::notch(rate, hz, q),
        5 | 6 => SvfCoefs::highpass(rate, hz, q),
        _ => SvfCoefs::lowpass(rate, hz, q),
    };
    [c.a1, c.a2, c.a3, c.m0, c.m1, c.m2]
}

/// 24 dB and 12 dB band-pass kinds run the filter twice.
fn stages(kind: u8) -> usize {
    if matches!(kind, 1 | 3 | 6 | 8) {
        2
    } else {
        1
    }
}

fn gain(db: f32) -> f32 {
    if db <= OFF_DB {
        0.0
    } else {
        from_db(db)
    }
}

pub struct Analog {
    pub(crate) s: AnalogSettings,
    rate: f64,
    voices: Box<[Voice; MAX_VOICES]>,
    notes: u64,
    seed: u32,
    volume: Smooth,
    vibrato: f64,
    bend: f64,
}

impl Analog {
    pub fn new(s: &AnalogSettings, rate: f64) -> Analog {
        Analog {
            s: *s,
            rate,
            voices: Box::new([Voice::IDLE; MAX_VOICES]),
            notes: 0,
            seed: 0x51ed_270b,
            volume: Smooth::knob(from_db(s.volume_db), rate),
            vibrato: 0.0,
            bend: 0.0,
        }
    }

    pub fn set(&mut self, i: usize, v: f32) {
        self.s.set(i, v);
        self.volume.set(from_db(self.s.volume_db));
    }

    #[inline]
    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    fn per_note(&self) -> usize {
        if self.s.unison {
            2
        } else {
            1
        }
    }

    fn allowed(&self) -> usize {
        (VOICE_COUNTS[self.s.voices as usize % VOICE_COUNTS.len()] * self.per_note())
            .min(MAX_VOICES - 8)
    }

    fn note_on(&mut self, key: u8, velocity: f32) {
        let allowed = self.allowed();
        let pitch = key as f64 + self.s.transpose as f64 + self.s.octave as f64 * 12.0;
        // One voice: a held note glides to the new key.
        if allowed <= self.per_note() {
            let mut slid = false;
            for v in self.voices[..allowed].iter_mut().filter(|v| v.held()) {
                v.key = key;
                v.target = pitch;
                if self.s.glide_ms <= 0.0 {
                    v.pitch = pitch;
                }
                slid = true;
            }
            if slid {
                return;
            }
        }
        // Where the last note was, for glide.
        let from = self.voices[..allowed]
            .iter()
            .filter(|v| v.sounding())
            .max_by_key(|v| v.age)
            .map(|v| v.pitch);
        self.notes += 1;
        for u in 0..self.per_note() {
            let slot = self.voices[..allowed]
                .iter()
                .position(|v| !v.sounding())
                .unwrap_or_else(|| {
                    (0..allowed)
                        .min_by_key(|&i| self.voices[i].age)
                        .unwrap_or(0)
                });
            if self.voices[slot].sounding() {
                if let Some(spare) = self.voices[allowed..].iter().position(|v| !v.sounding()) {
                    let mut old = self.voices[slot];
                    old.fast = true;
                    for e in old.amp.iter_mut() {
                        e.release();
                    }
                    self.voices[allowed + spare] = old;
                }
            }
            let cents = if self.per_note() == 2 {
                (u as f64 - 0.5) * self.s.unison_cents as f64
            } else {
                0.0
            };
            let start = match from {
                Some(p) if self.s.glide_ms > 0.0 => p,
                _ => pitch,
            };
            let phase = [
                (self.random() as f64 + 1.0) * 0.5,
                (self.random() as f64 + 1.0) * 0.5,
            ];
            let held = [self.random(), self.random()];
            self.voices[slot] = Voice {
                key,
                velocity,
                age: self.notes,
                pitch: start,
                target: pitch,
                cents,
                // An amp that's off has no envelope to keep the voice up.
                amp: [0, 1].map(|c| {
                    if self.s.chains[c].amp_on {
                        Env::START
                    } else {
                        Env::IDLE
                    }
                }),
                fenv: [Env::START; 2],
                pitch_env: [1.0; 2],
                phase,
                held,
                ..Voice::IDLE
            };
        }
    }

    fn note_off(&mut self, key: u8) {
        for v in self.voices.iter_mut().filter(|v| v.key == key && v.held()) {
            for e in v.amp.iter_mut().chain(v.fenv.iter_mut()) {
                e.release();
            }
        }
    }

    fn event(&mut self, m: &Midi) {
        match (m.data[0] & 0xF0, m.data[1], m.data[2]) {
            (0x90, k, v) if v > 0 => self.note_on(k, v as f32 / 127.0),
            (0x90, k, _) | (0x80, k, _) => self.note_off(k),
            (0xE0, lsb, msb) => {
                let v = ((msb as i32) << 7 | lsb as i32) - 8192;
                self.bend = v as f64 / 8192.0 * 2.0;
            }
            (0xB0, 120 | 123, _) => {
                let hard = m.data[1] == 120;
                for v in self.voices.iter_mut().filter(|v| v.sounding()) {
                    for e in v.amp.iter_mut().chain(v.fenv.iter_mut()) {
                        e.release();
                    }
                    v.fast |= hard;
                }
            }
            _ => {}
        }
    }

    /// Plays the block's notes into `buf`, adding.
    pub fn play(&mut self, midi: &[Midi], buf: &mut [[f32; 2]]) {
        use std::f64::consts::TAU;
        let s = self.s;
        let rate = self.rate;
        let r32 = rate as f32;
        let coef = |ms: f32| 1.0 - (-1.0 / (ms.max(0.05) * 0.001 * r32)).exp();
        // Releases fall 60 dB over their time.
        let env_c = |e: &[f32; 4]| [coef(e[0]), coef(e[1]), coef(e[3] / 6.9)];
        let amp_c = [env_c(&s.chains[0].amp_env), env_c(&s.chains[1].amp_env)];
        // The filter envelopes step once a stride.
        let stride_c = |e: &[f32; 4]| {
            let k = STRIDE as f32;
            [coef(e[0] / k), coef(e[1] / k), coef(e[3] / 6.9 / k)]
        };
        let fil_c = [
            stride_c(&s.chains[0].filter_env),
            stride_c(&s.chains[1].filter_env),
        ];
        // The pitch envelopes' fall over one stride.
        let pe_c = [
            (-(STRIDE as f32) / (s.chains[0].pitch_env_ms * 0.001 * r32)).exp(),
            (-(STRIDE as f32) / (s.chains[1].pitch_env_ms * 0.001 * r32)).exp(),
        ];
        let fast = coef(3.0);
        let glide = if s.glide_ms > 0.0 {
            1.0 - (1.0 - coef(s.glide_ms) as f64).powi(STRIDE as i32)
        } else {
            1.0
        };
        let osc_g = [
            if s.chains[0].osc_on {
                gain(s.chains[0].osc_db)
            } else {
                0.0
            },
            if s.chains[1].osc_on {
                gain(s.chains[1].osc_db)
            } else {
                0.0
            },
        ];
        let noise_g = if s.noise_on { gain(s.noise_db) } else { 0.0 };
        let noise_c = 0.02 + 0.98 * s.noise_color;
        let amp_g = [
            if s.chains[0].amp_on {
                gain(s.chains[0].amp_db)
            } else {
                0.0
            },
            if s.chains[1].amp_on {
                gain(s.chains[1].amp_db)
            } else {
                0.0
            },
        ];
        let width = 1.0 / (self.per_note() as f32).sqrt();
        let nyquist = rate * 0.45;
        let vib_step = s.vibrato_hz as f64 / rate;
        // Noise only where something listens to it.
        let needs_noise = noise_g > 0.0
            || s.chains
                .iter()
                .any(|c| (c.osc_on && c.wave == 3) || (c.lfo_on && c.lfo_wave >= 3));
        let mut next = 0;
        for (i, f) in buf.iter_mut().enumerate() {
            while next < midi.len() && midi[next].frame as usize <= i {
                let m = midi[next];
                self.event(&m);
                next += 1;
            }
            let volume = self.volume.tick();
            self.vibrato = (self.vibrato + vib_step).fract();
            let vib = if s.vibrato {
                (self.vibrato * TAU).sin() * s.vibrato_cents as f64 / 100.0
            } else {
                0.0
            };
            let bend = self.bend;
            let mut out = [0.0f32; 2];
            for k in 0..MAX_VOICES {
                if !self.voices[k].sounding() {
                    continue;
                }
                let noise = if needs_noise { self.random() } else { 0.0 };
                let v = &mut self.voices[k];
                let f_fast = v.fast.then_some(fast);
                let a = [
                    v.amp[0].tick(&amp_c[0], s.chains[0].amp_env[2], f_fast),
                    v.amp[1].tick(&amp_c[1], s.chains[1].amp_env[2], f_fast),
                ];
                if !v.sounding() {
                    *v = Voice::IDLE;
                    continue;
                }
                // Pitch, the LFOs, pulse widths and the filters' cutoffs,
                // every few frames.
                if v.count == 0 {
                    v.count = STRIDE;
                    v.pitch += (v.target - v.pitch) * glide;
                    let mut oct1 = 0.0;
                    for c in 0..2 {
                        let ch = &s.chains[c];
                        // The filter envelope steps a stride at a time.
                        let fe = if ch.filter_on {
                            v.fenv[c].tick(&fil_c[c], ch.filter_env[2], None)
                        } else {
                            0.0
                        };
                        let l = if ch.lfo_on {
                            let p = v.lfo[c];
                            let step = ch.lfo_hz as f64 / rate * STRIDE as f64;
                            if p + step >= 1.0 {
                                v.held[c] = noise;
                            }
                            v.lfo[c] = (p + step).fract();
                            match ch.lfo_wave {
                                0 => (p * TAU).sin() as f32,
                                1 => 1.0 - 4.0 * (p as f32 - 0.5).abs(),
                                2 => {
                                    if p < 0.5 {
                                        1.0
                                    } else {
                                        -1.0
                                    }
                                }
                                3 => v.held[c],
                                _ => noise,
                            }
                        } else {
                            0.0
                        };
                        let pan = (ch.pan + ch.lfo_pan * l).clamp(-1.0, 1.0);
                        let angle = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
                        let level = (1.0 + ch.lfo_amp * l).max(0.0)
                            * std::f32::consts::SQRT_2
                            * amp_g[c]
                            * width;
                        v.pan[c] = [angle.cos() * level, angle.sin() * level];
                        if osc_g[c] > 0.0 {
                            let pe = v.pitch_env[c];
                            v.pitch_env[c] *= pe_c[c];
                            let semis = v.pitch
                                + bend
                                + vib
                                + v.cents / 100.0
                                + ch.octave as f64 * 12.0
                                + ch.semi as f64
                                + ch.detune as f64 / 100.0
                                + (ch.pitch_env * pe) as f64
                                + (ch.lfo_pitch * l) as f64 * 12.0;
                            let hz = (440.0 * ((semis - 69.0) / 12.0).exp2()).min(nyquist);
                            v.dt[c] = hz / rate;
                            v.width[c] =
                                (ch.pulse_width + 0.5 * ch.lfo_pw * l).clamp(0.05, 0.95) as f64;
                        }
                        let mut oct = 8.0 * (ch.env_cutoff * fe + ch.lfo_cutoff * l)
                            + ch.key_cutoff * (v.key as f32 - 60.0) / 12.0;
                        if c == 0 {
                            oct1 = oct;
                        } else if s.f2_follows {
                            oct += oct1;
                        }
                        if !ch.filter_on {
                            continue;
                        }
                        let hz = (ch.cutoff as f64 * (oct as f64).exp2()).clamp(20.0, nyquist);
                        v.coefs[c][0] = coefs(ch.filter, rate, hz, ch.resonance as f64);
                        if stages(ch.filter) > 1 {
                            // The second stage is plain, so 24 dB slopes
                            // ring no louder than 12 dB ones.
                            v.coefs[c][1] = coefs(ch.filter, rate, hz, 0.0);
                        }
                    }
                }
                v.count -= 1;
                // Oscillators and noise, split between the filters.
                let mut into = [0.0f64; 2];
                for (c, &og) in osc_g.iter().enumerate() {
                    let ch = &s.chains[c];
                    if og <= 0.0 {
                        continue;
                    }
                    let dt = v.dt[c];
                    let mut x = osc(ch.wave, v.phase[c], dt, v.width[c], noise);
                    if ch.sub > 0.0 {
                        let sub = if v.sub[c] < 0.5 { 1.0 } else { -1.0 };
                        x += sub * ch.sub as f64;
                        v.sub[c] = (v.sub[c] + dt * 0.5).fract();
                    }
                    v.phase[c] = (v.phase[c] + dt).fract();
                    let x = x * og as f64;
                    into[0] += x * ch.balance as f64;
                    into[1] += x * (1.0 - ch.balance) as f64;
                }
                if noise_g > 0.0 {
                    v.noise_lp += (noise - v.noise_lp) * noise_c;
                    let n = (v.noise_lp * noise_g) as f64;
                    into[0] += n * s.noise_balance as f64;
                    into[1] += n * (1.0 - s.noise_balance) as f64;
                }
                let mut y = [0.0f64; 2];
                for c in 0..2 {
                    let ch = &s.chains[c];
                    let mut x = into[c];
                    if c == 1 && s.f1_to_f2 {
                        x += y[0];
                    }
                    if ch.filter_on {
                        let d = 1.0 + 8.0 * ch.drive as f64;
                        if ch.drive > 0.0 {
                            x = (x * d).tanh() / d.tanh();
                        }
                        for st in 0..stages(ch.filter) {
                            x = svf(&mut v.svf[c][st], &v.coefs[c][st], x);
                        }
                    }
                    y[c] = x;
                }
                // Filter 1 feeding filter 2 leaves through amp 2.
                if s.f1_to_f2 {
                    y[0] = 0.0;
                }
                let vel = 0.4 + 0.6 * v.velocity;
                for c in 0..2 {
                    if y[c] == 0.0 {
                        continue;
                    }
                    let g = y[c] as f32 * a[c] * vel;
                    out[0] += g * v.pan[c][0];
                    out[1] += g * v.pan[c][1];
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn run(a: &mut Analog, midi: &[Midi], frames: usize) -> Vec<[f32; 2]> {
        let mut buf = vec![[0.0f32; 2]; frames];
        a.play(midi, &mut buf);
        buf
    }

    fn peak(b: &[[f32; 2]]) -> f32 {
        b.iter().fold(0.0, |m, f| m.max(f[0].abs()).max(f[1].abs()))
    }

    fn pitch(b: &[[f32; 2]]) -> f32 {
        let ups = b
            .windows(2)
            .filter(|w| w[0][0] <= 0.0 && w[1][0] > 0.0)
            .count();
        ups as f32 / (b.len() as f32 / 48_000.0)
    }

    #[test]
    fn plays_and_releases() {
        let mut a = Analog::new(&AnalogSettings::default(), 48_000.0);
        let b = run(&mut a, &[Midi::note_on(0, 0, 60, 100)], 9_600);
        assert!(peak(&b[4_800..]) > 0.02 && peak(&b) < 1.0, "{}", peak(&b));
        run(&mut a, &[Midi::note_off(0, 0, 60)], 48_000);
        assert_eq!(a.sounding(), 0);
        assert_eq!(peak(&run(&mut a, &[], 480)), 0.0);
    }

    #[test]
    fn a_sine_plays_its_key() {
        let mut s = AnalogSettings::default();
        s.chains[0].wave = 0;
        s.chains[0].filter_on = false;
        let mut a = Analog::new(&s, 48_000.0);
        let b = run(&mut a, &[Midi::note_on(0, 0, 69, 127)], 24_000);
        assert!(
            (pitch(&b[4_800..]) - 440.0).abs() < 4.0,
            "{}",
            pitch(&b[4_800..])
        );
    }

    #[test]
    fn every_setting_reads_back() {
        for s in [AnalogSettings::default(), AnalogSettings::brass()] {
            let mut t = AnalogSettings {
                chains: [Chain::default(); 2],
                ..Default::default()
            };
            for (i, p) in s.params().iter().enumerate() {
                t.set(i, p.value);
            }
            assert_eq!(t, s);
        }
    }

    #[test]
    fn every_filter_and_wave_stays_finite() {
        for f in 0..FILTERS.len() as u8 {
            for w in 0..WAVES.len() as u8 {
                let mut s = AnalogSettings::default();
                s.chains[0].filter = f;
                s.chains[0].wave = w;
                s.chains[0].resonance = 1.0;
                s.chains[0].drive = 1.0;
                let mut a = Analog::new(&s, 48_000.0);
                let b = run(&mut a, &[Midi::note_on(0, 0, 48, 127)], 9_600);
                assert!(
                    b.iter().all(|f| f[0].is_finite() && f[0].abs() < 4.0),
                    "{} {}",
                    FILTERS[f as usize],
                    WAVES[w as usize]
                );
                assert!(
                    peak(&b) > 1e-3,
                    "{} {} silent",
                    FILTERS[f as usize],
                    WAVES[w as usize]
                );
            }
        }
    }

    #[test]
    fn one_voice_glides_and_unison_doubles() {
        let s = AnalogSettings {
            voices: 0,
            glide_ms: 50.0,
            ..Default::default()
        };
        let mut a = Analog::new(&s, 48_000.0);
        run(&mut a, &[Midi::note_on(0, 0, 48, 100)], 4_800);
        run(&mut a, &[Midi::note_on(0, 0, 60, 100)], 10);
        assert_eq!(a.sounding(), 1);
        let v = a.voices.iter().find(|v| v.held()).unwrap();
        assert!(v.pitch > 48.0 && v.pitch < 59.0);
        let s = AnalogSettings {
            unison: true,
            ..Default::default()
        };
        let mut a = Analog::new(&s, 48_000.0);
        run(&mut a, &[Midi::note_on(0, 0, 60, 100)], 10);
        assert_eq!(a.sounding(), 2);
    }

    #[test]
    fn the_cutoff_darkens() {
        let energy = |hz: f32| {
            let mut s = AnalogSettings::default();
            s.chains[0].cutoff = hz;
            s.chains[0].env_cutoff = 0.0;
            let mut a = Analog::new(&s, 48_000.0);
            let b = run(&mut a, &[Midi::note_on(0, 0, 36, 127)], 9_600);
            let d: f32 = b.windows(2).map(|w| (w[1][0] - w[0][0]).powi(2)).sum();
            d / b.iter().map(|f| f[0] * f[0]).sum::<f32>()
        };
        assert!(energy(300.0) * 4.0 < energy(15_000.0));
    }
}

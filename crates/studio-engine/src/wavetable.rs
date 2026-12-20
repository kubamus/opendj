//! Wavetable: a simpler take on Live's Wavetable. Two wavetable
//! oscillators and a sub, a filter, one envelope and unison, on the
//! Adventure Kid Waveforms (AKWF, CC0) in place of Live's own tables.
//!
//! A table is a row of single-cycle waves; Position sweeps through it,
//! blending neighbours. Each wave is kept at several bandwidths (one per
//! octave), so high notes don't alias. A table is worked out the first time
//! a device needs it, off the audio thread, and kept for the rest of the
//! run; a table picked while the device plays comes in a moment later.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Once, OnceLock};

use fundsp::svf::SvfCoefs;
use opendj_plugin_host::shm::Midi;

pub use crate::akwf_tables::{NAMES, TABLES};
use crate::devices::{from_db, Param, Unit};
use crate::kit::Smooth;

/// Samples in one AKWF wave.
const AKWF_LEN: usize = 600;
/// Samples in one wave as it plays.
const LEN: usize = 2048;
/// Bandwidths kept per wave: level `l` holds harmonics up to `1024 >> l`.
const LEVELS: usize = 11;
/// The most notes it plays at once.
pub const MAX_VOICES: usize = 32;
/// The most unison voices per note.
pub const MAX_UNISON: usize = 8;

pub const FILTERS: &[&str] = &["Low-pass", "High-pass", "Band-pass"];
pub const SUB_OCTAVES: &[&str] = &["-1 oct", "-2 oct"];

static AKWF: &[u8] = include_bytes!("../data/akwf.bin");

/// One table, every wave at every bandwidth.
pub struct Table {
    frames: usize,
    data: Vec<f32>,
}

impl Table {
    fn wave(&self, frame: usize, level: usize) -> &[f32] {
        let at = (frame * LEVELS + level) * LEN;
        &self.data[at..at + LEN]
    }

    /// The sample at `phase` (0..1) between waves `pos` (0..1) apart.
    #[inline]
    fn read(&self, pos: f32, level: usize, phase: f64) -> f32 {
        let x = pos.clamp(0.0, 1.0) * (self.frames - 1) as f32;
        let a = x.floor() as usize;
        let b = (a + 1).min(self.frames - 1);
        let t = x - a as f32;
        let p = phase * LEN as f64;
        let i = p as usize % LEN;
        let j = (i + 1) % LEN;
        let f = (p - p.floor()) as f32;
        let (wa, wb) = (self.wave(a, level), self.wave(b, level));
        let va = wa[i] + (wa[j] - wa[i]) * f;
        if t <= 0.0 {
            return va;
        }
        let vb = wb[i] + (wb[j] - wb[i]) * f;
        va + (vb - va) * t
    }
}

/// Where table `i`'s waves start in [`AKWF`].
fn first_wave(i: usize) -> usize {
    TABLES[..i].iter().map(|t| t.3).sum()
}

fn build(i: usize) -> Table {
    use realfft::RealFftPlanner;
    let frames = TABLES[i].3;
    let first = first_wave(i);
    let mut planner = RealFftPlanner::<f32>::new();
    let fwd = planner.plan_fft_forward(AKWF_LEN);
    let inv = planner.plan_fft_inverse(LEN);
    let mut data = vec![0.0; frames * LEVELS * LEN];
    let mut input = fwd.make_input_vec();
    let mut spectrum = fwd.make_output_vec();
    let mut wide = inv.make_input_vec();
    let mut out = inv.make_output_vec();
    for k in 0..frames {
        let at = (first + k) * AKWF_LEN * 2;
        for (n, x) in input.iter_mut().enumerate() {
            let b = &AKWF[at + n * 2..at + n * 2 + 2];
            *x = i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0;
        }
        fwd.process(&mut input, &mut spectrum).expect("fft");
        for level in 0..LEVELS {
            let top = 1024 >> level;
            wide.iter_mut().for_each(|c| *c = Default::default());
            // No DC: an offset would thump on every note.
            let n = spectrum.len().min(top + 1).min(wide.len() - 1);
            wide[1..n].copy_from_slice(&spectrum[1..n]);
            inv.process(&mut wide, &mut out).expect("ifft");
            let dst = (k * LEVELS + level) * LEN;
            // The forward pass scales by AKWF_LEN; undo it.
            for (d, s) in data[dst..dst + LEN].iter_mut().zip(&out) {
                *d = s / AKWF_LEN as f32;
            }
        }
    }
    Table { frames, data }
}

static BUILT: [OnceLock<Table>; 64] = [const { OnceLock::new() }; 64];
/// Tables asked for from the audio thread, one bit each.
static WANTED: AtomicU64 = AtomicU64::new(0);
static BUILDER: Once = Once::new();

/// Table `i`, worked out now if it isn't yet. Not for the audio thread.
pub fn table(i: usize) -> &'static Table {
    let i = i.min(TABLES.len() - 1);
    BUILT[i].get_or_init(|| build(i))
}

/// Table `i` if it's ready; otherwise asks for it and returns `None`.
/// Never blocks or allocates.
fn ready(i: usize) -> Option<&'static Table> {
    let i = i.min(TABLES.len() - 1);
    let t = BUILT[i].get();
    if t.is_none() {
        WANTED.fetch_or(1 << i, Ordering::Relaxed);
    }
    t
}

/// Starts the thread that works out tables the audio thread asks for.
fn start_builder() {
    BUILDER.call_once(|| {
        std::thread::Builder::new()
            .name("wavetables".into())
            .spawn(|| loop {
                let w = WANTED.swap(0, Ordering::Relaxed);
                for i in 0..TABLES.len() {
                    if w & (1 << i) != 0 {
                        table(i);
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            })
            .ok();
    });
}

/// One oscillator's settings.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Osc {
    pub on: bool,
    /// Into [`TABLES`].
    pub table: u16,
    /// Through the table's waves, 0..1.
    pub position: f32,
    /// Semitones.
    pub transpose: f32,
    /// Cents.
    pub detune: f32,
    /// 0..1.
    pub gain: f32,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WavetableSettings {
    pub osc: [Osc; 2],
    pub sub_on: bool,
    pub sub_gain: f32,
    /// 0 an octave down, 1 two.
    pub sub_octave: u8,
    pub filter: bool,
    /// See [`FILTERS`].
    pub filter_type: u8,
    pub cutoff: f32,
    /// 0..1.
    pub resonance: f32,
    /// How far the envelope moves the cutoff, in octaves (-5..5).
    pub env_cutoff: f32,
    pub attack_ms: f32,
    pub decay_ms: f32,
    /// 0..1.
    pub sustain: f32,
    pub release_ms: f32,
    /// Unison voices per note, 1..8.
    pub unison: u8,
    /// Unison detune and spread, 0..1.
    pub unison_amount: f32,
    pub volume_db: f32,
    /// How much a soft note is quieter, 0..1.
    pub velocity: f32,
    /// 1..32.
    pub voices: u8,
}

impl Default for WavetableSettings {
    fn default() -> Self {
        let osc = Osc {
            on: true,
            table: 0,
            position: 0.0,
            transpose: 0.0,
            detune: 0.0,
            gain: 0.7,
        };
        WavetableSettings {
            osc: [
                osc,
                Osc {
                    on: false,
                    table: 4,
                    ..osc
                },
            ],
            sub_on: false,
            sub_gain: 0.5,
            sub_octave: 0,
            filter: true,
            filter_type: 0,
            cutoff: 8_000.0,
            resonance: 0.1,
            env_cutoff: 0.0,
            attack_ms: 1.0,
            decay_ms: 600.0,
            sustain: 0.8,
            release_ms: 120.0,
            unison: 1,
            unison_amount: 0.25,
            volume_db: -12.0,
            velocity: 0.35,
            voices: 8,
        }
    }
}

impl WavetableSettings {
    pub fn summary(&self) -> String {
        let name = |o: &Osc| NAMES[(o.table as usize).min(NAMES.len() - 1)];
        let mut parts: Vec<&str> = self.osc.iter().filter(|o| o.on).map(name).collect();
        if parts.is_empty() {
            parts.push("No oscillator on");
        }
        parts.join(" + ")
    }

    pub fn params(&self) -> Vec<Param> {
        let mut p = Vec::new();
        for (n, o) in self.osc.iter().enumerate() {
            let n = n + 1;
            p.push(Param::toggle(format!("Osc {n}"), o.on));
            p.push(Param::choice(
                format!("Osc {n} Wave"),
                o.table as usize,
                NAMES,
            ));
            p.push(Param::knob(
                format!("Osc {n} Pos"),
                o.position,
                0.0,
                1.0,
                Unit::Percent,
            ));
            p.push(
                Param::knob(
                    format!("Osc {n} Pitch"),
                    o.transpose,
                    -48.0,
                    48.0,
                    Unit::Semitones,
                )
                .bipolar(),
            );
            p.push(
                Param::knob(
                    format!("Osc {n} Detune"),
                    o.detune,
                    -50.0,
                    50.0,
                    Unit::Cents,
                )
                .bipolar(),
            );
            p.push(Param::knob(
                format!("Osc {n} Gain"),
                o.gain,
                0.0,
                1.0,
                Unit::Percent,
            ));
        }
        p.extend([
            Param::toggle("Sub", self.sub_on),
            Param::knob("Sub Gain", self.sub_gain, 0.0, 1.0, Unit::Percent),
            Param::choice("Sub Octave", self.sub_octave as usize, SUB_OCTAVES),
            Param::toggle("Filter", self.filter),
            Param::choice("Filter Type", self.filter_type as usize, FILTERS),
            Param::knob("Cutoff", self.cutoff, 30.0, 20_000.0, Unit::Hz).log(),
            Param::knob("Resonance", self.resonance, 0.0, 1.0, Unit::Percent),
            Param::knob("Env > Cutoff", self.env_cutoff, -5.0, 5.0, Unit::Octaves).bipolar(),
            Param::knob("Attack", self.attack_ms, 0.1, 20_000.0, Unit::Ms).log(),
            Param::knob("Decay", self.decay_ms, 1.0, 60_000.0, Unit::Ms).log(),
            Param::knob("Sustain", self.sustain, 0.0, 1.0, Unit::Percent),
            Param::knob("Release", self.release_ms, 1.0, 60_000.0, Unit::Ms).log(),
            Param::knob(
                "Unison",
                self.unison as f32,
                1.0,
                MAX_UNISON as f32,
                Unit::Count,
            ),
            Param::knob("Unison Amt", self.unison_amount, 0.0, 1.0, Unit::Percent),
            Param::knob("Volume", self.volume_db, -36.0, 12.0, Unit::Db),
            Param::knob("Vel > Vol", self.velocity, 0.0, 1.0, Unit::Percent),
            Param::knob(
                "Voices",
                self.voices as f32,
                1.0,
                MAX_VOICES as f32,
                Unit::Count,
            ),
        ]);
        p
    }

    /// Changes one setting (see [`WavetableSettings::params`]). Never
    /// allocates.
    pub fn set(&mut self, i: usize, v: f32) {
        if i < 12 {
            let o = &mut self.osc[i / 6];
            match i % 6 {
                0 => o.on = v >= 0.5,
                1 => o.table = v.round().clamp(0.0, (TABLES.len() - 1) as f32) as u16,
                2 => o.position = v.clamp(0.0, 1.0),
                3 => o.transpose = v.round().clamp(-48.0, 48.0),
                4 => o.detune = v.clamp(-50.0, 50.0),
                _ => o.gain = v.clamp(0.0, 1.0),
            }
            return;
        }
        match i {
            12 => self.sub_on = v >= 0.5,
            13 => self.sub_gain = v.clamp(0.0, 1.0),
            14 => self.sub_octave = v.round().clamp(0.0, 1.0) as u8,
            15 => self.filter = v >= 0.5,
            16 => self.filter_type = v.round().clamp(0.0, 2.0) as u8,
            17 => self.cutoff = v.clamp(30.0, 20_000.0),
            18 => self.resonance = v.clamp(0.0, 1.0),
            19 => self.env_cutoff = v.clamp(-5.0, 5.0),
            20 => self.attack_ms = v.clamp(0.1, 20_000.0),
            21 => self.decay_ms = v.clamp(1.0, 60_000.0),
            22 => self.sustain = v.clamp(0.0, 1.0),
            23 => self.release_ms = v.clamp(1.0, 60_000.0),
            24 => self.unison = v.round().clamp(1.0, MAX_UNISON as f32) as u8,
            25 => self.unison_amount = v.clamp(0.0, 1.0),
            26 => self.volume_db = v.clamp(-36.0, 12.0),
            27 => self.velocity = v.clamp(0.0, 1.0),
            28 => self.voices = v.round().clamp(1.0, MAX_VOICES as f32) as u8,
            _ => {}
        }
    }

    /// The panel's knob order, five across: each oscillator's row (its
    /// wave is a knob that steps through the tables), sub and filter,
    /// envelope and unison, then output. The on switches sit on the left.
    pub fn knob_layout() -> (Vec<usize>, usize) {
        (
            vec![
                1, 2, 3, 4, 5, //
                7, 8, 9, 10, 11, //
                13, 14, 17, 18, 19, //
                20, 21, 22, 23, 24, //
                25, 26, 27, 28, 16,
            ],
            5,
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
struct Voice {
    stage: Stage,
    key: u8,
    env: f32,
    gain: f32,
    age: u64,
    fast: bool,
    /// Each oscillator's unison phases, 0..1.
    phase: [[f64; MAX_UNISON]; 2],
    sub: f64,
    svf: [[f64; 2]; 2],
    /// The filter's coefficients: a1, a2, a3, m0, m1, m2.
    coefs: [f64; 6],
    count: usize,
}

impl Voice {
    fn idle() -> Voice {
        Voice {
            stage: Stage::Idle,
            key: 0,
            env: 0.0,
            gain: 0.0,
            age: 0,
            fast: false,
            phase: [[0.0; MAX_UNISON]; 2],
            sub: 0.0,
            svf: [[0.0; 2]; 2],
            coefs: [0.0; 6],
            count: 0,
        }
    }
}

/// Frames between filter updates.
const STRIDE: usize = 16;

pub struct Wavetable {
    pub(crate) s: WavetableSettings,
    rate: f64,
    voices: Box<[Voice; MAX_VOICES]>,
    notes: u64,
    tables: [&'static Table; 2],
    /// The tables in `tables`, by index.
    loaded: [usize; 2],
    volume: Smooth,
    cutoff: Smooth,
    position: [Smooth; 2],
    /// A cheap random for unison start phases.
    seed: u32,
}

impl Wavetable {
    pub fn new(s: &WavetableSettings, rate: f64) -> Wavetable {
        start_builder();
        let tables = [
            table(s.osc[0].table as usize),
            table(s.osc[1].table as usize),
        ];
        Wavetable {
            s: s.clone(),
            rate,
            voices: Box::new([Voice::idle(); MAX_VOICES]),
            notes: 0,
            tables,
            loaded: [s.osc[0].table as usize, s.osc[1].table as usize],
            volume: Smooth::knob(from_db(s.volume_db), rate),
            cutoff: Smooth::knob(s.cutoff.ln(), rate),
            position: [
                Smooth::knob(s.osc[0].position, rate),
                Smooth::knob(s.osc[1].position, rate),
            ],
            seed: 0x9E37_79B9,
        }
    }

    pub fn set(&mut self, i: usize, v: f32) {
        self.s.set(i, v);
        self.volume.set(from_db(self.s.volume_db));
        self.cutoff.set(self.s.cutoff.ln());
        for k in 0..2 {
            self.position[k].set(self.s.osc[k].position);
        }
    }

    fn random(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f64 / u32::MAX as f64
    }

    fn note_on(&mut self, key: u8, velocity: f32) {
        let allowed = (self.s.voices as usize).clamp(1, MAX_VOICES);
        let slot = self.voices[..allowed]
            .iter()
            .position(|v| v.stage == Stage::Idle)
            .unwrap_or_else(|| {
                (0..allowed)
                    .min_by_key(|&i| self.voices[i].age)
                    .unwrap_or(0)
            });
        if self.voices[slot].stage != Stage::Idle {
            if let Some(spare) = self.voices[allowed..]
                .iter()
                .position(|v| v.stage == Stage::Idle)
            {
                let mut old = self.voices[slot];
                old.stage = Stage::Release;
                old.fast = true;
                self.voices[allowed + spare] = old;
            }
        }
        self.notes += 1;
        let mut v = Voice::idle();
        v.key = key;
        v.stage = Stage::Attack;
        v.gain = 1.0 - self.s.velocity * (1.0 - velocity.clamp(0.0, 1.0));
        v.age = self.notes;
        // Unison voices start apart, so they don't sum to one loud wave.
        for osc in v.phase.iter_mut() {
            for ph in osc.iter_mut().skip(1) {
                *ph = self.random();
            }
        }
        self.voices[slot] = v;
    }

    fn note_off(&mut self, key: u8) {
        for v in self
            .voices
            .iter_mut()
            .filter(|v| v.key == key && v.stage != Stage::Idle)
        {
            v.stage = Stage::Release;
        }
    }

    fn event(&mut self, m: &Midi) {
        match (m.data[0] & 0xF0, m.data[2]) {
            (0x90, v) if v > 0 => self.note_on(m.data[1], v as f32 / 127.0),
            (0x90, _) | (0x80, _) => self.note_off(m.data[1]),
            (0xB0, _) if m.data[1] == 123 => {
                for v in self.voices.iter_mut().filter(|v| v.stage != Stage::Idle) {
                    v.stage = Stage::Release;
                }
            }
            (0xB0, _) if m.data[1] == 120 => {
                for v in self.voices.iter_mut().filter(|v| v.stage != Stage::Idle) {
                    v.stage = Stage::Release;
                    v.fast = true;
                }
            }
            _ => {}
        }
    }

    /// Plays the block's notes (`midi`, at their frames) into `buf`.
    pub fn play(&mut self, midi: &[Midi], buf: &mut [[f32; 2]]) {
        // A table picked while playing: in once it's worked out.
        for k in 0..2 {
            let want = self.s.osc[k].table as usize;
            if want != self.loaded[k] {
                if let Some(t) = ready(want) {
                    self.tables[k] = t;
                    self.loaded[k] = want;
                }
            }
        }
        let rate = self.rate as f32;
        let coef = |ms: f32| 1.0 - (-1.0 / (ms.max(0.05) * 0.001 * rate)).exp();
        let (attack, decay, release, fast) = (
            coef(self.s.attack_ms),
            coef(self.s.decay_ms),
            coef(self.s.release_ms),
            coef(3.0),
        );
        let sustain = self.s.sustain;
        let q = 0.707 * 20f64.powf(self.s.resonance as f64);
        let unison = (self.s.unison as usize).clamp(1, MAX_UNISON);
        let spread = self.s.unison_amount;
        // Unison: detune up to ±25 cents and pans across, both by Amount.
        let mut uni_ratio = [1.0f64; MAX_UNISON];
        let mut uni_pan = [[1.0f32; 2]; MAX_UNISON];
        for u in 0..unison {
            let x = if unison == 1 {
                0.0
            } else {
                u as f32 / (unison - 1) as f32 * 2.0 - 1.0
            };
            uni_ratio[u] = 2f64.powf((x * spread * 25.0) as f64 / 1200.0);
            let pan = (x * spread + 1.0) * std::f32::consts::FRAC_PI_4;
            uni_pan[u] = [
                pan.cos() * std::f32::consts::SQRT_2,
                pan.sin() * std::f32::consts::SQRT_2,
            ];
        }
        let uni_gain = 1.0 / (unison as f32).sqrt();
        let osc = self.s.osc;
        let ratio: [f64; 2] = std::array::from_fn(|k| {
            2f64.powf((osc[k].transpose as f64 + osc[k].detune as f64 / 100.0) / 12.0)
        });
        let sub_div = if self.s.sub_octave == 0 { 0.5 } else { 0.25 };
        let nyquist = self.rate * 0.5;
        let mut next = 0;
        for (i, f) in buf.iter_mut().enumerate() {
            while next < midi.len() && midi[next].frame as usize <= i {
                let m = midi[next];
                self.event(&m);
                next += 1;
            }
            let volume = self.volume.tick();
            let cutoff = self.cutoff.tick();
            let pos = [self.position[0].tick(), self.position[1].tick()];
            let mut out = [0.0f32; 2];
            for v in self.voices.iter_mut() {
                if v.stage == Stage::Idle {
                    continue;
                }
                match v.stage {
                    Stage::Attack => {
                        v.env += (1.2 - v.env) * attack;
                        if v.env >= 1.0 {
                            v.env = 1.0;
                            v.stage = Stage::Decay;
                        }
                    }
                    Stage::Decay => {
                        v.env += (sustain - v.env) * decay;
                        if (v.env - sustain).abs() < 1e-4 {
                            v.stage = Stage::Sustain;
                        }
                    }
                    Stage::Sustain => v.env = sustain,
                    Stage::Release => {
                        v.env -= v.env * if v.fast { fast } else { release };
                        if v.env < 1e-4 {
                            v.stage = Stage::Idle;
                            continue;
                        }
                    }
                    Stage::Idle => {}
                }
                let hz = 440.0 * 2f64.powf((v.key as f64 - 69.0) / 12.0);
                let mut x = [0.0f32; 2];
                for k in 0..2 {
                    if !osc[k].on || osc[k].gain <= 0.0 {
                        continue;
                    }
                    let f0 = hz * ratio[k];
                    // The widest bandwidth that stays under Nyquist.
                    let top = (nyquist / f0.max(1.0)).max(1.0);
                    let level = ((1024.0 / top).log2().ceil().max(0.0) as usize).min(LEVELS - 1);
                    let t = self.tables[k];
                    for u in 0..unison {
                        let s = t.read(pos[k], level, v.phase[k][u]) * osc[k].gain * uni_gain;
                        x[0] += s * uni_pan[u][0];
                        x[1] += s * uni_pan[u][1];
                        let ph = &mut v.phase[k][u];
                        *ph += f0 * uni_ratio[u] / self.rate;
                        *ph -= ph.floor();
                    }
                }
                if self.s.sub_on {
                    let s = (v.sub * std::f64::consts::TAU).sin() as f32 * self.s.sub_gain;
                    x[0] += s;
                    x[1] += s;
                    v.sub += hz * sub_div / self.rate;
                    v.sub -= v.sub.floor();
                }
                if self.s.filter {
                    if v.count == 0 {
                        v.count = STRIDE;
                        let oct = self.s.env_cutoff * v.env;
                        let hz = ((cutoff + oct * std::f32::consts::LN_2).exp() as f64)
                            .clamp(20.0, self.rate * 0.45);
                        let c = match self.s.filter_type {
                            1 => SvfCoefs::highpass(self.rate, hz, q),
                            2 => SvfCoefs::bandpass(self.rate, hz, q),
                            _ => SvfCoefs::lowpass(self.rate, hz, q),
                        };
                        v.coefs = [c.a1, c.a2, c.a3, c.m0, c.m1, c.m2];
                    }
                    v.count -= 1;
                    let [a1, a2, a3, m0, m1, m2] = v.coefs;
                    for (ch, st) in v.svf.iter_mut().enumerate() {
                        let x0 = x[ch] as f64;
                        let v3 = x0 - st[1];
                        let v1 = a1 * st[0] + a2 * v3;
                        let v2 = st[1] + a2 * st[0] + a3 * v3;
                        st[0] = 2.0 * v1 - st[0];
                        st[1] = 2.0 * v2 - st[1];
                        x[ch] = (m0 * x0 + m1 * v1 + m2 * v2) as f32;
                    }
                }
                let g = v.env * v.gain;
                out[0] += x[0] * g;
                out[1] += x[1] * g;
            }
            f[0] += out[0] * volume;
            f[1] += out[1] * volume;
        }
    }

    /// Notes sounding now (not counting stolen ones fading out).
    pub fn sounding(&self) -> usize {
        self.voices
            .iter()
            .filter(|v| v.stage != Stage::Idle && !v.fast)
            .count()
    }
}

/// The table whose name best fits words from a Live set (a wavetable's
/// category or name), else `fallback`.
pub fn table_for(words: &str, fallback: usize) -> usize {
    let w = words.to_lowercase();
    let pick = |name: &str| TABLES.iter().position(|t| t.1 == name);
    let rules: &[(&[&str], &str)] = &[
        (&["saw"], "Saw"),
        (&["square", "pulse", "pwm"], "Square"),
        (&["triangle", "tri"], "Triangle"),
        (&["sine", "sin"], "Sine"),
        (&["vowel", "formant", "voice", "vox", "choir"], "Voice"),
        (&["fm"], "FM"),
        (&["distort", "drive", "fold"], "Distorted"),
        (&["noise", "granular", "grain"], "Granular"),
        (
            &["chip", "8bit", "8-bit", "retro", "nes", "gameboy"],
            "Chip",
        ),
        (&["bit", "crush"], "Bit Reduced"),
        (&["organ"], "Organ"),
        (&["piano", "keys", "rhodes", "ep"], "E-Piano"),
        (&["guitar"], "Electric Guitar"),
        (&["bass"], "Electric Bass"),
        (&["string", "violin", "cello"], "Violin"),
        (&["brass", "sax", "horn"], "Alto Sax"),
        (&["flute", "wind", "reed"], "Flute"),
        (&["pluck", "bell"], "Pluck"),
        (&["harmonic", "additive", "overtone"], "Overtones"),
        (&["complex", "collection"], "Hand Drawn"),
        (&["basic", "analog", "classic"], "Saw"),
    ];
    let words: Vec<&str> = w
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .filter(|s| !s.is_empty())
        .collect();
    for (keys, name) in rules {
        // Short keys match whole words only ("sin" not in "basics").
        let hit = keys.iter().any(|k| {
            words
                .iter()
                .any(|x| x == k || (k.len() > 3 && x.contains(k)))
        });
        if hit {
            if let Some(i) = pick(name) {
                return i;
            }
        }
    }
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(frame: u32, on: bool, key: u8) -> Midi {
        Midi {
            frame,
            data: [if on { 0x90 } else { 0x80 }, key, 100],
        }
    }

    #[test]
    fn tables_hold_every_wave() {
        let waves: usize = TABLES.iter().map(|t| t.3).sum();
        assert_eq!(AKWF.len(), waves * AKWF_LEN * 2);
        assert_eq!(NAMES.len(), TABLES.len());
        assert!(TABLES.len() <= 64);
    }

    #[test]
    fn saw_has_its_harmonics_and_no_dc() {
        let t = table(0);
        let wide = t.wave(0, 0);
        let narrow = t.wave(0, LEVELS - 1);
        let mean: f32 = wide.iter().sum::<f32>() / LEN as f32;
        assert!(mean.abs() < 1e-3, "no DC: {mean}");
        let peak = wide.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.3 && peak < 2.0, "{peak}");
        // The narrowest level is one sine.
        let crossings = narrow
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        assert_eq!(crossings, 1);
    }

    #[test]
    fn plays_and_releases() {
        let mut w = Wavetable::new(&WavetableSettings::default(), 48_000.0);
        let mut buf = vec![[0.0f32; 2]; 4800];
        w.play(&[note(0, true, 60)], &mut buf);
        let rms = (buf.iter().map(|f| f[0] * f[0]).sum::<f32>() / buf.len() as f32).sqrt();
        assert!(rms > 0.01, "sounds: {rms}");
        assert_eq!(w.sounding(), 1);
        // Released: gone within 2 s (a 120 ms release).
        let mut buf = vec![[0.0f32; 2]; 96_000];
        w.play(&[note(0, false, 60)], &mut buf);
        assert_eq!(w.sounding(), 0);
        assert!(buf[95_999][0].abs() < 1e-4);
    }

    #[test]
    fn high_notes_stay_band_limited() {
        // A saw at C8: every harmonic past the first few would alias; the
        // table plays near a sine there, so the level stays sane.
        let mut w = Wavetable::new(&WavetableSettings::default(), 48_000.0);
        let mut buf = vec![[0.0f32; 2]; 4800];
        w.play(&[note(0, true, 108)], &mut buf);
        assert!(buf.iter().all(|f| f[0].is_finite() && f[0].abs() < 4.0));
    }

    #[test]
    fn every_setting_reads_back() {
        let mut s = WavetableSettings::default();
        for (i, p) in s.clone().params().iter().enumerate() {
            let v = p.at_norm(0.7);
            s.set(i, v);
            assert!((s.params()[i].value - v).abs() < 1e-3, "{}", p.name);
        }
    }

    #[test]
    fn words_pick_tables() {
        let name = |i: usize| TABLES[i].1;
        assert_eq!(name(table_for("Basics Saw", 0)), "Saw");
        assert_eq!(name(table_for("Vowels", 0)), "Voice");
        assert_eq!(name(table_for("Retro 8Bit", 0)), "Chip");
        assert_eq!(name(table_for("Square Sync", 0)), "Square");
        assert_eq!(table_for("zzz", 7), 7);
    }
}

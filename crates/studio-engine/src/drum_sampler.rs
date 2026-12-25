//! A drum sampler in the shape of Live's Drum Sampler: one sample played
//! as a hit (at its own pitch whatever the key), with a start and length,
//! an attack-hold-decay envelope, a filter and one playback effect (Loop,
//! Pitch Env, Punch, 8-Bit, FM, Ring Mod, Sub Osc or Noise), each with two
//! knobs. Live's Stretch effect has no match here yet.
//!
//! The sample is shared (an `Arc`), voices are fixed, so nothing
//! allocates while it plays.

use std::path::PathBuf;
use std::sync::Arc;

use fundsp::svf::SvfCoefs;
use opendj_engine::sampler::Sample;
use opendj_plugin_host::shm::Midi;

use crate::devices::{from_db, Param, Unit};
use crate::simpler::hermite;

pub const EFFECTS: &[&str] = &[
    "Off",
    "Loop",
    "Pitch Env",
    "Punch",
    "8-Bit",
    "FM",
    "Ring Mod",
    "Sub Osc",
    "Noise",
];
pub const FILTERS: &[&str] = &["Low-pass", "High-pass", "Band-pass"];
pub const ENVELOPES: &[&str] = &["Trigger", "Gate"];
const VOICES: usize = 4;
const SLOTS: usize = VOICES * 2;
const STRIDE: usize = 16;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DrumSamplerSettings {
    pub path: Option<PathBuf>,
    #[serde(skip)]
    pub sample: Option<Arc<Sample>>,
    /// Shares of the sample.
    pub start: f32,
    pub length: f32,
    pub transpose: f32,
    /// Cents.
    pub detune: f32,
    pub gain_db: f32,
    pub attack_ms: f32,
    pub hold_ms: f32,
    pub decay_ms: f32,
    /// 0 Trigger (plays out its envelope), 1 Gate (decays at note-off).
    pub envelope: u8,
    pub filter: bool,
    /// See [`FILTERS`].
    pub filter_type: u8,
    pub cutoff: f32,
    /// 0..1.
    pub resonance: f32,
    /// See [`EFFECTS`]; its two knobs, 0..1.
    pub effect: u8,
    pub fx_a: f32,
    pub fx_b: f32,
    pub vel_volume: f32,
}

impl Default for DrumSamplerSettings {
    fn default() -> Self {
        DrumSamplerSettings {
            path: None,
            sample: None,
            start: 0.0,
            length: 1.0,
            transpose: 0.0,
            detune: 0.0,
            gain_db: 0.0,
            attack_ms: 0.1,
            hold_ms: 0.0,
            decay_ms: 1_000.0,
            envelope: 0,
            filter: false,
            filter_type: 0,
            cutoff: 20_000.0,
            resonance: 0.0,
            effect: 0,
            fx_a: 0.5,
            fx_b: 0.5,
            vel_volume: 0.5,
        }
    }
}

impl std::fmt::Debug for DrumSamplerSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("DrumSamplerSettings")
            .field("path", &self.path)
            .field("loaded", &self.sample.is_some())
            .field("effect", &self.effect)
            .finish_non_exhaustive()
    }
}

impl PartialEq for DrumSamplerSettings {
    fn eq(&self, o: &Self) -> bool {
        let same = match (&self.sample, &o.sample) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same && self.path == o.path
            && self
                .params()
                .iter()
                .map(|p| p.value)
                .eq(o.params().iter().map(|p| p.value))
    }
}

/// The names of an effect's two knobs.
pub fn effect_knobs(effect: u8) -> [&'static str; 2] {
    match effect {
        1 => ["Loop Length", "Loop Offset"],
        2 => ["Pitch Amount", "Pitch Decay"],
        3 => ["Punch", "Punch Release"],
        4 => ["Rate", "Crush Decay"],
        5 => ["FM Amount", "FM Freq"],
        6 => ["Ring Amount", "Ring Freq"],
        7 => ["Sub Amount", "Sub Freq"],
        8 => ["Noise Amount", "Noise Color"],
        _ => ["FX A", "FX B"],
    }
}

impl DrumSamplerSettings {
    pub fn summary(&self) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "No sample: drop one from the browser's Samples".into());
        match self.effect {
            0 => name,
            e => format!("{name} · {}", EFFECTS[(e as usize).min(EFFECTS.len() - 1)]),
        }
    }

    pub fn params(&self) -> Vec<Param> {
        let [a, b] = effect_knobs(self.effect);
        vec![
            Param::choice("Envelope", self.envelope as usize, ENVELOPES),
            Param::toggle("Filter", self.filter),
            Param::choice("Filter Type", self.filter_type as usize, FILTERS),
            Param::choice("Effect", self.effect as usize, EFFECTS),
            Param::knob("Start", self.start, 0.0, 1.0, Unit::Percent),
            Param::knob("Length", self.length, 0.0, 1.0, Unit::Percent),
            Param::knob("Transpose", self.transpose, -48.0, 48.0, Unit::Semitones).bipolar(),
            Param::knob("Detune", self.detune, -50.0, 50.0, Unit::Cents).bipolar(),
            Param::knob("Gain", self.gain_db, -36.0, 12.0, Unit::Db),
            Param::knob("Attack", self.attack_ms, 0.1, 2_000.0, Unit::Ms).log(),
            Param::knob("Hold", self.hold_ms, 0.0, 2_000.0, Unit::Ms),
            Param::knob("Decay", self.decay_ms, 5.0, 20_000.0, Unit::Ms).log(),
            Param::knob("Cutoff", self.cutoff, 30.0, 20_000.0, Unit::Hz).log(),
            Param::knob("Resonance", self.resonance, 0.0, 1.0, Unit::Percent),
            Param::knob(a, self.fx_a, 0.0, 1.0, Unit::Percent),
            Param::knob(b, self.fx_b, 0.0, 1.0, Unit::Percent),
            Param::knob("Vel > Vol", self.vel_volume, 0.0, 1.0, Unit::Percent),
        ]
    }

    pub fn knob_layout() -> (Vec<usize>, usize) {
        (vec![4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16], 5)
    }

    pub fn set(&mut self, i: usize, v: f32) {
        match i {
            0 => self.envelope = v.round().clamp(0.0, 1.0) as u8,
            1 => self.filter = v >= 0.5,
            2 => self.filter_type = v.round().clamp(0.0, 2.0) as u8,
            3 => self.effect = (v.round().max(0.0) as usize).min(EFFECTS.len() - 1) as u8,
            4 => self.start = v.clamp(0.0, 1.0),
            5 => self.length = v.clamp(0.0, 1.0),
            6 => self.transpose = v.round().clamp(-48.0, 48.0),
            7 => self.detune = v.clamp(-50.0, 50.0),
            8 => self.gain_db = v.clamp(-36.0, 12.0),
            9 => self.attack_ms = v.clamp(0.1, 2_000.0),
            10 => self.hold_ms = v.clamp(0.0, 2_000.0),
            11 => self.decay_ms = v.clamp(5.0, 20_000.0),
            12 => self.cutoff = v.clamp(30.0, 20_000.0),
            13 => self.resonance = v.clamp(0.0, 1.0),
            14 => self.fx_a = v.clamp(0.0, 1.0),
            15 => self.fx_b = v.clamp(0.0, 1.0),
            16 => self.vel_volume = v.clamp(0.0, 1.0),
            _ => {}
        }
    }
}

#[derive(Clone, Copy)]
struct Voice {
    on: bool,
    fast: bool,
    /// Gate: let go, decaying.
    released: bool,
    age: u64,
    t: u32,
    pos: f64,
    gain: f32,
    env: f32,
    /// The effect's own envelope (pitch, punch), 1 down to 0.
    fx_env: f32,
    phase: f64,
    /// 8-Bit: the held value and the frames to the next.
    held: [f32; 2],
    hold_left: f32,
    noise_lp: f32,
}

impl Voice {
    const IDLE: Voice = Voice {
        on: false,
        fast: false,
        released: false,
        age: 0,
        t: 0,
        pos: 0.0,
        gain: 0.0,
        env: 0.0,
        fx_env: 0.0,
        phase: 0.0,
        held: [0.0; 2],
        hold_left: 0.0,
        noise_lp: 0.0,
    };
}

pub struct DrumSampler {
    pub(crate) s: DrumSamplerSettings,
    rate: f64,
    voices: [Voice; SLOTS],
    hits: u64,
    seed: u32,
    svf: [[f64; 2]; 2],
    coefs: [f64; 6],
    count: usize,
}

impl DrumSampler {
    pub fn new(s: &DrumSamplerSettings, rate: f64) -> DrumSampler {
        DrumSampler {
            s: s.clone(),
            rate,
            voices: [Voice::IDLE; SLOTS],
            hits: 0,
            seed: 0x7a3c_51d9,
            svf: [[0.0; 2]; 2],
            coefs: [0.0; 6],
            count: 0,
        }
    }

    pub fn set(&mut self, i: usize, v: f32) {
        self.s.set(i, v);
    }

    #[inline]
    fn noise(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// Start and end, in frames.
    fn span(&self, len: usize) -> (f64, f64) {
        let len = len as f64;
        let start = (self.s.start as f64 * len).min(len);
        let end = (start + self.s.length as f64 * len).min(len);
        (start, end)
    }

    /// Loop: the slice that repeats (5..500 ms, the first knob) and
    /// where it sits (the second), in frames: (from, length).
    fn looped(&self, start: f64, end: f64) -> (f64, f64) {
        let len = ((5.0 + 495.0 * self.s.fx_a as f64) * 0.001 * self.rate)
            .min(end - start)
            .max(1.0);
        (
            start + self.s.fx_b as f64 * (end - start - len).max(0.0),
            len,
        )
    }

    fn hit(&mut self, velocity: f32) {
        let Some(sample) = &self.s.sample else { return };
        let (start, end) = self.span(sample.len());
        // Loop plays its slice from the hit on.
        let start = if self.s.effect == 1 {
            self.looped(start, end).0
        } else {
            start
        };
        let slot = match self.voices[..VOICES].iter().position(|v| !v.on) {
            Some(i) => i,
            None => {
                let i = (0..VOICES).min_by_key(|&i| self.voices[i].age).unwrap_or(0);
                if let Some(spare) = self.voices[VOICES..].iter().position(|v| !v.on) {
                    let mut old = self.voices[i];
                    old.fast = true;
                    self.voices[VOICES + spare] = old;
                }
                i
            }
        };
        self.hits += 1;
        let vel = 1.0 - self.s.vel_volume * (1.0 - velocity.clamp(0.0, 1.0));
        self.voices[slot] = Voice {
            on: true,
            age: self.hits,
            pos: start,
            gain: vel,
            fx_env: 1.0,
            ..Voice::IDLE
        };
    }

    fn event(&mut self, m: &Midi) {
        match (m.data[0] & 0xF0, m.data[2]) {
            (0x90, v) if v > 0 => self.hit(v as f32 / 127.0),
            (0x90, _) | (0x80, _) if self.s.envelope == 1 => {
                for v in self.voices.iter_mut().filter(|v| v.on) {
                    v.released = true;
                }
            }
            (0xB0, _) if matches!(m.data[1], 120 | 123) => {
                for v in self.voices.iter_mut().filter(|v| v.on) {
                    v.fast = true;
                }
            }
            _ => {}
        }
    }

    /// Plays the block's hits into `buf`, adding.
    pub fn play(&mut self, midi: &[Midi], buf: &mut [[f32; 2]]) {
        use std::f64::consts::TAU;
        // The settings for this block, without the path (cloning it would
        // allocate).
        let path = self.s.path.take();
        let s = self.s.clone();
        self.s.path = path;
        let rate = self.rate;
        let r32 = rate as f32;
        let attack = 1.0 / (s.attack_ms.max(0.1) * 0.001 * r32);
        let hold = s.hold_ms * 0.001 * r32;
        let fall = (-6.9 / (s.decay_ms.max(1.0) * 0.001 * r32)).exp();
        let fast = (-6.9 / (0.004 * r32)).exp();
        let step = 2f64.powf((s.transpose as f64 + s.detune as f64 / 100.0) / 12.0);
        let (a, b) = (s.fx_a, s.fx_b);
        // The effect's envelope: Pitch Env and Punch fall over 5..500 ms.
        let fx_fall = (-1.0 / ((5.0 + 495.0 * b) * 0.001 * r32)).exp();
        let fade = 0.002 * rate;
        let q = 0.5 + s.resonance as f64 * 12.0;
        let Some(sample) = s.sample.clone() else {
            return;
        };
        let (start, end) = self.span(sample.len());
        let looped = self.looped(start, end);
        let mut next = 0;
        for (i, f) in buf.iter_mut().enumerate() {
            while next < midi.len() && midi[next].frame as usize <= i {
                let m = midi[next];
                self.event(&m);
                next += 1;
            }
            let mut out = [0.0f32; 2];
            for k in 0..SLOTS {
                if !self.voices[k].on {
                    continue;
                }
                let noise = self.noise();
                let v = &mut self.voices[k];
                let t = v.t as f32;
                v.t = v.t.saturating_add(1);
                // Attack, hold, then the decay (Gate: on its release).
                if v.fast {
                    v.env *= fast;
                } else if t * attack < 1.0 {
                    v.env = t * attack;
                } else if t < 1.0 / attack + hold && !v.released {
                    v.env = 1.0;
                } else if s.envelope == 0 || v.released {
                    v.env *= fall;
                } else {
                    v.env = 1.0;
                }
                if v.env < 1e-4 && t > 1.0 / attack {
                    *v = Voice::IDLE;
                    continue;
                }
                let fx_env = v.fx_env;
                v.fx_env *= fx_fall;
                // How fast it reads: Pitch Env and FM bend it.
                let mut speed = step;
                match s.effect {
                    2 => speed *= 2f64.powf(((a - 0.5) * 2.0 * 48.0 * fx_env) as f64 / 12.0),
                    5 => {
                        let hz = 20.0 * 200f64.powf(b as f64);
                        v.phase = (v.phase + hz / rate).fract();
                        speed *= 1.0 + a as f64 * 0.9 * (v.phase * TAU).sin();
                    }
                    _ => {}
                }
                let left = (end - v.pos) / (fade * speed.abs().max(1e-3));
                let edge = if s.effect == 1 || left >= 1.0 {
                    1.0
                } else {
                    left.max(0.0) as f32
                };
                let mut x = hermite(&sample, v.pos);
                v.pos += speed;
                if s.effect == 1 {
                    let (from, len) = looped;
                    if v.pos >= from + len {
                        v.pos = from + (v.pos - from - len) % len;
                    }
                } else if v.pos >= end {
                    v.env = 0.0;
                    v.on = false;
                }
                match s.effect {
                    3 => {
                        let boost = 1.0 + 3.0 * a * fx_env;
                        x = [(x[0] * boost).tanh(), (x[1] * boost).tanh()];
                    }
                    4 => {
                        // 8-Bit: fewer samples a second (and fewer steps
                        // as the hit dies).
                        let hz = 500.0 * 40f32.powf(1.0 - a);
                        v.hold_left -= 1.0;
                        if v.hold_left <= 0.0 {
                            v.hold_left += r32 / hz;
                            let steps = 4.0 + 124.0 * (1.0 - b * (1.0 - v.env));
                            v.held = [
                                (x[0] * steps).round() / steps,
                                (x[1] * steps).round() / steps,
                            ];
                        }
                        x = v.held;
                    }
                    6 => {
                        let hz = 30.0 * 150f64.powf(b as f64);
                        v.phase = (v.phase + hz / rate).fract();
                        let m = (v.phase * TAU).sin() as f32;
                        x = [x[0] * (1.0 - a + a * m), x[1] * (1.0 - a + a * m)];
                    }
                    7 => {
                        let hz = 30.0 + 90.0 * b as f64;
                        v.phase = (v.phase + hz / rate).fract();
                        let sub = (v.phase * TAU).sin() as f32 * a * 0.7;
                        x = [x[0] + sub, x[1] + sub];
                    }
                    8 => {
                        // Noise, its color a one-pole low-pass.
                        let c = 0.02 + 0.98 * b;
                        v.noise_lp += (noise - v.noise_lp) * c;
                        let n = v.noise_lp * a * 0.5;
                        x = [x[0] + n, x[1] + n];
                    }
                    _ => {}
                }
                let g = v.env * v.gain * edge;
                out[0] += x[0] * g;
                out[1] += x[1] * g;
            }
            if s.filter {
                if self.count == 0 {
                    self.count = STRIDE;
                    let hz = (s.cutoff as f64).min(rate * 0.45);
                    let c = match s.filter_type {
                        1 => SvfCoefs::highpass(rate, hz, q),
                        2 => SvfCoefs::bandpass(rate, hz, q),
                        _ => SvfCoefs::lowpass(rate, hz, q),
                    };
                    self.coefs = [c.a1, c.a2, c.a3, c.m0, c.m1, c.m2];
                }
                self.count -= 1;
                let [a1, a2, a3, m0, m1, m2] = self.coefs;
                for (ch, st) in self.svf.iter_mut().enumerate() {
                    let x = out[ch] as f64;
                    let v3 = x - st[1];
                    let v1 = a1 * st[0] + a2 * v3;
                    let v2 = st[1] + a2 * st[0] + a3 * v3;
                    st[0] = 2.0 * v1 - st[0];
                    st[1] = 2.0 * v2 - st[1];
                    out[ch] = (m0 * x + m1 * v1 + m2 * v2) as f32;
                }
            }
            let gain = from_db(s.gain_db);
            f[0] += out[0] * gain;
            f[1] += out[1] * gain;
        }
    }

    pub fn sounding(&self) -> usize {
        self.voices.iter().filter(|v| v.on && !v.fast).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, seconds: f32) -> Arc<Sample> {
        let n = (seconds * 48_000.0) as usize;
        let audio = opendj_engine::track::Audio::from_frames(
            48_000,
            (0..n)
                .map(|i| {
                    let v = (i as f32 * freq * std::f32::consts::TAU / 48_000.0).sin() * 0.5;
                    [v, v]
                })
                .collect(),
        );
        Arc::new(Sample::from_audio(&audio, 48_000.0))
    }

    fn run(s: DrumSamplerSettings, frames: usize) -> Vec<[f32; 2]> {
        let s = DrumSamplerSettings {
            sample: Some(sine(440.0, 1.0)),
            vel_volume: 0.0,
            ..s
        };
        let mut d = DrumSampler::new(&s, 48_000.0);
        let mut buf = vec![[0.0f32; 2]; frames];
        d.play(&[Midi::note_on(0, 0, 36, 127)], &mut buf);
        buf
    }

    fn peak(b: &[[f32; 2]]) -> f32 {
        b.iter().fold(0.0, |m, f| m.max(f[0].abs()))
    }

    fn pitch(b: &[[f32; 2]]) -> f32 {
        let ups = b
            .windows(2)
            .filter(|w| w[0][0] <= 0.0 && w[1][0] > 0.0)
            .count();
        ups as f32 / (b.len() as f32 / 48_000.0)
    }

    #[test]
    fn plays_at_its_pitch_on_any_key_and_stops_at_its_length() {
        let b = run(DrumSamplerSettings::default(), 24_000);
        assert!((pitch(&b[1_000..]) - 440.0).abs() < 5.0);
        let b = run(
            DrumSamplerSettings {
                length: 0.25,
                ..Default::default()
            },
            24_000,
        );
        assert!(peak(&b[..10_000]) > 0.3);
        assert_eq!(peak(&b[12_100..]), 0.0);
    }

    #[test]
    fn transpose_and_decay() {
        let b = run(
            DrumSamplerSettings {
                transpose: 12.0,
                ..Default::default()
            },
            12_000,
        );
        assert!((pitch(&b[1_000..]) - 880.0).abs() < 10.0);
        let b = run(
            DrumSamplerSettings {
                decay_ms: 50.0,
                ..Default::default()
            },
            24_000,
        );
        assert!(peak(&b[..500]) > 0.3 && peak(&b[12_000..]) < 1e-3);
    }

    #[test]
    fn every_effect_changes_the_sound_and_stays_finite() {
        let plain = run(DrumSamplerSettings::default(), 12_000);
        for e in 1..EFFECTS.len() as u8 {
            let b = run(
                DrumSamplerSettings {
                    effect: e,
                    fx_a: 0.3,
                    fx_b: 0.3,
                    ..Default::default()
                },
                12_000,
            );
            assert!(
                b.iter().all(|f| f[0].is_finite() && f[0].abs() < 4.0),
                "{}",
                EFFECTS[e as usize]
            );
            let diff: f32 = b.iter().zip(&plain).map(|(x, y)| (x[0] - y[0]).abs()).sum();
            assert!(diff > 10.0, "{} did nothing: {diff}", EFFECTS[e as usize]);
        }
    }

    #[test]
    fn the_loop_keeps_it_going() {
        let b = run(
            DrumSamplerSettings {
                effect: 1,
                decay_ms: 20_000.0,
                ..Default::default()
            },
            96_000,
        );
        assert!(peak(&b[90_000..]) > 0.2);
    }

    #[test]
    fn every_setting_reads_back() {
        let s = DrumSamplerSettings {
            effect: 4,
            filter: true,
            filter_type: 2,
            ..Default::default()
        };
        let mut t = DrumSamplerSettings::default();
        for (i, p) in s.params().iter().enumerate() {
            t.set(i, p.value);
        }
        assert_eq!(t, s);
    }
}

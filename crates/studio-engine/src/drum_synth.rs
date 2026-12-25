//! Synthesized drums in the shape of Live's DS devices (DS Kick, Snare,
//! Clap, HH, Cymbal, Tom, FM, Clang, Sub): one small model per kind, all
//! with the same knobs (Tune, Decay, Tone, Snap, Drive, Env), for a Drum
//! Rack's pads. A drum plays at its own pitch whatever the key, to its
//! end (note-offs don't stop it); a new hit while one rings overlaps it,
//! up to [`VOICES`], the oldest fading out fast after that.
//!
//! Our own code: the models are textbook drum-machine sounds (a sine with
//! a falling pitch, noise through filters, six square waves for metal).

use fundsp::svf::SvfCoefs;
use opendj_plugin_host::shm::Midi;

use crate::devices::{from_db, Param, Unit};

pub const KINDS: &[&str] = &[
    "Kick", "Snare", "Clap", "Hi-Hat", "Cymbal", "Tom", "FM", "Clang", "Sub",
];
/// Hits that ring at once.
pub const VOICES: usize = 6;
const SLOTS: usize = VOICES * 2;
/// The 808's six square waves for metal (Hz at Tune 0).
const METAL: [f64; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DrumSynthSettings {
    /// See [`KINDS`].
    pub kind: u8,
    /// Semitones from the kind's own pitch.
    pub tune: f32,
    pub decay_ms: f32,
    /// Brightness: the noise filter, the overtones, 0..1.
    pub tone: f32,
    /// The attack's edge: click, noise or the clap's spread, 0..1.
    pub snap: f32,
    /// Saturation (FM: the modulation depth), 0..1.
    pub drive: f32,
    /// The pitch drop (Kick, Tom, Sub) or the ring (metal), 0..1.
    pub env: f32,
    pub volume_db: f32,
    /// How much quieter a soft hit is, 0..1.
    pub vel_volume: f32,
}

impl Default for DrumSynthSettings {
    fn default() -> Self {
        DrumSynthSettings::of(0)
    }
}

impl DrumSynthSettings {
    /// Each kind's starting sound.
    pub fn of(kind: u8) -> Self {
        let base = DrumSynthSettings {
            kind,
            tune: 0.0,
            decay_ms: 400.0,
            tone: 0.5,
            snap: 0.3,
            drive: 0.0,
            env: 0.5,
            volume_db: 0.0,
            vel_volume: 0.5,
        };
        match kind {
            0 => DrumSynthSettings {
                decay_ms: 500.0,
                tone: 0.6,
                snap: 0.2,
                drive: 0.15,
                env: 0.6,
                ..base
            },
            1 => DrumSynthSettings {
                decay_ms: 220.0,
                tone: 0.55,
                snap: 0.6,
                env: 0.2,
                ..base
            },
            2 => DrumSynthSettings {
                decay_ms: 300.0,
                tone: 0.45,
                snap: 0.5,
                ..base
            },
            3 => DrumSynthSettings {
                decay_ms: 90.0,
                tone: 0.6,
                snap: 0.3,
                env: 0.2,
                volume_db: -4.0,
                ..base
            },
            4 => DrumSynthSettings {
                decay_ms: 1_500.0,
                tone: 0.5,
                snap: 0.4,
                env: 0.5,
                volume_db: -6.0,
                ..base
            },
            5 => DrumSynthSettings {
                decay_ms: 450.0,
                tone: 0.4,
                snap: 0.15,
                env: 0.4,
                ..base
            },
            6 => DrumSynthSettings {
                decay_ms: 350.0,
                tone: 0.3,
                snap: 0.1,
                drive: 0.4,
                env: 0.5,
                ..base
            },
            7 => DrumSynthSettings {
                decay_ms: 500.0,
                tone: 0.5,
                snap: 0.2,
                env: 0.4,
                volume_db: -4.0,
                ..base
            },
            _ => DrumSynthSettings {
                kind: 8,
                decay_ms: 800.0,
                tone: 0.2,
                snap: 0.05,
                env: 0.2,
                ..base
            },
        }
    }

    pub fn summary(&self) -> String {
        let kind = KINDS[self.kind as usize % KINDS.len()];
        format!("{kind} · {:.0} ms", self.decay_ms)
    }

    pub fn params(&self) -> Vec<Param> {
        vec![
            Param::choice("Drum", self.kind as usize % KINDS.len(), KINDS),
            Param::knob("Tune", self.tune, -24.0, 24.0, Unit::Semitones).bipolar(),
            Param::knob("Decay", self.decay_ms, 10.0, 5_000.0, Unit::Ms).log(),
            Param::knob("Tone", self.tone, 0.0, 1.0, Unit::Percent),
            Param::knob("Snap", self.snap, 0.0, 1.0, Unit::Percent),
            Param::knob("Drive", self.drive, 0.0, 1.0, Unit::Percent),
            Param::knob("Env", self.env, 0.0, 1.0, Unit::Percent),
            Param::knob("Volume", self.volume_db, -36.0, 12.0, Unit::Db),
            Param::knob("Vel > Vol", self.vel_volume, 0.0, 1.0, Unit::Percent),
        ]
    }

    /// Changes one setting (see [`DrumSynthSettings::params`]).
    pub fn set(&mut self, i: usize, v: f32) {
        match i {
            0 => self.kind = (v.round().max(0.0) as usize).min(KINDS.len() - 1) as u8,
            1 => self.tune = v.clamp(-24.0, 24.0),
            2 => self.decay_ms = v.clamp(10.0, 5_000.0),
            3 => self.tone = v.clamp(0.0, 1.0),
            4 => self.snap = v.clamp(0.0, 1.0),
            5 => self.drive = v.clamp(0.0, 1.0),
            6 => self.env = v.clamp(0.0, 1.0),
            7 => self.volume_db = v.clamp(-36.0, 12.0),
            8 => self.vel_volume = v.clamp(0.0, 1.0),
            _ => {}
        }
    }

    /// A Max for Live DS device's settings, by its parameters' names and
    /// where each sits in its own range (0..1). Live's DS devices aren't
    /// documented, so the names are matched by word.
    pub fn from_ds(kind: u8, params: &[(String, f32)]) -> Self {
        let mut s = DrumSynthSettings::of(kind);
        for (name, share) in params {
            let n = name.to_ascii_lowercase();
            let share = share.clamp(0.0, 1.0);
            let has = |w: &[&str]| w.iter().any(|w| n.contains(w));
            if has(&["pitch", "tune", "freq"]) {
                s.tune = -24.0 + 48.0 * share;
            } else if has(&["decay", "tail", "length"]) {
                s.decay_ms = 10.0 * 500f32.powf(share);
            } else if has(&["tone", "color", "colour", "filter", "bright"]) {
                s.tone = share;
            } else if has(&["attack", "click", "snap", "sloppy", "noise", "transient"]) {
                s.snap = share;
            } else if has(&["drive", "dirt", "amount", "feedback", "fm"]) {
                s.drive = share;
            } else if has(&["env", "bend", "glide", "sweep", "spread", "stereo"]) {
                s.env = share;
            } else if has(&["volume", "gain", "level", "out"]) {
                s.volume_db = -36.0 + 48.0 * share;
            }
        }
        s
    }
}

#[derive(Clone, Copy)]
struct Voice {
    on: bool,
    /// Fading out fast after being stolen.
    fast: bool,
    age: u64,
    /// Frames since the hit.
    t: u32,
    gain: f32,
    amp: f32,
    /// The pitch drop and the click/noise burst, 1 down to 0.
    drop: f32,
    burst: f32,
    phase: [f64; 6],
    /// The noise filter and the tone's low-pass.
    svf: [f64; 2],
    coefs: [f64; 6],
    lp: f32,
}

impl Voice {
    const IDLE: Voice = Voice {
        on: false,
        fast: false,
        age: 0,
        t: 0,
        gain: 0.0,
        amp: 0.0,
        drop: 0.0,
        burst: 0.0,
        phase: [0.0; 6],
        svf: [0.0; 2],
        coefs: [0.0; 6],
        lp: 0.0,
    };
}

pub struct DrumSynth {
    pub(crate) s: DrumSynthSettings,
    rate: f64,
    voices: [Voice; SLOTS],
    hits: u64,
    seed: u32,
}

impl DrumSynth {
    pub fn new(s: &DrumSynthSettings, rate: f64) -> DrumSynth {
        DrumSynth {
            s: *s,
            rate,
            voices: [Voice::IDLE; SLOTS],
            hits: 0,
            seed: 0x1f12_3bb5,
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

    /// The kind's pitch at Tune 0.
    fn base_hz(kind: u8) -> f64 {
        [55.0, 185.0, 1_000.0, 1.0, 1.0, 110.0, 220.0, 330.0, 49.0][kind as usize % KINDS.len()]
    }

    fn hit(&mut self, velocity: f32) {
        let s = self.s;
        // A free voice, else the oldest fades out in a spare.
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
        let tone = s.tone as f64;
        // The noise's filter: where it sits by kind and Tone.
        let c = match s.kind {
            // Snare: high-passed noise.
            1 => SvfCoefs::highpass(self.rate, 1_000.0 * 8f64.powf(tone), 0.8),
            // Clap: a band of noise.
            2 => SvfCoefs::bandpass(self.rate, 700.0 * 5f64.powf(tone), 2.0),
            // Hats and cymbals: high-passed metal.
            3 => SvfCoefs::highpass(self.rate, 5_000.0 * 2.4f64.powf(tone), 0.9),
            4 => SvfCoefs::highpass(self.rate, 2_500.0 * 3f64.powf(tone), 0.7),
            // Clang: a ringing band.
            7 => SvfCoefs::bandpass(self.rate, 500.0 * 8f64.powf(tone), 3.0),
            _ => SvfCoefs::highpass(self.rate, 2_000.0, 0.7),
        };
        let vel = 1.0 - s.vel_volume * (1.0 - velocity.clamp(0.0, 1.0));
        self.voices[slot] = Voice {
            on: true,
            age: self.hits,
            gain: vel,
            amp: 0.0,
            drop: 1.0,
            burst: 1.0,
            coefs: [c.a1, c.a2, c.a3, c.m0, c.m1, c.m2],
            ..Voice::IDLE
        };
    }

    fn event(&mut self, m: &Midi) {
        match (m.data[0] & 0xF0, m.data[1], m.data[2]) {
            (0x90, _, v) if v > 0 => self.hit(v as f32 / 127.0),
            // All notes off, all sound off (a Drum Rack's choke): fade out.
            (0xB0, 120 | 123, _) => {
                for v in self.voices.iter_mut().filter(|v| v.on) {
                    v.fast = true;
                }
            }
            _ => {}
        }
    }

    /// Plays the block's hits (`midi`, at their frames) into `buf`,
    /// adding.
    pub fn play(&mut self, midi: &[Midi], buf: &mut [[f32; 2]]) {
        use std::f64::consts::TAU;
        let s = self.s;
        let rate = self.rate;
        let r32 = rate as f32;
        let kind = s.kind as usize % KINDS.len();
        // Down by 60 dB over Decay.
        let fall = (-6.9 / (s.decay_ms.max(1.0) * 0.001 * r32)).exp();
        let fast = (-6.9 / (0.004 * r32)).exp();
        // The pitch drop and the burst: short, set by the kind.
        let drop_ms = match kind {
            0 => 25.0 + 40.0 * s.env,
            5 => 60.0 + 120.0 * s.env,
            8 => 30.0 + 150.0 * s.env,
            _ => 20.0,
        };
        let drop = (-1.0 / (drop_ms * 0.001 * r32)).exp();
        let burst = (-1.0 / (0.004 * r32)).exp();
        // Attack: 1 ms (the Sub's grows with Snap).
        let attack_ms = if kind == 8 { 1.0 + 80.0 * s.snap } else { 1.0 };
        let rise = 1.0 / (attack_ms * 0.001 * r32);
        let hz = Self::base_hz(s.kind) * 2f64.powf(s.tune as f64 / 12.0);
        let drive = 1.0 + 12.0 * s.drive;
        let norm = 1.0 / drive.tanh();
        // The tone's low-pass on the bodies (one pole).
        let lp = 1.0 - (-TAU as f32 * 150.0 * 100f32.powf(s.tone) / r32).exp();
        let volume = from_db(s.volume_db) * 0.5;
        let nyquist = rate * 0.45;
        let mut next = 0;
        for (i, f) in buf.iter_mut().enumerate() {
            while next < midi.len() && midi[next].frame as usize <= i {
                let m = midi[next];
                self.event(&m);
                next += 1;
            }
            let mut out = 0.0f32;
            for k in 0..SLOTS {
                if !self.voices[k].on {
                    continue;
                }
                let noise = self.noise();
                let v = &mut self.voices[k];
                // The amplitude: up over the attack, then falling.
                if v.fast {
                    v.amp *= fast;
                } else if v.t as f32 * rise < 1.0 {
                    v.amp = (v.t as f32 * rise).min(1.0) * fall.powi(v.t as i32).max(0.0);
                } else {
                    v.amp = if v.amp > 0.0 { v.amp * fall } else { fall };
                }
                if v.amp < 1e-4 && v.t > 64 {
                    *v = Voice::IDLE;
                    continue;
                }
                let d = v.drop;
                let b = v.burst;
                v.drop *= drop;
                v.burst *= burst;
                let secs = v.t as f32 / r32;
                v.t = v.t.saturating_add(1);
                let mut osc = |n: usize, f: f64| {
                    let p = v.phase[n];
                    v.phase[n] = (p + f.min(nyquist) / rate).fract();
                    p
                };
                let y = match kind {
                    // Kick: a sine whose pitch falls, and a click.
                    0 => {
                        let f = hz * (1.0 + 7.0 * (s.env as f64) * d as f64);
                        (osc(0, f) * TAU).sin() as f32 + noise * b * s.snap * 0.6
                    }
                    // Snare: two body tones and filtered noise.
                    1 => {
                        let f = hz * (1.0 + 0.5 * s.env as f64 * d as f64);
                        let body =
                            0.6 * (osc(0, f) * TAU).sin() + 0.4 * (osc(1, f * 1.65) * TAU).sin();
                        let n = svf(&mut v.svf, &v.coefs, noise as f64) as f32;
                        body as f32 * (1.0 - s.snap) * d.sqrt() + n * (0.3 + 0.9 * s.snap)
                    }
                    // Clap: a few quick bursts of noise, then its tail.
                    2 => {
                        let gap = 0.006 + 0.01 * s.snap;
                        let bursts = (secs / gap) as u32;
                        let e = if bursts < 3 {
                            (-(secs - bursts as f32 * gap) / 0.002).exp()
                        } else {
                            0.6
                        };
                        svf(&mut v.svf, &v.coefs, noise as f64) as f32 * e * 2.0
                    }
                    // Hats and cymbals: six square waves (and noise),
                    // high-passed.
                    3 | 4 => {
                        let mut m = 0.0;
                        for (n, base) in METAL.iter().enumerate() {
                            let p = osc(
                                n,
                                base * 2f64.powf(s.tune as f64 / 12.0) * (1.0 + 0.5 * s.env as f64),
                            );
                            m += if p < 0.5 { 1.0 } else { -1.0 };
                        }
                        let x = m / 6.0 * (1.0 - 0.6 * s.snap as f64) + (noise * s.snap) as f64;
                        svf(&mut v.svf, &v.coefs, x) as f32 * 1.6
                    }
                    // Tom: a sine bending down, a little noise on the hit.
                    5 => {
                        let f = hz * (1.0 + 1.5 * s.env as f64 * d as f64);
                        (osc(0, f) * TAU).sin() as f32 + noise * b * s.snap * 0.4
                    }
                    // FM: a sine bent by another, the depth falling.
                    6 => {
                        let ratio = 0.5 + 7.5 * s.tone as f64;
                        let m = (osc(1, hz * ratio) * TAU).sin();
                        let depth =
                            6.0 * s.drive as f64 * (s.env as f64 * d as f64 + (1.0 - s.env as f64));
                        let p = osc(0, hz);
                        ((p * TAU + depth * m).sin() + (noise * b * s.snap) as f64) as f32
                    }
                    // Clang: two squares ring-modulated, through a band.
                    7 => {
                        let a = if osc(0, hz) < 0.5 { 1.0 } else { -1.0 };
                        let c = if osc(1, hz * (1.47 + 0.5 * s.env as f64)) < 0.5 {
                            1.0
                        } else {
                            -1.0
                        };
                        let x = a * c + (noise * s.snap) as f64;
                        svf(&mut v.svf, &v.coefs, x) as f32 * 1.5
                    }
                    // Sub: a sine gliding down into its pitch, a little
                    // second harmonic with Tone.
                    _ => {
                        let f = hz * 2f64.powf(s.env as f64 * d as f64);
                        let p = osc(0, f);
                        ((p * TAU).sin() + 0.3 * s.tone as f64 * (2.0 * p * TAU).sin()) as f32
                    }
                };
                let y = (y * drive).tanh() * norm;
                // The bodies darken with less Tone.
                let y = if matches!(kind, 0 | 5 | 6 | 8) {
                    v.lp += (y - v.lp) * lp;
                    v.lp
                } else {
                    y
                };
                out += y * v.amp * v.gain;
            }
            let y = out * volume;
            f[0] += y;
            f[1] += y;
        }
    }

    /// Hits ringing now (not counting stolen ones fading out).
    pub fn sounding(&self) -> usize {
        self.voices.iter().filter(|v| v.on && !v.fast).count()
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

    fn hit(kind: u8, frames: usize) -> Vec<[f32; 2]> {
        let mut d = DrumSynth::new(&DrumSynthSettings::of(kind), 48_000.0);
        let mut buf = vec![[0.0f32; 2]; frames];
        d.play(&[Midi::note_on(0, 0, 36, 127)], &mut buf);
        buf
    }

    fn peak(b: &[[f32; 2]]) -> f32 {
        b.iter().fold(0.0, |m, f| m.max(f[0].abs()))
    }

    /// Zero crossings a second, for a rough pitch or brightness.
    fn crossings(b: &[[f32; 2]]) -> f32 {
        let n = b
            .windows(2)
            .filter(|w| (w[0][0] <= 0.0) != (w[1][0] <= 0.0))
            .count();
        n as f32 / (b.len() as f32 / 48_000.0)
    }

    #[test]
    fn every_kind_sounds_then_dies_away() {
        for k in 0..KINDS.len() as u8 {
            let b = hit(k, 48_000 * 6);
            let p = peak(&b);
            assert!(p > 0.05 && p < 1.0, "{}: {p}", KINDS[k as usize]);
            assert!(b.iter().all(|f| f[0].is_finite()));
            assert_eq!(peak(&b[48_000 * 5..]), 0.0, "{} rang on", KINDS[k as usize]);
        }
    }

    #[test]
    fn the_kick_is_low_and_the_hat_is_bright() {
        let kick = hit(0, 9_600);
        let hat = hit(3, 9_600);
        // Past the pitch drop the kick sits near 55 Hz.
        let low = crossings(&kick[4_800..]) / 2.0;
        assert!((40.0..80.0).contains(&low), "kick {low}");
        assert!(
            crossings(&hat[..2_400]) > 5_000.0,
            "hat {}",
            crossings(&hat[..2_400])
        );
    }

    #[test]
    fn tune_raises_the_pitch_and_decay_lengthens() {
        let at = |s: DrumSynthSettings, from: usize, to: usize| {
            let mut d = DrumSynth::new(&s, 48_000.0);
            let mut buf = vec![[0.0f32; 2]; 48_000];
            d.play(&[Midi::note_on(0, 0, 36, 127)], &mut buf);
            (crossings(&buf[from..to]), peak(&buf[24_000..]))
        };
        let kick = DrumSynthSettings::of(0);
        let (low, _) = at(kick, 4_800, 9_600);
        let (high, _) = at(DrumSynthSettings { tune: 12.0, ..kick }, 4_800, 9_600);
        assert!(high > low * 1.7, "{low} {high}");
        let (_, short) = at(
            DrumSynthSettings {
                decay_ms: 100.0,
                ..kick
            },
            0,
            10,
        );
        let (_, long) = at(
            DrumSynthSettings {
                decay_ms: 3_000.0,
                ..kick
            },
            0,
            10,
        );
        assert!(short < 1e-3 && long > 0.05, "{short} {long}");
    }

    #[test]
    fn hits_overlap_and_the_oldest_fades() {
        let mut d = DrumSynth::new(&DrumSynthSettings::of(4), 48_000.0);
        let hits: Vec<Midi> = (0..8).map(|i| Midi::note_on(i * 10, 0, 49, 100)).collect();
        let mut buf = vec![[0.0f32; 2]; 128];
        d.play(&hits, &mut buf);
        assert_eq!(d.sounding(), VOICES);
        // A choke fades everything.
        let mut buf = vec![[0.0f32; 2]; 4_800];
        d.play(
            &[Midi {
                frame: 0,
                data: [0xB0, 120, 0],
            }],
            &mut buf,
        );
        assert_eq!(d.sounding(), 0);
    }

    #[test]
    fn every_setting_reads_back() {
        for k in 0..KINDS.len() as u8 {
            let s = DrumSynthSettings::of(k);
            let mut t = DrumSynthSettings::of((k + 1) % KINDS.len() as u8);
            for (i, p) in s.params().iter().enumerate() {
                t.set(i, p.value);
            }
            assert_eq!(t, s);
        }
    }

    #[test]
    fn ds_parameters_land_by_name() {
        let s = DrumSynthSettings::from_ds(
            0,
            &[
                ("Pitch".into(), 0.75),
                ("Decay".into(), 0.0),
                ("Click".into(), 1.0),
                ("Drive".into(), 0.5),
                ("Env".into(), 0.25),
            ],
        );
        assert_eq!(
            (s.tune, s.decay_ms, s.snap, s.drive, s.env),
            (12.0, 10.0, 1.0, 0.5, 0.25)
        );
    }
}

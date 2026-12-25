//! FM: openDJ FM, the instrument decks play, as a studio device (the
//! studio's answer to Live's Operator). Six operators in the DX7's 32
//! algorithms, the 96 factory sounds and the eight macros openDJ shows
//! (see [`opendj_plugin_host::fm`]). It is openDJ's own code, so it runs
//! in the engine rather than in a plug-in helper.
//!
//! A Live set's Operator opens on it: [`from_operator`] turns Operator's
//! four oscillators, envelopes and algorithm into a DX7 sound, as close as
//! six sine operators get.

use std::sync::OnceLock;

use opendj_plugin_host::fm::{self, Synth, Voice, MACROS};
use opendj_plugin_host::shm::Midi;

use crate::devices::{Param, Unit};

/// The factory sound new FM devices play (E.PIANO 1).
const FIRST: usize = 32;

/// The preset picker's names: the set's own sound, then the factory's.
fn preset_names() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        std::iter::once("Set's sound")
            .chain(
                fm::presets()
                    .into_iter()
                    .map(|(n, _)| &*Box::leak(n.into_boxed_str())),
            )
            .collect()
    })
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FmSettings {
    /// 0 the set's own sound (`own`), else factory sound `preset - 1`.
    pub preset: usize,
    /// A packed DX7 voice (128 bytes): from a Live Operator or a .syx.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<u8>,
    /// The macros, 0..1, in [`MACROS`] order.
    pub macros: [f32; 8],
}

impl Default for FmSettings {
    fn default() -> Self {
        FmSettings {
            preset: FIRST + 1,
            own: Vec::new(),
            macros: MACROS.map(|(_, d)| d),
        }
    }
}

impl FmSettings {
    /// Playing a sound of its own (an Operator's, turned into FM).
    pub fn own(voice: Voice) -> Self {
        FmSettings {
            preset: 0,
            own: voice.to_vec(),
            ..Default::default()
        }
    }

    /// The voice it plays. Never allocates.
    pub fn voice(&self) -> Voice {
        let own = (self.preset == 0)
            .then(|| self.own.as_slice().try_into().ok())
            .flatten();
        own.or_else(|| fm::factory_voice(self.preset.max(1) - 1))
            .or_else(|| fm::factory_voice(FIRST))
            .unwrap_or([0; 128])
    }

    pub fn summary(&self) -> String {
        fm::voice_name(&self.voice())
    }

    pub fn params(&self) -> Vec<Param> {
        let names = preset_names();
        let mut out = vec![Param::choice(
            "Sound",
            self.preset.min(names.len() - 1),
            names,
        )];
        for ((name, _), v) in MACROS.iter().zip(self.macros) {
            out.push(Param::knob(*name, v, 0.0, 1.0, Unit::Percent));
        }
        out
    }

    /// Never allocates, so the audio thread runs it too.
    pub fn set(&mut self, i: usize, v: f32) {
        match i {
            0 => self.preset = (v.round().max(0.0) as usize).min(preset_names().len() - 1),
            k if k <= MACROS.len() => self.macros[k - 1] = v.clamp(0.0, 1.0),
            _ => {}
        }
    }
}

/// The device as the audio thread runs it.
pub struct Fm {
    s: FmSettings,
    synth: Box<Synth>,
    l: Vec<f32>,
    r: Vec<f32>,
}

impl Fm {
    pub fn new(s: &FmSettings, rate: f64) -> Fm {
        Fm {
            s: s.clone(),
            synth: Box::new(Synth::standalone(rate as f32, &s.voice())),
            l: vec![0.0; crate::engine::MAX_BLOCK],
            r: vec![0.0; crate::engine::MAX_BLOCK],
        }
    }

    pub fn set(&mut self, i: usize, v: f32) {
        let before = self.s.preset;
        self.s.set(i, v);
        if self.s.preset != before {
            self.synth.set_voice(&self.s.voice());
        }
    }

    /// Plays the block's notes into `buf` (up to the engine's
    /// `MAX_BLOCK` frames), replacing what was there.
    pub fn play(&mut self, midi: &[Midi], buf: &mut [[f32; 2]]) {
        let n = buf.len().min(self.l.len());
        let (l, r) = (&mut self.l[..n], &mut self.r[..n]);
        self.synth.play(midi, &self.s.macros, l, r);
        for (f, (l, r)) in buf.iter_mut().zip(l.iter().zip(r.iter())) {
            *f = [*l, *r];
        }
        buf[n..].fill([0.0; 2]);
    }
}

/// One of Operator's oscillators, in Live's units.
#[derive(Clone, Debug, PartialEq)]
pub struct OperatorOsc {
    pub on: bool,
    /// Linear, 0..1.
    pub volume: f32,
    /// Frequency ratio: 0 is 0.5, else the harmonic.
    pub coarse: f32,
    /// Thousandths above the ratio.
    pub fine: f32,
    /// Fixed frequency, Hz, when on.
    pub fixed: Option<f32>,
    /// Feedback, 0..100.
    pub feedback: f32,
    /// Velocity's effect on its level, -100..100.
    pub vel_scale: f32,
    /// Envelope: start level, attack ms, peak, decay ms, sustain, release
    /// ms, end level (levels linear).
    pub env: [f32; 7],
}

impl Default for OperatorOsc {
    fn default() -> Self {
        OperatorOsc {
            on: false,
            volume: 1.0,
            coarse: 1.0,
            fine: 0.0,
            fixed: None,
            feedback: 0.0,
            vel_scale: 50.0,
            env: [0.0, 0.1, 1.0, 400.0, 1.0, 50.0, 0.0],
        }
    }
}

/// Operator's eleven algorithms, as (modulator, modulated) links between
/// its oscillators A..D (0..3) and the ones heard, from the most
/// modulation to none. Drawn from Live's algorithm pictures; checking each
/// against Live by ear is still to do.
/// Links (modulator, modulated) and the oscillators heard.
type Algorithm = (&'static [(u8, u8)], &'static [u8]);

const OPERATOR_ALGORITHMS: [Algorithm; 11] = [
    // D > C > B > A.
    (&[(3, 2), (2, 1), (1, 0)], &[0]),
    // C and D > B > A.
    (&[(3, 1), (2, 1), (1, 0)], &[0]),
    // D > C > A, and B > A.
    (&[(3, 2), (2, 0), (1, 0)], &[0]),
    // B, C and D > A.
    (&[(3, 0), (2, 0), (1, 0)], &[0]),
    // D > C > B, with A heard too.
    (&[(3, 2), (2, 1)], &[0, 1]),
    // Two pairs: D > C, B > A.
    (&[(3, 2), (1, 0)], &[0, 2]),
    // D > A, B and C.
    (&[(3, 2), (3, 1), (3, 0)], &[0, 1, 2]),
    // C and D > B, with A heard too.
    (&[(3, 1), (2, 1)], &[0, 1]),
    // D > B and C, with A heard too.
    (&[(3, 2), (3, 1)], &[0, 1, 2]),
    // D > C, with A and B heard too.
    (&[(3, 2)], &[0, 1, 2]),
    // All four heard.
    (&[], &[0, 1, 2, 3]),
];

/// Where Operator's oscillators sit among the DX7's six operators (1..6)
/// for its algorithm `n`, and the DX7 algorithm (1..32) that wires them
/// the same way. `feedback` prefers the algorithm whose feedback loop is
/// on that oscillator.
fn placement(n: usize, feedback: Option<u8>) -> ([u8; 4], usize) {
    let (links, carriers) = OPERATOR_ALGORITHMS[n.min(OPERATOR_ALGORITHMS.len() - 1)];
    let mut best: Option<([u8; 4], usize, u32)> = None;
    for alg in 1..=32 {
        let w = fm::wiring(alg);
        for a in 1..=6u8 {
            for b in (1..=6u8).filter(|&b| b != a) {
                for c in (1..=6u8).filter(|&c| c != a && c != b) {
                    for d in (1..=6u8).filter(|&d| d != a && d != b && d != c) {
                        let at = [a, b, c, d];
                        let of = |op: u8| at.iter().position(|&o| o == op).map(|i| i as u8);
                        // The links between used operators, as Operator's.
                        let mut ours: Vec<(u8, u8)> = w
                            .links
                            .iter()
                            .filter_map(|&(f, t)| Some((of(f)?, of(t)?)))
                            .collect();
                        ours.sort_unstable();
                        let mut want = links.to_vec();
                        want.sort_unstable();
                        if ours != want {
                            continue;
                        }
                        let heard: Vec<u8> = {
                            let mut h: Vec<u8> = w.carriers.iter().filter_map(|&c| of(c)).collect();
                            h.sort_unstable();
                            h
                        };
                        if heard != carriers {
                            continue;
                        }
                        // An unused operator between two used ones would
                        // cut the chain (it plays at level 0).
                        let unused = |op: u8| of(op).is_none();
                        let cut = w.links.iter().any(|&(f, t)| {
                            unused(f) != unused(t)
                                && w.links.iter().any(|&(f2, t2)| {
                                    (unused(t) && f2 == t && !unused(t2))
                                        || (unused(f) && t2 == f && !unused(f2))
                                })
                        });
                        if cut {
                            continue;
                        }
                        // Prefer the feedback loop on the oscillator that
                        // has it, and otherwise on an unused operator.
                        let (fb_from, fb_to) = w.feedback;
                        let score = match feedback {
                            Some(f) if fb_from == fb_to && of(fb_from) == Some(f) => 0,
                            None if unused(fb_from) && unused(fb_to) => 0,
                            _ => 1,
                        };
                        if best.as_ref().is_none_or(|b| score < b.2) {
                            best = Some((at, alg, score));
                        }
                    }
                }
            }
        }
    }
    best.map_or(([1, 2, 3, 4], 1), |(at, alg, _)| (at, alg))
}

/// The DX7 output level (0..99) for a linear level: 99 is full, each step
/// about 0.75 dB down.
fn dx_level(x: f32) -> u8 {
    (99.0 + 20.0 * x.max(1e-6).log10() / 0.75)
        .round()
        .clamp(0.0, 99.0) as u8
}

/// The DX7 envelope rate (0..99) that takes about `ms` to move: 99 is
/// about a millisecond, 0 about 40 seconds.
fn dx_rate(ms: f32) -> u8 {
    let r = 99.0 * (40_000.0 / ms.max(1.0)).ln() / 40_000f32.ln();
    r.round().clamp(0.0, 99.0) as u8
}

/// A DX7 sound from an Operator patch: its four oscillators on four of the
/// six operators (the other two silent), in the DX7 algorithm wired like
/// Operator's `algorithm` (0..10). Operator's other waveforms, filter and
/// LFO aren't carried over: the DX7 is sine operators only.
pub fn from_operator(
    oscs: &[OperatorOsc; 4],
    algorithm: usize,
    transpose: i32,
    name: &str,
) -> Voice {
    let fb = oscs
        .iter()
        .enumerate()
        .filter(|(_, o)| o.on && o.feedback > 0.0)
        .max_by(|a, b| a.1.feedback.total_cmp(&b.1.feedback));
    let (at, alg) = placement(algorithm, fb.map(|(i, _)| i as u8));
    let mut v: Voice = [0; 128];
    for op in 1..=6u8 {
        // Operators are stored 6 first, 17 bytes each.
        let d = &mut v[(6 - op as usize) * 17..][..17];
        let Some(i) = at.iter().position(|&o| o == op) else {
            // Unused: silent, with a flat envelope.
            d[..4].fill(99);
            d[12] = 7 << 3;
            d[15] = 1 << 1;
            continue;
        };
        let o = &oscs[i];
        let [start, attack, peak, decay, sustain, release, end] = o.env;
        let _ = start;
        d[0] = dx_rate(attack);
        d[1] = dx_rate(decay);
        d[2] = 99;
        d[3] = dx_rate(release);
        d[4] = dx_level(peak);
        d[5] = dx_level(sustain);
        d[6] = dx_level(sustain);
        d[7] = dx_level(end);
        // No keyboard level scaling; detune centred.
        d[12] = 7 << 3;
        let sens = (o.vel_scale.max(0.0) / 100.0 * 7.0).round() as u8;
        d[13] = sens.min(7) << 2;
        d[14] = if o.on { dx_level(o.volume) } else { 0 };
        match o.fixed {
            Some(hz) => {
                // Fixed: 10^coarse Hz times up to almost 10.
                let l = hz.clamp(1.0, 9772.0).log10();
                let coarse = (l.floor() as u8).min(3);
                d[15] = 1 | (coarse << 1);
                d[16] = ((l - coarse as f32) * 100.0).round().clamp(0.0, 99.0) as u8;
            }
            None => {
                let coarse = o.coarse.round().clamp(0.0, 31.0) as u8;
                d[15] = coarse << 1;
                d[16] = (o.fine / 10.0).round().clamp(0.0, 99.0) as u8;
            }
        }
    }
    // A flat pitch envelope.
    v[102..106].fill(99);
    v[106..110].fill(50);
    v[110] = (alg - 1) as u8;
    let feedback = fb.map_or(0, |(_, o)| (o.feedback / 100.0 * 7.0).round() as u8);
    v[111] = feedback.min(7) | (1 << 3);
    // The LFO: moderate speed, no depth.
    v[112] = 35;
    v[116] = 1;
    v[117] = (24 + transpose).clamp(0, 48) as u8;
    let mut label = [b' '; 10];
    for (b, c) in label
        .iter_mut()
        .zip(name.bytes().filter(|c| c.is_ascii_graphic() || *c == b' '))
    {
        *b = c;
    }
    v[118..128].copy_from_slice(&label);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(frame: u32, on: bool) -> Midi {
        if on {
            Midi::note_on(frame, 0, 60, 100)
        } else {
            Midi {
                frame,
                data: [0x80, 60, 0],
            }
        }
    }

    fn loud(buf: &[[f32; 2]]) -> f32 {
        buf.iter().fold(0.0, |m, f| m.max(f[0].abs()))
    }

    #[test]
    fn it_plays_a_factory_sound_and_switches_presets() {
        let s = FmSettings::default();
        assert_eq!(s.params()[0].text(), s.summary());
        let mut d = Fm::new(&s, 48_000.0);
        let mut buf = vec![[0.0f32; 2]; 4_800];
        d.play(&[note(0, true)], &mut buf);
        assert!(loud(&buf) > 0.01);
        d.set(0, 1.0);
        assert_eq!(d.s.preset, 1);
        assert_ne!(d.s.summary(), s.summary());
    }

    #[test]
    fn operator_stacks_find_their_dx7_wiring() {
        for (n, (links, _)) in OPERATOR_ALGORITHMS.iter().enumerate() {
            let (at, alg) = placement(n, None);
            let w = fm::wiring(alg);
            let of = |op: u8| at.iter().position(|&o| o == op).map(|i| i as u8);
            let mut ours: Vec<(u8, u8)> = w
                .links
                .iter()
                .filter_map(|&(f, t)| Some((of(f)?, of(t)?)))
                .collect();
            ours.sort_unstable();
            let mut want = links.to_vec();
            want.sort_unstable();
            assert_eq!(ours, want, "algorithm {n}");
        }
    }

    #[test]
    fn an_operator_sine_plays_on_fm() {
        let mut oscs: [OperatorOsc; 4] = Default::default();
        oscs[0].on = true;
        oscs[0].env = [0.0, 1.0, 1.0, 400.0, 1.0, 50.0, 0.0];
        let v = from_operator(&oscs, 0, 0, "Sine");
        assert_eq!(fm::voice_name(&v), "Sine");
        let mut d = Fm::new(&FmSettings::own(v), 48_000.0);
        let mut buf = vec![[0.0f32; 2]; 4_000];
        d.play(&[note(0, true)], &mut buf);
        d.play(&[], &mut buf);
        assert!(loud(&buf) > 0.01);
        // A single sine: no harmonics, so it rarely changes direction.
        let turns = buf
            .windows(3)
            .filter(|w| (w[1][0] - w[0][0]) * (w[2][0] - w[1][0]) < 0.0)
            .count();
        // Middle C over 0.1 s: about 26 cycles, two turns each.
        assert!(turns < 70, "{turns}");
    }
}

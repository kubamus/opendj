//! Neural key detection: KeyNet, the convolutional network of Korzeniowski
//! and Widmer ("Genre-Agnostic Key Classification with Convolutional Neural
//! Networks", ISMIR 2018), with the weights openkeyscan-analyzer trained on
//! the GiantSteps MTG key set (MIT licence; see `models/README.md`).
//!
//! The network reads a constant-Q spectrogram as librosa makes it: 105 bins,
//! two per semitone from 65 Hz, five frames a second, as log(1 + magnitude).
//! [`crate::cqt`] makes it; that gives the same keys as librosa.

use std::sync::OnceLock;

use crate::cnn::{max_pool, Conv, Planes};
use crate::cqt::{Cqt, Layout};
use crate::key::Key;
use crate::track::KeyTimeline;

/// Constant-Q bins per frame.
pub const BINS: usize = 105;
const BINS_PER_OCTAVE: f64 = 24.0;
const FMIN: f64 = 65.0;
/// Seconds between frames: librosa's hop of 8820 samples at 44.1 kHz.
const FRAME_SECONDS: f64 = 0.2;
/// The network halves the spectrogram's length three times.
const MIN_FRAMES: usize = 8;

/// The weights, as `scripts/export-keynet.py` writes them.
static WEIGHTS: &[u8] = include_bytes!("../models/keynet.bin");

/// What the network was trained on: librosa's CQT of 105 bins, two per
/// semitone from 65 Hz, five frames a second, at 44.1 kHz.
const LAYOUT: Layout = Layout {
    fmin: FMIN,
    bins_per_octave: BINS_PER_OCTAVE,
    hop_seconds: FRAME_SECONDS,
    trained_rate: 44_100.0,
};

/// Builds the constant-Q spectrogram as audio arrives.
pub struct Spectrogram(Cqt<BINS>);

impl Spectrogram {
    pub fn new(sample_rate: f64) -> Self {
        Spectrogram(Cqt::new(LAYOUT, sample_rate))
    }

    /// Takes the next mono sample.
    #[inline]
    pub fn push(&mut self, x: f32) {
        self.0.push(x);
    }

    /// The frames of everything pushed less the last two, which openkeyscan
    /// leaves out.
    fn finish(self) -> Vec<[f32; BINS]> {
        let mut frames = self.0.finish();
        let keep = frames.len().saturating_sub(2);
        frames.truncate(keep);
        frames
    }

    /// The key of everything pushed, or None for very short audio.
    pub fn key(self) -> Option<Key> {
        self.scores().map(|s| class_key(best(&s)))
    }

    /// The network's score for each class (see [`class_key`]), or None for
    /// very short audio.
    pub fn scores(self) -> Option<[f32; 24]> {
        let frames = self.finish();
        (frames.len() >= MIN_FRAMES).then(|| network().scores(&frames))
    }

    /// The spectrogram the network reads, frame by frame.
    pub fn frames(self) -> Vec<[f32; BINS]> {
        self.finish()
    }
}

/// Spectrogram frames behind each step of [`timeline`] (three 2 x 2
/// poolings).
const TIME_STEP: usize = 8;

/// The network's scores over time from one pass over the whole
/// spectrogram: its last maps averaged over pitch only, before it averages
/// over time too. Empty for audio too short for the network.
pub fn timeline(frames: &[[f32; BINS]]) -> KeyTimeline {
    if frames.len() < MIN_FRAMES {
        return KeyTimeline::default();
    }
    let steps = network()
        .time_scores(frames)
        .into_iter()
        .map(|s| {
            let mut by_key = [0.0f32; 24];
            for (c, v) in s.iter().enumerate() {
                by_key[class_key(c).index() as usize] = *v;
            }
            by_key
        })
        .collect();
    let step = TIME_STEP as f64 * FRAME_SECONDS;
    KeyTimeline {
        per_second: 1.0 / step,
        // Frame t is centred t frame lengths in.
        offset: (TIME_STEP as f64 - 1.0) * 0.5 * FRAME_SECONDS,
        steps,
    }
}

/// The key of the whole timeline: the one scoring best over all of it, as
/// the network's own average over time picks.
pub fn overall(t: &KeyTimeline) -> Option<Key> {
    if t.steps.is_empty() {
        return None;
    }
    let mut sum = [0.0f64; 24];
    for s in &t.steps {
        for (a, v) in sum.iter_mut().zip(s) {
            *a += *v as f64;
        }
    }
    let best = (0..24).fold(0, |b, i| if sum[i] > sum[b] { i } else { b });
    Key::from_index(best as u8)
}

struct Network {
    layers: Vec<Conv>,
}

fn network() -> &'static Network {
    static NET: OnceLock<Network> = OnceLock::new();
    NET.get_or_init(|| Network::read(WEIGHTS).expect("the bundled key network is valid"))
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }

    fn u32(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize)
    }
}

impl Network {
    fn read(data: &[u8]) -> Option<Network> {
        let mut r = Reader(data.strip_prefix(b"OKSKEY01")?);
        let count = r.u32()?;
        let mut layers = Vec::with_capacity(count);
        for _ in 0..count {
            let (out, inp, kh, kw) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
            if kh != kw || kh % 2 == 0 {
                return None;
            }
            let bias = r
                .take(out * 4)?
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect();
            let weights = r
                .take(out * inp * kh * kw * 2)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| f16_to_f32(u16::from_le_bytes(*b)))
                .collect();
            layers.push(Conv {
                out,
                inp,
                k: kh,
                bias,
                weights,
            });
        }
        r.0.is_empty().then_some(Network { layers })
    }

    /// The network's 24 scores for a spectrogram.
    fn scores(&self, frames: &[[f32; BINS]]) -> [f32; 24] {
        let x = self.maps(frames);
        let n = (x.h * x.w).max(1) as f32;
        std::array::from_fn(|c| {
            x.data[c * x.h * x.w..(c + 1) * x.h * x.w]
                .iter()
                .sum::<f32>()
                / n
        })
    }

    /// The 24 scores for each stretch of [`TIME_STEP`] frames: the network's
    /// last maps averaged over pitch only, before it averages over time.
    fn time_scores(&self, frames: &[[f32; BINS]]) -> Vec<[f32; 24]> {
        let x = self.maps(frames);
        (0..x.w)
            .map(|t| {
                std::array::from_fn(|c| {
                    let plane = &x.data[c * x.h * x.w..(c + 1) * x.h * x.w];
                    (0..x.h).map(|r| plane[r * x.w + t]).sum::<f32>() / x.h.max(1) as f32
                })
            })
            .collect()
    }

    /// The last layer's 24 maps, one per class, pitch by time.
    fn maps(&self, frames: &[[f32; BINS]]) -> Planes {
        let (h, w) = (BINS, frames.len());
        let mut data = vec![0.0; h * w];
        for (t, f) in frames.iter().enumerate() {
            for (b, v) in f.iter().enumerate() {
                data[b * w + t] = *v;
            }
        }
        let mut x = Planes { c: 1, h, w, data };
        for (i, layer) in self.layers.iter().enumerate() {
            x = layer.apply(&x);
            // Pooling follows the second, fourth and sixth convolutions.
            if matches!(i, 1 | 3 | 5) {
                x = max_pool(&x);
            }
        }
        x
    }
}

fn best(scores: &[f32; 24]) -> usize {
    (0..24).fold(0, |b, i| if scores[i] > scores[b] { i } else { b })
}

/// openkeyscan's classes follow the Camelot wheel: 0-11 are 1A-12A, 12-23
/// are 1B-12B.
pub fn class_key(class: usize) -> Key {
    let (number, letter) = (class % 12 + 1, if class < 12 { 'A' } else { 'B' });
    Key::parse(&format!("{number}{letter}")).expect("Camelot keys parse")
}

fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) as u32) << 31;
    let exp = ((h >> 10) & 0x1f) as u32;
    let frac = (h & 0x3ff) as u32;
    let bits = match exp {
        0 if frac == 0 => sign,
        // Subnormal: normalise it.
        0 => {
            let shift = frac.leading_zeros() - 21;
            sign | ((113 - shift) << 23) | ((frac << (shift + 1)) & 0x3ff) << 13
        }
        0x1f => sign | 0x7f80_0000 | (frac << 13),
        _ => sign | ((exp + 112) << 23) | (frac << 13),
    };
    f32::from_bits(bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats() {
        assert_eq!(f16_to_f32(0x3c00), 1.0);
        assert_eq!(f16_to_f32(0xc000), -2.0);
        assert_eq!(f16_to_f32(0x3555), 0.333_251_95);
        assert_eq!(f16_to_f32(0x0001), 5.960_464_5e-8);
        assert_eq!(f16_to_f32(0x0000), 0.0);
    }

    #[test]
    fn classes_follow_the_camelot_wheel() {
        assert_eq!(class_key(0).camelot(), "1A");
        assert_eq!(class_key(7).name(), "Am");
        assert_eq!(class_key(19).name(), "C");
        assert_eq!(class_key(23).camelot(), "12B");
    }

    #[test]
    fn the_bundled_network_reads() {
        let net = network();
        assert_eq!(net.layers.len(), 9);
        assert_eq!(net.layers[8].out, 24);
    }
}

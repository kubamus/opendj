//! Compact neural key detection: drone-v2, a convolutional network of
//! 109,128 parameters by the drone project (github.com/lvndry/drone, MIT
//! licence; see `models/README.md`). It is K10's architecture: three blocks
//! of two 3 x 3 convolutions with batch norm and ELU, each followed by 2 x 2
//! max pooling, then an average over time only, so the pitch of what it
//! found still reaches the last layer, which scores the 24 keys.
//!
//! The network reads librosa's constant-Q spectrogram of mono audio at
//! 22,050 Hz: 192 bins, two per semitone over eight octaves from C1, a frame
//! every 4096 samples, as log(1 + magnitude). [`crate::cqt`] makes it at the
//! file's own rate.

use std::sync::OnceLock;

use crate::cnn::{max_pool, Conv, Planes};
use crate::cqt::{Cqt, Layout};
use crate::key::Key;

/// Constant-Q bins per frame.
pub const BINS: usize = 192;
/// C1, the lowest bin.
const FMIN: f64 = 32.703_195_662_574_83;
/// The rate the network heard, and its hop there.
const RATE: f64 = 22_050.0;
const HOP: f64 = 4096.0;
/// The network halves the spectrogram's length three times.
const MIN_FRAMES: usize = 8;

const LAYOUT: Layout = Layout {
    fmin: FMIN,
    bins_per_octave: 24.0,
    hop_seconds: HOP / RATE,
    trained_rate: RATE,
};

/// drone-v2's weights exactly as the drone project publishes them.
static WEIGHTS: &[u8] = include_bytes!("../models/drone-v2.safetensors");

/// Builds the network's spectrogram as audio arrives.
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

    /// The key of everything pushed, or None for very short audio.
    pub fn key(self) -> Option<Key> {
        self.scores().map(|s| class_key(best(&s)))
    }

    /// The network's score for each class (see [`class_key`]), or None for
    /// very short audio.
    pub fn scores(self) -> Option<[f32; 24]> {
        let frames = self.0.finish();
        (frames.len() >= MIN_FRAMES).then(|| network().scores(&frames))
    }

    /// The spectrogram the network reads, frame by frame.
    pub fn frames(self) -> Vec<[f32; BINS]> {
        self.0.finish()
    }
}

/// drone's classes: the tonic from C times two, plus one for minor.
pub fn class_key(class: usize) -> Key {
    Key {
        tonic: (class / 2 % 12) as u8,
        minor: class % 2 == 1,
    }
}

fn best(scores: &[f32; 24]) -> usize {
    (0..24).fold(0, |b, i| if scores[i] > scores[b] { i } else { b })
}

struct Network {
    convs: Vec<Conv>,
    /// 24 rows of 64 channels x 24 pitch rows.
    head: Vec<f32>,
    head_bias: Vec<f32>,
}

fn network() -> &'static Network {
    static NET: OnceLock<Network> = OnceLock::new();
    NET.get_or_init(|| Network::read(WEIGHTS).expect("the bundled drone network is valid"))
}

/// The float32 tensors of a safetensors file, by name.
struct Tensors<'a> {
    header: serde_json::Map<String, serde_json::Value>,
    data: &'a [u8],
}

impl<'a> Tensors<'a> {
    fn read(file: &'a [u8]) -> Option<Self> {
        let (len, rest) = file.split_first_chunk::<8>()?;
        let len = usize::try_from(u64::from_le_bytes(*len)).ok()?;
        let (header, data) = rest.split_at_checked(len)?;
        let header = serde_json::from_slice::<serde_json::Value>(header).ok()?;
        Some(Tensors {
            header: header.as_object()?.clone(),
            data,
        })
    }

    /// The tensor `name`, which must hold `len` values.
    fn get(&self, name: &str, len: usize) -> Option<Vec<f32>> {
        let t = self.header.get(name)?;
        if t.get("dtype")?.as_str()? != "F32" {
            return None;
        }
        let offsets = t.get("data_offsets")?.as_array()?;
        let (from, to) = (
            offsets.first()?.as_u64()? as usize,
            offsets.get(1)?.as_u64()? as usize,
        );
        let bytes = self.data.get(from..to)?;
        (bytes.len() == len * 4).then(|| {
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect()
        })
    }
}

impl Network {
    fn read(file: &[u8]) -> Option<Network> {
        let t = Tensors::read(file)?;
        // (convolution, its batch norm, in, out) as PyTorch numbers them.
        const LAYERS: [(usize, usize, usize, usize); 6] = [
            (0, 1, 1, 16),
            (3, 4, 16, 16),
            (7, 8, 16, 32),
            (10, 11, 32, 32),
            (14, 15, 32, 64),
            (17, 18, 64, 64),
        ];
        let mut convs = Vec::with_capacity(LAYERS.len());
        for (c, n, inp, out) in LAYERS {
            let mut weights = t.get(&format!("net.{c}.weight"), out * inp * 9)?;
            let bias = t.get(&format!("net.{c}.bias"), out)?;
            let gamma = t.get(&format!("net.{n}.weight"), out)?;
            let beta = t.get(&format!("net.{n}.bias"), out)?;
            let mean = t.get(&format!("net.{n}.running_mean"), out)?;
            let var = t.get(&format!("net.{n}.running_var"), out)?;
            // Fold the batch norm into the convolution.
            let mut folded = Vec::with_capacity(out);
            for o in 0..out {
                let scale = gamma[o] / (var[o] + 1e-5).sqrt();
                for w in &mut weights[o * inp * 9..(o + 1) * inp * 9] {
                    *w *= scale;
                }
                folded.push((bias[o] - mean[o]) * scale + beta[o]);
            }
            convs.push(Conv {
                out,
                inp,
                k: 3,
                bias: folded,
                weights,
            });
        }
        Some(Network {
            convs,
            head: t.get("head.weight", 24 * 64 * (BINS / 8))?,
            head_bias: t.get("head.bias", 24)?,
        })
    }

    /// The network's 24 scores (before softmax) for a spectrogram.
    fn scores(&self, frames: &[[f32; BINS]]) -> [f32; 24] {
        let (h, w) = (BINS, frames.len());
        let mut data = vec![0.0; h * w];
        for (t, f) in frames.iter().enumerate() {
            for (b, v) in f.iter().enumerate() {
                data[b * w + t] = *v;
            }
        }
        let mut x = Planes { c: 1, h, w, data };
        for (i, conv) in self.convs.iter().enumerate() {
            x = conv.apply(&x);
            if i % 2 == 1 {
                x = max_pool(&x);
            }
        }
        // Average over time: one value per channel and pitch row.
        let features: Vec<f32> = x
            .data
            .chunks_exact(x.w.max(1))
            .map(|row| row.iter().sum::<f32>() / x.w.max(1) as f32)
            .collect();
        std::array::from_fn(|k| {
            let row = &self.head[k * features.len()..(k + 1) * features.len()];
            self.head_bias[k] + row.iter().zip(&features).map(|(a, b)| a * b).sum::<f32>()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_network_reads() {
        let net = network();
        assert_eq!(net.convs.len(), 6);
        assert_eq!(net.convs[5].out, 64);
        assert_eq!(net.head.len(), 24 * 64 * 24);
    }

    /// Notes of `chords` (MIDI numbers), a second each with a few
    /// harmonics, over and over for `seconds`.
    fn chords(chords: &[&[u8]], seconds: usize) -> Spectrogram {
        let sr = 22_050.0;
        let mut s = Spectrogram::new(sr);
        for i in 0..seconds * sr as usize {
            let t = i as f64 / sr;
            let chord = chords[(t as usize) % chords.len()];
            let x: f64 = chord
                .iter()
                .map(|&n| {
                    let f = 440.0 * 2f64.powf((n as f64 - 69.0) / 12.0);
                    (1..=4)
                        .map(|h| (std::f64::consts::TAU * f * h as f64 * t).sin() / h as f64)
                        .sum::<f64>()
                })
                .sum();
            s.push((x * 0.05) as f32);
        }
        s
    }

    #[test]
    fn hears_a_cadence_in_its_key() {
        // I, IV, V, I in C major and in A minor.
        let c = chords(
            &[&[48, 60, 64, 67], &[53, 65, 69, 72], &[55, 67, 71, 74]],
            30,
        );
        assert_eq!(c.key().map(|k| k.name()).as_deref(), Some("C"));
        let am = chords(
            &[&[45, 57, 60, 64], &[50, 62, 65, 69], &[52, 64, 68, 71]],
            30,
        );
        assert_eq!(am.key().map(|k| k.name()).as_deref(), Some("Am"));
    }

    #[test]
    fn too_short_audio_has_no_key() {
        assert_eq!(chords(&[&[60]], 1).key(), None);
    }

    #[test]
    fn classes_are_tonic_times_two_plus_minor() {
        assert_eq!(class_key(0).name(), "C");
        assert_eq!(class_key(1).name(), "Cm");
        assert_eq!(class_key(19).name(), "Am");
        assert_eq!(class_key(23).camelot(), "10A");
    }
}

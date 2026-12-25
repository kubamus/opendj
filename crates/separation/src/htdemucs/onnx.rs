//! HTDemucs's network as an ONNX graph, run on the CPU with rten (pure Rust,
//! no native libraries), for machines where burn's GPU path isn't used.
//!
//! The model is `scripts/models/convert_htdemucs_onnx.py --split`'s
//! `htdemucs-fused.onnx` (the graph) and `htdemucs.f16` (its weights in fp16, as
//! the safetensors file has them): the 4-stem network for one training
//! segment, from the same weights as the burn back end, with the same inputs
//! and outputs as the Core ML package.
//! The spectrograms and normalizing stay outside it, in fp32
//! ([`demucs_core::separate_segment_with`]).

use std::path::Path;

use demucs_core::{segment_frames, TRAINING_LENGTH};
use rten::{Model, ModelOptions, NodeId};
use rten_tensor::prelude::*;
use rten_tensor::NdTensor;

use super::{SegmentNet, Stem, STEMS};

const BINS: usize = 2048;

/// The external weights file the graph names; made in memory from the fp16
/// file.
const EXTERNAL: &str = "htdemucs.data";

/// HTDemucs's network, loaded into rten.
pub struct Net {
    model: Model,
    freq: NodeId,
    time: NodeId,
    freq_out: NodeId,
    time_out: NodeId,
}

impl Net {
    /// Loads the graph `graph` (`htdemucs-fused.onnx`) with its weights `weights`
    /// (`htdemucs.f16`), widened to fp32 in memory.
    pub fn load(graph: &Path, weights: &Path) -> Result<Self, String> {
        let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
        let half = read(weights)?;
        if half.len() % 2 != 0 {
            return Err(format!("{}: not fp16 values", weights.display()));
        }
        let (pairs, _) = half.as_chunks::<2>();
        let wide: Vec<u8> = pairs
            .iter()
            .flat_map(|b| half::f16::from_le_bytes(*b).to_f32().to_le_bytes())
            .collect();
        let model = ModelOptions::with_all_ops()
            .external_data(EXTERNAL, wide)
            .load(read(graph)?)
            .map_err(|e| format!("{}: {e}", graph.display()))?;
        let id = |name: &str| model.node_id(name).map_err(|e| format!("{name}: {e}"));
        Ok(Net {
            freq: id("freq")?,
            time: id("time")?,
            freq_out: id("freq_out")?,
            time_out: id("time_out")?,
            model,
        })
    }

    /// The network on its own (see [`demucs_core::Network`]).
    pub fn run_network(&self, freq: &[f32], time: &[f32]) -> Result<(Vec<f32>, Vec<f32>), String> {
        let frames = segment_frames();
        let f = NdTensor::from_data([1, 4, BINS, frames], freq.to_vec());
        let t = NdTensor::from_data([1, 2, TRAINING_LENGTH], time.to_vec());
        let [fo, to] = self
            .model
            .run_n(
                vec![(self.freq, f.into()), (self.time, t.into())],
                [self.freq_out, self.time_out],
                None,
            )
            .map_err(|e| e.to_string())?;
        let take = |v: rten::Value, len: usize| -> Result<Vec<f32>, String> {
            let t = v.into_tensor::<f32>().ok_or("not a float tensor")?;
            let data = t.to_vec();
            if data.len() == len {
                Ok(data)
            } else {
                Err(format!("{} values where {len} were expected", data.len()))
            }
        };
        let n = STEMS.len();
        Ok((
            take(fo, n * 4 * BINS * frames)?,
            take(to, n * 2 * TRAINING_LENGTH)?,
        ))
    }
}

impl SegmentNet for Net {
    fn separate_segment(&self, left: &[f32], right: &[f32]) -> Result<Vec<Stem>, String> {
        demucs_core::separate_segment_with(left, right, &mut |f, t| {
            self.run_network(&f, &t)
                .map_err(demucs_core::DemucsError::Internal)
        })
        .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// rten's network output matches burn's on the CPU, and how long each
    /// takes for one segment. Needs the weights and the graph:
    /// OPENDJ_MODELS=<folder with htdemucs.safetensors, htdemucs-fused.onnx and
    /// htdemucs.f16>
    /// cargo test --release -p opendj-separation htdemucs_onnx -- --ignored --nocapture
    #[test]
    #[ignore]
    fn htdemucs_onnx_matches_burn() {
        let dir = std::path::PathBuf::from(std::env::var("OPENDJ_MODELS").expect("OPENDJ_MODELS"));
        let bytes = std::fs::read(dir.join("htdemucs.safetensors")).unwrap();
        let burn = super::super::HtDemucs::<crate::Cpu>::load(&bytes, &Default::default()).unwrap();
        let started = std::time::Instant::now();
        let net = Net::load(&dir.join("htdemucs-fused.onnx"), &dir.join("htdemucs.f16")).unwrap();
        println!("loaded in {:.2} s", started.elapsed().as_secs_f64());
        let track = super::super::tests::loop_at(crate::SAMPLE_RATE, 6.0);
        let (l, r) = (&track[0], &track[1]);
        let started = std::time::Instant::now();
        let want = burn.separate_segment(l, r).unwrap();
        let burn_took = started.elapsed().as_secs_f64();
        // Once to warm up, then timed.
        net.separate_segment(l, r).unwrap();
        let started = std::time::Instant::now();
        let got = net.separate_segment(l, r).unwrap();
        let took = started.elapsed().as_secs_f64();
        println!("one segment: burn CPU {burn_took:.2} s, rten {took:.2} s");
        let mix: f64 = l.iter().chain(r).map(|x| (*x as f64).powi(2)).sum();
        for (a, b) in want.iter().zip(&got) {
            let e: f64 = a
                .left
                .iter()
                .zip(&b.left)
                .chain(a.right.iter().zip(&b.right))
                .map(|(x, y)| (*x as f64 - *y as f64).powi(2))
                .sum();
            let snr = 10.0 * (mix / e.max(1e-30)).log10();
            println!("{:?}: {snr:.1} dB against burn, of the mix", a.id);
            assert!(snr > 60.0, "{:?}: only {snr:.1} dB", a.id);
        }
    }
}

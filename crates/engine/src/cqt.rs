//! A constant-Q spectrogram as librosa's `cqt` makes it, for the key
//! networks ([`crate::keynet`], [`crate::drone`]).
//!
//! The filters are librosa's. Like librosa, it works octave by octave: each
//! bin is measured on the audio halved in rate as often as its frequency
//! allows, so every octave needs only a short FFT. That comes within about a
//! percent of librosa's values. Frames are centred on their hop, with the
//! half frame of silence librosa pads with at each end, and hold
//! log(1 + magnitude).

use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

/// What a network was trained on.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// Centre of the lowest bin, in Hz.
    pub fmin: f64,
    pub bins_per_octave: f64,
    /// Seconds between frames.
    pub hop_seconds: f64,
    /// The sample rate the network heard; librosa's scale depends on it.
    pub trained_rate: f64,
}

/// The highest bin measured at a rate, as a share of that rate: below the
/// band the half-band filter keeps flat.
const TOP_SHARE: f64 = 0.2;
/// The most times the audio is halved.
const MAX_HALVINGS: usize = 8;

/// Full-rate samples taken before they go through the stages together.
const BLOCK: usize = 4096;

/// Builds a spectrogram of `N` bins as audio arrives.
pub struct Cqt<const N: usize> {
    /// Full-rate samples per frame.
    hop: usize,
    /// Rates from the file's own down, each half the one before.
    stages: Vec<Stage>,
    /// Each stage's input after the first: the one above it, halved.
    halvers: Vec<Halver>,
    /// Samples not yet given to the stages.
    block: Vec<f32>,
    pushed: usize,
    frames: Vec<[f32; N]>,
}

impl<const N: usize> Cqt<N> {
    pub fn new(layout: Layout, sample_rate: f64) -> Self {
        let sr = sample_rate.max(1.0);
        let freq = |k: usize| layout.fmin * 2f64.powf(k as f64 / layout.bins_per_octave);
        // Each bin at the lowest rate where it stays under TOP_SHARE of it
        // (the file's own rate for the top bins, whatever their frequency).
        let halvings = |k: usize| {
            (0..=MAX_HALVINGS)
                .rev()
                .find(|&g| freq(k) <= TOP_SHARE * sr / (1 << g) as f64)
                .unwrap_or(0)
        };
        let deepest = (0..N).map(halvings).max().unwrap_or(0);
        let hop = (sr * layout.hop_seconds).round().max(1.0) as usize;
        let stages = (0..=deepest)
            .map(|g| {
                let bins: Vec<usize> = (0..N).filter(|&k| halvings(k) == g).collect();
                Stage::new(
                    layout,
                    sr / (1 << g) as f64,
                    hop as f64 / (1 << g) as f64,
                    &bins,
                )
            })
            .collect();
        Cqt {
            hop,
            stages,
            halvers: (0..deepest).map(|_| Halver::default()).collect(),
            block: Vec::with_capacity(BLOCK),
            pushed: 0,
            frames: Vec::new(),
        }
    }

    /// Takes the next mono sample.
    #[inline]
    pub fn push(&mut self, x: f32) {
        self.pushed += 1;
        self.block.push(x);
        if self.block.len() >= BLOCK {
            self.flush();
        }
    }

    /// Gives the stages the samples taken so far.
    fn flush(&mut self) {
        let mut input = std::mem::take(&mut self.block);
        for g in 0..self.stages.len() {
            self.stages[g].push(&input, &mut self.frames);
            match self.halvers.get_mut(g) {
                Some(h) => input = h.push(&input),
                None => break,
            }
        }
        input.clear();
        self.block = input;
    }

    /// The frames of everything pushed, one per hop and one more, with the
    /// trailing half frame of silence librosa pads with.
    pub fn finish(mut self) -> Vec<[f32; N]> {
        let total = self.pushed / self.hop + 1;
        self.flush();
        // Silence after the end until every stage has every frame.
        while self.stages.iter().any(|s| s.done < total) {
            self.block.resize(BLOCK, 0.0);
            self.flush();
        }
        self.frames.truncate(total);
        self.frames
    }
}

/// The bins measured at one rate.
struct Stage {
    /// Samples per frame at this rate; not whole below the file's own.
    hop: f64,
    n_fft: usize,
    fft: Arc<dyn Fft<f32>>,
    filters: Vec<Filter>,
    /// Samples from absolute index `start` on; it begins with the half frame
    /// of silence librosa pads with.
    buf: Vec<f32>,
    start: isize,
    /// Frames measured so far.
    done: usize,
    scratch: Vec<Complex32>,
}

/// One constant-Q filter in the frequency domain: the FFT bins it covers
/// from `first`, already scaled as librosa scales its output, and the bin
/// of the spectrogram it fills.
struct Filter {
    bin: usize,
    first: usize,
    taps: Vec<Complex32>,
}

impl Stage {
    fn new(layout: Layout, sr: f64, hop: f64, bins: &[usize]) -> Self {
        // librosa's relative bandwidth for this many bins an octave, and the
        // filter length that gives each bin.
        let r = 2f64.powf(2.0 / layout.bins_per_octave);
        let q = (r + 1.0) / (r - 1.0);
        let freq = |k: usize| layout.fmin * 2f64.powf(k as f64 / layout.bins_per_octave);
        let length = |k: usize| q * sr / freq(k);
        let longest = bins.iter().map(|&k| length(k)).fold(1.0, f64::max);
        let n_fft = (longest.ceil() as usize).next_power_of_two();
        let fft = FftPlanner::new().plan_fft_forward(n_fft);
        let filters: Vec<Filter> = bins
            .iter()
            .map(|&k| {
                let (f, len) = (freq(k), length(k));
                // Taps at whole samples from floor(-len/2) up to floor(len/2),
                // Hann windowed, scaled to sum to one, centred in n_fft.
                let lo = (-len / 2.0).floor();
                let n = ((len / 2.0).floor() - lo) as usize;
                let window =
                    |j: usize| 0.5 - 0.5 * (std::f64::consts::TAU * j as f64 / n as f64).cos();
                let sum: f64 = (0..n).map(window).sum();
                // librosa scales by len / n_fft before its FFT and divides
                // the result by sqrt(len), with len at the rate the network
                // heard.
                let gain = (q * layout.trained_rate / f).sqrt() / n_fft as f64 / sum;
                let offset = (n_fft - n) / 2;
                let mut taps = vec![Complex32::new(0.0, 0.0); n_fft];
                for (j, tap) in taps[offset..offset + n].iter_mut().enumerate() {
                    let phase = std::f64::consts::TAU * f * (lo + j as f64) / sr;
                    let w = window(j) * gain;
                    *tap = Complex32::new((w * phase.cos()) as f32, (w * phase.sin()) as f32);
                }
                fft.process(&mut taps);
                taps.truncate(n_fft / 2 + 1);
                // Only the bins around the filter's frequency matter.
                let top = taps.iter().map(|t| t.norm()).fold(0.0, f32::max);
                let keep = |t: &Complex32| t.norm() > top * 1e-4;
                let first = taps.iter().position(keep).unwrap_or(0);
                let last = taps.iter().rposition(keep).unwrap_or(0);
                Filter {
                    bin: k,
                    first,
                    taps: taps[first..=last].to_vec(),
                }
            })
            .collect();
        Stage {
            hop,
            n_fft,
            fft,
            filters,
            buf: vec![0.0; n_fft / 2],
            start: -((n_fft / 2) as isize),
            done: 0,
            scratch: Vec::new(),
        }
    }

    /// Where frame `n`'s window starts, at this rate.
    fn frame_start(&self, n: usize) -> isize {
        (n as f64 * self.hop).round() as isize - (self.n_fft / 2) as isize
    }

    fn push<const N: usize>(&mut self, input: &[f32], frames: &mut Vec<[f32; N]>) {
        self.buf.extend_from_slice(input);
        while self.start + self.buf.len() as isize
            >= self.frame_start(self.done) + self.n_fft as isize
        {
            self.frame(frames);
        }
    }

    /// Measures frame `done`; the buffer holds all of it.
    fn frame<const N: usize>(&mut self, frames: &mut Vec<[f32; N]>) {
        let at = (self.frame_start(self.done) - self.start) as usize;
        self.scratch.clear();
        self.scratch.extend(
            self.buf[at..at + self.n_fft]
                .iter()
                .map(|&x| Complex32::new(x, 0.0)),
        );
        self.fft.process(&mut self.scratch);
        if frames.len() <= self.done {
            frames.resize(self.done + 1, [0.0; N]);
        }
        let out = &mut frames[self.done];
        for f in &self.filters {
            let spectrum = &self.scratch[f.first..f.first + f.taps.len()];
            let sum: Complex32 = f.taps.iter().zip(spectrum).map(|(a, b)| a * b).sum();
            out[f.bin] = sum.norm().ln_1p();
        }
        self.done += 1;
        // Keep what the next frame needs.
        let drop = ((self.frame_start(self.done) - self.start).max(0) as usize).min(self.buf.len());
        self.buf.drain(..drop);
        self.start += drop as isize;
    }
}

/// Halves the rate: a linear-phase low-pass that keeps the bins measured
/// below flat and removes what would fold onto them, then every other
/// sample. Output `j` is centred on input `2j`, with silence before the
/// start.
struct Halver {
    /// Inputs from absolute index `start` on; `start` is always even.
    buf: Vec<f32>,
    start: isize,
    /// The next output.
    next: usize,
}

const HALVER_TAPS: usize = 31;
const HALVER_DELAY: usize = (HALVER_TAPS - 1) / 2;
/// The taps at odd offsets, -15, -13, ... 15; the others are zero but the
/// middle one.
const HALVER_ODD: usize = HALVER_TAPS.div_ceil(2);

/// A Blackman-windowed sinc cut off at a quarter of the input rate: its
/// middle tap, and those at odd offsets from it.
fn halver_taps() -> &'static (f32, [f32; HALVER_ODD]) {
    static TAPS: std::sync::OnceLock<(f32, [f32; HALVER_ODD])> = std::sync::OnceLock::new();
    TAPS.get_or_init(|| {
        let raw: [f64; HALVER_TAPS] = std::array::from_fn(|i| {
            let m = i as f64 - HALVER_DELAY as f64;
            let sinc = if m == 0.0 {
                0.5
            } else {
                (std::f64::consts::PI * m * 0.5).sin() / (std::f64::consts::PI * m)
            };
            let t = std::f64::consts::TAU * i as f64 / (HALVER_TAPS - 1) as f64;
            sinc * (0.42 - 0.5 * t.cos() + 0.08 * (2.0 * t).cos())
        });
        let sum: f64 = raw.iter().sum();
        (
            (raw[HALVER_DELAY] / sum) as f32,
            std::array::from_fn(|m| (raw[2 * m] / sum) as f32),
        )
    })
}

impl Default for Halver {
    fn default() -> Self {
        Halver {
            buf: vec![0.0; HALVER_DELAY + 1],
            start: -(HALVER_DELAY as isize + 1),
            next: 0,
        }
    }
}

impl Halver {
    /// Takes the next inputs; gives the outputs whose inputs are all in.
    fn push(&mut self, input: &[f32]) -> Vec<f32> {
        self.buf.extend_from_slice(input);
        let end = self.start + self.buf.len() as isize;
        // Output j reads inputs 2j - DELAY ..= 2j + DELAY.
        let last = end - 1 - HALVER_DELAY as isize;
        if last < 2 * self.next as isize {
            return Vec::new();
        }
        let (j0, n) = (self.next as isize, (last / 2 + 1) as usize - self.next);
        let at = |abs: isize| (abs - self.start) as usize;
        let (middle, odd_taps) = halver_taps();
        // The middle tap on the even inputs...
        let mut out: Vec<f32> = (0..n as isize)
            .map(|i| middle * self.buf[at(2 * (j0 + i))])
            .collect();
        // ... and each odd tap on the odd ones, a run at a time: odd input
        // i is 2i + 1, and tap m of output j reads odd input j + m - 8.
        let half = (HALVER_ODD / 2) as isize;
        let odd: Vec<f32> = (0..(n + HALVER_ODD - 1) as isize)
            .map(|i| self.buf[at(2 * (j0 - half + i) + 1)])
            .collect();
        for (m, &c) in odd_taps.iter().enumerate() {
            for (o, x) in out.iter_mut().zip(&odd[m..m + n]) {
                *o += c * x;
            }
        }
        self.next += n;
        // Keep what the next output needs, from an even input.
        let keep_from = 2 * self.next as isize - HALVER_DELAY as isize - 1;
        let drop = ((keep_from - self.start).max(0) as usize).min(self.buf.len());
        self.buf.drain(..drop);
        self.start += drop as isize;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The single-pass transform at the file's own rate, which the octave
    /// by octave one must match.
    fn single_pass<const N: usize>(layout: Layout, sr: f64, audio: &[f32]) -> Vec<[f32; N]> {
        let mut s = Stage::new(
            layout,
            sr,
            (sr * layout.hop_seconds).round(),
            &(0..N).collect::<Vec<_>>(),
        );
        let mut frames = Vec::new();
        s.push(audio, &mut frames);
        let total = audio.len() / (sr * layout.hop_seconds).round() as usize + 1;
        while s.done < total {
            s.push(&[0.0; 64], &mut frames);
        }
        frames.truncate(total);
        frames
    }

    fn compare<const N: usize>(layout: Layout, sr: f64) {
        // A sweep through every bin over noise, so each one sees something.
        let len = (sr * 20.0) as usize;
        let mut seed = 1u32;
        let audio: Vec<f32> = (0..len)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let t = i as f64 / sr;
                let f = layout.fmin * (sr * 0.4 / layout.fmin).powf(t / 20.0);
                let sweep = (std::f64::consts::TAU * f * t).sin() * 0.3;
                (sweep + (seed as f64 / u32::MAX as f64 - 0.5) * 0.1) as f32
            })
            .collect();
        let exact = single_pass::<N>(layout, sr, &audio);
        let mut c = Cqt::<N>::new(layout, sr);
        for &x in &audio {
            c.push(x);
        }
        let fast = c.finish();
        assert_eq!(fast.len(), exact.len());
        let (mut err, mut total) = (0.0f64, 0.0f64);
        for (a, b) in fast.iter().zip(&exact) {
            for (x, y) in a.iter().zip(b) {
                err += (x - y).abs() as f64;
                total += y.abs() as f64;
            }
        }
        assert!(err / total < 0.01, "relative error {}", err / total);
    }

    #[test]
    fn octave_by_octave_matches_one_pass() {
        let drone = Layout {
            fmin: 32.703,
            bins_per_octave: 24.0,
            hop_seconds: 4096.0 / 22_050.0,
            trained_rate: 22_050.0,
        };
        compare::<192>(drone, 44_100.0);
        compare::<192>(drone, 48_000.0);
        compare::<192>(drone, 22_050.0);
        let keynet = Layout {
            fmin: 65.0,
            bins_per_octave: 24.0,
            hop_seconds: 0.2,
            trained_rate: 44_100.0,
        };
        compare::<105>(keynet, 44_100.0);
    }

    #[test]
    fn the_halver_keeps_low_notes_and_drops_high_ones() {
        let level = |f: f64| {
            let mut h = Halver::default();
            let input: Vec<f32> = (0..20_000)
                .map(|i| (std::f64::consts::TAU * f * i as f64).sin() as f32)
                .collect();
            // In uneven pieces, as blocks arrive.
            let (a, b) = input.split_at(7_001);
            let mut out = h.push(a);
            out.extend(h.push(b));
            let out = &out[100..9_900];
            (out.iter().map(|v| v * v).sum::<f32>() / out.len() as f32 * 2.0).sqrt()
        };
        assert!((level(0.1) - 1.0).abs() < 1e-3, "{}", level(0.1));
        assert!(level(0.42) < 1e-3, "{}", level(0.42));
    }
}

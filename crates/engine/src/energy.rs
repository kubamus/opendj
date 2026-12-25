//! Energy: how intense a track sounds, from 1 to 10, and the loudness range
//! the set stage is worked out from (see `opendj_library::set_stage`).
//!
//! The method is the one Euphoria publishes for its energy model version 4
//! (github.com/lvndry/euphoria, `docs/concepts/energy.md`), written here
//! from that description. Every 4 s an 8 s window of the mono mix is
//! measured: its integrated loudness and loudness range (EBU R128), how
//! many sharp attacks it has per second, how much its spectrum changes
//! from one moment to the next (spectral flux) and its share of power
//! below 150 Hz. Each measure scores 0 to 1 between two anchors, the
//! scores are averaged with fixed weights, the average is stretched from
//! 0.1-0.9 to the whole scale and cut into ten steps. A track rates the
//! mean score of its body: the windows at most 6 LU quieter than its
//! loudest tenth, so long quiet intros, outros and breakdowns stay out.
//!
//! The anchors spread dance music over the scale, so calm music lands
//! low; the browser can show ratings relative to the library instead.

use std::f32::consts::{SQRT_2, TAU};
use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

use crate::loudness::{self, Biquad};
use crate::track::Audio;

/// Each window is this long…
pub const WINDOW_SECONDS: f64 = 8.0;
/// …and starts this long after the one before.
pub const HOP_SECONDS: f64 = 4.0;
/// Spectrum frames are the power of two of samples nearest this length.
const FRAME_SECONDS: f64 = 0.04;
/// The band of the kick drum and the bass.
const LOW_HZ: f64 = 150.0;
/// The body: windows at most this far below…
const BODY_MARGIN_LU: f32 = 6.0;
/// …the loudness this share of the windows stays under.
const BODY_QUANTILE: f32 = 0.9;
/// Audio shorter than this has no rating.
const SHORTEST_SECONDS: f64 = 1.0;

/// What one stretch of audio measures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measures {
    /// Integrated loudness, LUFS.
    pub lufs: f32,
    /// Loudness range, LU.
    pub range: f32,
    /// Sharp attacks per second.
    pub onset_rate: f32,
    /// Share of power below 150 Hz, 0 to 1.
    pub low_share: f32,
    /// Mean rise of the square root of the spectrum's magnitude per bin and
    /// frame, relative to the level of the audio.
    pub flux: f32,
}

/// A measure scores 0 at `low`, 1 at `high` (either way round), linearly
/// between, and counts `weight` in the average.
struct Anchor {
    low: f32,
    high: f32,
    weight: f32,
}

impl Anchor {
    fn score(&self, v: f32) -> f32 {
        ((v - self.low) / (self.high - self.low)).clamp(0.0, 1.0)
    }
}

const FLUX: Anchor = Anchor {
    low: 0.0045,
    high: 0.0105,
    weight: 0.65,
};
const LOUDNESS: Anchor = Anchor {
    low: -14.0,
    high: -6.5,
    weight: 0.40,
};
const ONSETS: Anchor = Anchor {
    low: 2.5,
    high: 7.0,
    weight: 0.10,
};
/// Narrower is more intense.
const RANGE: Anchor = Anchor {
    low: 12.0,
    high: 1.5,
    weight: 0.05,
};
// Low frequency share and tempo carry no weight in model 4.

/// The part of the weighted average stretched over the scale.
const STRETCH: (f32, f32) = (0.1, 0.9);

/// A stretch of audio's score from 0 to 1.
pub fn score(m: &Measures) -> f32 {
    let parts = [
        (FLUX, m.flux),
        (LOUDNESS, m.lufs),
        (ONSETS, m.onset_rate),
        (RANGE, m.range),
    ];
    let total: f32 = parts.iter().map(|(a, _)| a.weight).sum();
    let mean = parts
        .iter()
        .map(|(a, v)| a.weight * a.score(*v))
        .sum::<f32>()
        / total;
    ((mean - STRETCH.0) / (STRETCH.1 - STRETCH.0)).clamp(0.0, 1.0)
}

/// A score's rating: ten equal steps from 1 to 10.
pub fn rating(score: f32) -> u8 {
    (1 + (score.clamp(0.0, 1.0) * 10.0) as u8).min(10)
}

/// A track's energy.
#[derive(Clone, Debug, PartialEq)]
pub struct Energy {
    /// The mean score of the track's body, 0 to 1.
    pub score: f32,
    /// The rating of each window, every [`HOP_SECONDS`]: 0 for silence.
    pub curve: Vec<u8>,
    /// The whole track's loudness range in LU, when it has one.
    pub range: Option<f32>,
}

impl Energy {
    /// 1 to 10.
    pub fn rating(&self) -> u8 {
        rating(self.score)
    }
}

static ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Whether analysis measures energy. The app turns it off unless
/// Settings › Library › Analysis › Energy is on.
pub fn enabled() -> bool {
    ENABLED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Measures the energy of decoded audio, from its mono mix.
pub fn measure(audio: &Audio) -> Option<Energy> {
    let mut meter = EnergyMeter::new(audio.sample_rate as f64);
    for f in audio.decoded_chunks().flatten() {
        meter.push((f[0] + f[1]) * 0.5);
    }
    meter.finish()
}

/// Measures a track's energy as its audio goes by.
pub struct EnergyMeter {
    rate: f64,
    window: usize,
    hop: usize,
    /// Mono samples from the start of the window being filled.
    buffer: Vec<f32>,
    /// Windows measured so far.
    measured: usize,
    filters: [Biquad; 2],
    /// Samples in 100 ms.
    step: usize,
    in_step: usize,
    current: f64,
    /// K-weighted power summed over each 100 ms, counted as on both
    /// speakers.
    steps: Vec<f64>,
    spectrum: Spectrum,
    windows: Vec<Option<Measures>>,
}

impl EnergyMeter {
    pub fn new(sample_rate: f64) -> Self {
        let rate = sample_rate.max(1.0);
        EnergyMeter {
            rate,
            window: (WINDOW_SECONDS * rate) as usize,
            hop: ((HOP_SECONDS * rate) as usize).max(1),
            buffer: Vec::new(),
            measured: 0,
            filters: loudness::k_weighting(rate),
            step: ((rate / 10.0).round() as usize).max(1),
            in_step: 0,
            current: 0.0,
            steps: Vec::new(),
            spectrum: Spectrum::new(rate),
            windows: Vec::new(),
        }
    }

    pub fn push(&mut self, mono: f32) {
        let y = self.filters[0].process(mono as f64, 0);
        let y = self.filters[1].process(y, 0);
        self.current += 2.0 * y * y;
        self.in_step += 1;
        if self.in_step == self.step {
            self.steps.push(self.current);
            self.current = 0.0;
            self.in_step = 0;
        }
        self.buffer.push(mono);
        if self.buffer.len() == self.window {
            self.measure_window();
            self.buffer.drain(..self.hop.min(self.buffer.len()));
        }
    }

    fn measure_window(&mut self) {
        let from = self.measured as f64 * HOP_SECONDS;
        let measures = self.measure(from, self.buffer.len());
        self.windows.push(measures);
        self.measured += 1;
    }

    /// Measures the buffer, `from` seconds into the track.
    fn measure(&mut self, from: f64, len: usize) -> Option<Measures> {
        if (len as f64) < SHORTEST_SECONDS * self.rate {
            return None;
        }
        let first = (from * 10.0).round() as usize;
        let count = (len as f64 / self.step as f64).round() as usize;
        let steps = &self.steps[first.min(self.steps.len())..(first + count).min(self.steps.len())];
        let (lufs, range) = loudness_of(steps, self.step)?;
        let (flux, onset_rate, low_share) = self.spectrum.measure(&self.buffer[..len])?;
        Some(Measures {
            lufs: lufs as f32,
            range: range as f32,
            onset_rate,
            low_share,
            flux,
        })
    }

    /// The track's energy, or None when no stretch of it sounds.
    pub fn finish(mut self) -> Option<Energy> {
        // A track shorter than a window is measured whole.
        if self.measured == 0 && !self.buffer.is_empty() {
            let measures = self.measure(0.0, self.buffer.len());
            self.windows.push(measures);
        }
        let body = body_score(&self.windows)?;
        let range =
            loudness::loudness_range(&short_terms(&self.steps, self.step)).map(|r| r as f32);
        Some(Energy {
            score: body,
            curve: self
                .windows
                .iter()
                .map(|w| w.as_ref().map_or(0, |m| rating(score(m))))
                .collect(),
            range,
        })
    }
}

/// The mean score of the windows within [`BODY_MARGIN_LU`] of the
/// loudness [`BODY_QUANTILE`] of them stay under.
fn body_score(windows: &[Option<Measures>]) -> Option<f32> {
    let sounding: Vec<&Measures> = windows.iter().flatten().collect();
    let mut levels: Vec<f32> = sounding.iter().map(|m| m.lufs).collect();
    levels.sort_by(f32::total_cmp);
    let last = levels.len().checked_sub(1)?;
    let at = BODY_QUANTILE * last as f32;
    let below = at.floor() as usize;
    let above = (below + 1).min(last);
    let reference = levels[below] + (levels[above] - levels[below]) * (at - below as f32);
    let body: Vec<f32> = sounding
        .iter()
        .filter(|m| m.lufs >= reference - BODY_MARGIN_LU)
        .map(|m| score(m))
        .collect();
    Some(body.iter().sum::<f32>() / body.len() as f32)
}

/// Integrated loudness and loudness range of 100 ms step powers.
fn loudness_of(steps: &[f64], step: usize) -> Option<(f64, f64)> {
    let blocks: Vec<f64> = steps
        .windows(4)
        .map(|w| w.iter().sum::<f64>() / (4 * step) as f64)
        .collect();
    let lufs = loudness::integrated(&blocks)?;
    // A stretch shorter than one short-term block has no spread.
    let range = loudness::loudness_range(&short_terms(steps, step)).unwrap_or(0.0);
    Some((lufs, range))
}

/// The 3 s short-term powers, one a second, as loudness range takes them.
fn short_terms(steps: &[f64], step: usize) -> Vec<f64> {
    (30..=steps.len())
        .step_by(10)
        .map(|end| steps[end - 30..end].iter().sum::<f64>() / (30 * step) as f64)
        .collect()
}

/// Spectral flux, attacks and low share of a stretch, frame by frame.
struct Spectrum {
    rate: f64,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    frame: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    now: Vec<f32>,
    before: Vec<f32>,
    strength: Vec<f32>,
    low_bins: usize,
}

impl Spectrum {
    fn new(rate: f64) -> Self {
        let len = frame_len(rate);
        let fft = FftPlanner::new().plan_fft_forward(len);
        let scratch = vec![Complex::default(); fft.get_inplace_scratch_len()];
        let bins = len / 2;
        Spectrum {
            rate,
            fft,
            window: (0..len)
                .map(|i| 0.5 - 0.5 * (TAU * i as f32 / len as f32).cos())
                .collect(),
            frame: vec![Complex::default(); len],
            scratch,
            now: vec![0.0; bins],
            before: vec![0.0; bins],
            strength: Vec::new(),
            low_bins: ((LOW_HZ / (rate / len as f64)).ceil() as usize).min(bins),
        }
    }

    /// Flux, attacks per second and low share, or None for silence or
    /// audio shorter than a frame.
    fn measure(&mut self, samples: &[f32]) -> Option<(f32, f32, f32)> {
        let len = self.window.len();
        let level = (samples
            .iter()
            .map(|&x| f64::from(x) * f64::from(x))
            .sum::<f64>()
            / samples.len().max(1) as f64)
            .sqrt() as f32;
        if samples.len() < len || !(level > 0.0 && level.is_finite()) {
            return None;
        }
        // A sine at the audio's own level has magnitude 1, so flux and
        // attacks don't depend on how loud the file is.
        let magnitude = 2.0 / (len as f32 * level * SQRT_2);
        let scale = magnitude.sqrt() / self.now.len() as f32;
        let hop = len / 2;
        let (mut low, mut total) = (0.0f64, 0.0f64);
        self.strength.clear();
        for start in (0..=samples.len() - len).step_by(hop) {
            let chunk = &samples[start..start + len];
            let offset = chunk.iter().sum::<f32>() / len as f32;
            for ((slot, &x), &w) in self.frame.iter_mut().zip(chunk).zip(&self.window) {
                *slot = Complex::new((x - offset) * w, 0.0);
            }
            self.fft
                .process_with_scratch(&mut self.frame, &mut self.scratch);
            let mut rise = 0.0f32;
            // Bin 0 only holds what is left of the offset.
            for bin in 1..self.now.len() {
                let power = self.frame[bin].norm_sqr();
                total += f64::from(power);
                if bin < self.low_bins {
                    low += f64::from(power);
                }
                let compressed = power.sqrt().sqrt();
                rise += (compressed - self.before[bin]).max(0.0);
                self.now[bin] = compressed;
            }
            let first = self.strength.is_empty();
            self.strength.push(if first { 0.0 } else { rise * scale });
            std::mem::swap(&mut self.now, &mut self.before);
        }
        if total <= 0.0 {
            return None;
        }
        let per_second = (self.rate / hop as f64) as f32;
        let seconds = (samples.len() as f64 / self.rate) as f32;
        let flux = self.strength.iter().sum::<f32>() / self.strength.len() as f32;
        let onsets = count_onsets(&self.strength, per_second);
        Some((flux, onsets as f32 / seconds, (low / total) as f32))
    }
}

/// The power of two of samples nearest [`FRAME_SECONDS`], the shorter on a
/// tie, from 64 to 16384.
fn frame_len(rate: f64) -> usize {
    let target = (rate * FRAME_SECONDS).min(16384.0);
    let above = (target.ceil() as usize).next_power_of_two();
    let below = above / 2;
    let nearest = if target - below as f64 <= above as f64 - target {
        below
    } else {
        above
    };
    nearest.clamp(64, 16384)
}

/// Counts the peaks of a flux envelope: highest within 30 ms, clear of the
/// mean of the 100 ms around them by half the envelope's mean, and at
/// least 50 ms apart.
fn count_onsets(strength: &[f32], per_second: f32) -> usize {
    if strength.is_empty() {
        return 0;
    }
    let frames = |s: f32| ((s * per_second).round() as usize).max(1);
    let (peak, around, gap) = (frames(0.03), frames(0.1), frames(0.05));
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let near = |i: usize, reach: usize| {
        &strength[i.saturating_sub(reach)..(i + reach + 1).min(strength.len())]
    };
    let clear = (mean(strength) * 0.5).max(1e-3);
    let mut count = 0;
    let mut last: Option<usize> = None;
    for (i, &v) in strength.iter().enumerate() {
        if last.is_some_and(|l| i - l < gap)
            || near(i, peak).iter().any(|&n| n > v)
            || v < mean(near(i, around)) + clear
        {
            continue;
        }
        count += 1;
        last = Some(i);
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 44100.0;

    fn energy(samples: impl IntoIterator<Item = f32>) -> Option<Energy> {
        let mut m = EnergyMeter::new(RATE);
        for x in samples {
            m.push(x);
        }
        m.finish()
    }

    fn seconds(s: f64) -> usize {
        (s * RATE) as usize
    }

    /// A soft held chord.
    fn pad(len: usize, amp: f32) -> impl Iterator<Item = f32> {
        (0..len).map(move |i| {
            let t = i as f32 / RATE as f32;
            amp * ((TAU * 220.0 * t).sin() + (TAU * 277.2 * t).sin() + (TAU * 329.6 * t).sin())
                / 3.0
        })
    }

    /// Loud noise hits, `per_second` of them, over a kick at 2 per second.
    fn drums(len: usize, per_second: f32, amp: f32) -> impl Iterator<Item = f32> {
        let mut state = 0x2545_f491_u32;
        let every = (RATE as f32 / per_second) as usize;
        let kick = (RATE / 2.0) as usize;
        (0..len).map(move |i| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let noise = state as f32 / u32::MAX as f32 * 2.0 - 1.0;
            let hit = (-((i % every) as f32) / 800.0).exp();
            let k = i % kick;
            let thump = (TAU * 55.0 * k as f32 / RATE as f32).sin() * (-(k as f32) / 4000.0).exp();
            amp * (0.6 * noise * hit + 0.8 * thump)
        })
    }

    #[test]
    fn the_scale_runs_from_one_at_the_low_anchors_to_ten_at_the_high() {
        let low = Measures {
            lufs: -14.0,
            range: 12.0,
            onset_rate: 2.5,
            low_share: 0.0,
            flux: 0.0045,
        };
        let high = Measures {
            lufs: -6.5,
            range: 1.5,
            onset_rate: 7.0,
            low_share: 1.0,
            flux: 0.0105,
        };
        assert_eq!(rating(score(&low)), 1);
        assert_eq!(rating(score(&high)), 10);
        assert_eq!(rating(0.0), 1);
        assert_eq!(rating(0.55), 6);
        assert_eq!(rating(1.0), 10);
        // Low share has no weight.
        assert_eq!(
            score(&Measures {
                low_share: 1.0,
                ..low
            }),
            score(&low)
        );
    }

    #[test]
    fn silence_and_very_short_audio_have_no_energy() {
        assert!(energy(std::iter::repeat_n(0.0, seconds(20.0))).is_none());
        assert!(energy(pad(seconds(0.5), 0.5)).is_none());
    }

    #[test]
    fn busy_loud_drums_rate_above_a_soft_pad() {
        let calm = energy(pad(seconds(40.0), 0.1)).unwrap();
        let busy = energy(drums(seconds(40.0), 8.0, 0.9)).unwrap();
        assert!(calm.rating() <= 3, "calm {}", calm.rating());
        assert!(busy.rating() >= 6, "busy {}", busy.rating());
        // 8 s windows every 4 s.
        assert_eq!(busy.curve.len(), 9);
        assert!(busy.range.is_some());
    }

    #[test]
    fn a_long_quiet_intro_does_not_pull_the_rating_down() {
        let main = energy(drums(seconds(60.0), 8.0, 0.9)).unwrap();
        let with_intro =
            energy(pad(seconds(40.0), 0.02).chain(drums(seconds(60.0), 8.0, 0.9))).unwrap();
        assert_eq!(with_intro.rating(), main.rating());
        // The intro shows on the curve.
        assert!(with_intro.curve[1] < main.rating());
    }

    #[test]
    fn turning_a_track_down_only_changes_its_loudness() {
        let mut m = EnergyMeter::new(RATE);
        let loud: Vec<f32> = drums(seconds(9.0), 6.0, 0.8).collect();
        let a = m.spectrum.measure(&loud).unwrap();
        let quiet: Vec<f32> = loud.iter().map(|x| x * 0.25).collect();
        let b = m.spectrum.measure(&quiet).unwrap();
        assert!((a.0 - b.0).abs() < 1e-5 * a.0.max(1.0));
        assert_eq!(a.1, b.1);
        m.push(0.0);
    }

    #[test]
    fn attacks_are_counted_at_their_rate() {
        let mut s = Spectrum::new(RATE);
        let hits: Vec<f32> = drums(seconds(8.0), 4.0, 0.8).collect();
        let (_, per_second, _) = s.measure(&hits).unwrap();
        assert!((3.5..=4.6).contains(&per_second), "{per_second}");
    }

    #[test]
    fn frames_are_about_40_ms() {
        assert_eq!(frame_len(44100.0), 2048);
        assert_eq!(frame_len(48000.0), 2048);
        assert_eq!(frame_len(22050.0), 1024);
        assert_eq!(frame_len(8000.0), 256);
    }
}

//! Checks a beat tracker's beats against the kick before a grid is fitted
//! through them, so they sit on the beat and not between beats.
//!
//! A neural tracker hears the whole mix, so a strong part between the beats
//! (off-beat chord stabs, a ride on the off-beat) can pull every beat half a
//! beat late. The kick lives in the lowest band and starts with a sharp rise
//! in its level that then decays quickly. Where those rises come clearly more
//! often half a beat after the tracker's beats than on them, the beats move by
//! half a beat, unless a standard grid is present and the high band's rises
//! off the beat are weaker than on it (a bassline note, not a kick). When the
//! standard detector's grid also sits half a beat away from the tracker, a
//! smaller margin is enough.
//!
//! This is the usual low-band onset measure from music information
//! retrieval; the margins were set on openDJ's beat bench.

use crate::beats::BeatGrid;
use crate::track::Audio;

/// Frames a second the bands are measured at.
const RATE: f64 = 200.0;
/// Corner (Hz) of the low band (kick and bass).
const LOW_HZ: f32 = 100.0;
/// Corner (Hz) above which the high band starts (a kick's click, hats,
/// snare), as in [`crate::barphase`].
const HIGH_HZ: f32 = 1500.0;
/// How far (seconds) either side of a beat a rise counts as on it.
const NEAR: f64 = 0.025;
/// How long (frames) after a rise the low band must have fallen below
/// `DECAY_SHARE` of its peak: a kick decays quickly, a bass note under it
/// stays up.
const DECAY: usize = 12;
const DECAY_SHARE: f32 = 0.6;
/// How many times stronger the rises half a beat after the beats must be,
/// summed over the track, for the beats to move there.
const OFF_RATIO: f64 = 1.4;
/// With the standard detector's grid half a beat away from the tracker's
/// beats as well, the rises half a beat after them need only be this many
/// times stronger.
const OFF_RATIO_AGREED: f64 = 1.05;
/// A low-band off-beat rise counts as a bassline note rather than a kick
/// when the high band's rises there are less than this share of the ones on
/// the beats, whenever the standard detector found a grid.
const HIGH_SHARE: f64 = 1.0;
/// The standard grid counts as half a beat away when the tracker's beats
/// sit, by their median, at least this far (in beats) from its beats, and
/// this share of them within [`HALF_SPREAD`] of that median.
const HALF_AWAY: f64 = 0.35;
const HALF_SPREAD: f64 = 0.1;
const HALF_SHARE: f64 = 0.6;

/// Knobs of the beat-phase check; [`Default`] matches the constants above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// See `RATE`.
    pub rate: f64,
    /// See `LOW_HZ`.
    pub low_hz: f32,
    /// See `HIGH_HZ`.
    pub high_hz: f32,
    /// See `NEAR`.
    pub near: f64,
    /// See `DECAY`.
    pub decay: usize,
    /// See `DECAY_SHARE`.
    pub decay_share: f32,
    /// See `OFF_RATIO`.
    pub off_ratio: f64,
    /// See `OFF_RATIO_AGREED`.
    pub off_ratio_agreed: f64,
    /// See `HIGH_SHARE`.
    pub high_share: f64,
    /// See `HALF_AWAY`.
    pub half_away: f64,
    /// See `HALF_SPREAD`.
    pub half_spread: f64,
    /// See `HALF_SHARE`.
    pub half_share: f64,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            rate: RATE,
            low_hz: LOW_HZ,
            high_hz: HIGH_HZ,
            near: NEAR,
            decay: DECAY,
            decay_share: DECAY_SHARE,
            off_ratio: OFF_RATIO,
            off_ratio_agreed: OFF_RATIO_AGREED,
            high_share: HIGH_SHARE,
            half_away: HALF_AWAY,
            half_spread: HALF_SPREAD,
            half_share: HALF_SHARE,
        }
    }
}

/// Checks `beats` and `downbeats` (seconds, sorted) against `audio` and
/// moves them half a beat when the kick says they sit between beats.
/// `standard` is the standard detector's grid for the track, if it found
/// one: a second opinion on where the beats are. Returns whether they moved.
pub fn check(
    audio: &Audio,
    standard: Option<&BeatGrid>,
    beats: &mut Vec<f64>,
    downbeats: &mut Vec<f64>,
) -> bool {
    check_with(audio, standard, beats, downbeats, &Params::default())
}

/// [`check`] with custom knobs.
pub fn check_with(
    audio: &Audio,
    standard: Option<&BeatGrid>,
    beats: &mut Vec<f64>,
    downbeats: &mut Vec<f64>,
    params: &Params,
) -> bool {
    let d = diagnose_with(audio, standard, beats, params);
    if d.moved {
        let Some(period) = period(beats) else {
            return false;
        };
        let half = period / 2.0;
        let duration = audio.duration();
        for list in [&mut *beats, &mut *downbeats] {
            for t in list.iter_mut() {
                *t += half;
            }
            list.retain(|&t| t < duration);
        }
    }
    if std::env::var_os("OPENDJ_BEATPHASE_DEBUG").is_some() {
        eprintln!(
            "beatphase: on {:.1} off {:.1} high on {:.1} off {:.1} needs x{} bass {} moved {}",
            d.on, d.off, d.high_on, d.high_off, d.ratio, d.bass_only, d.moved
        );
    }
    d.moved
}

/// The evidence behind a beat-phase decision.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Diagnostics {
    /// Low-band rises on the beats and half a beat after them.
    pub on: f64,
    pub off: f64,
    /// High-band rises on the beats and half a beat after them.
    pub high_on: f64,
    pub high_off: f64,
    /// The offbeat/onbeat ratio the decision was compared against.
    pub ratio: f64,
    /// Whether the standard grid sits half a beat away.
    pub standard_half: bool,
    /// Whether the offbeat low rise looks like a bassline note.
    pub bass_only: bool,
    /// Whether the beats moved.
    pub moved: bool,
}

/// [`check`]'s evidence without moving the beats.
pub fn diagnose(audio: &Audio, standard: Option<&BeatGrid>, beats: &[f64]) -> Diagnostics {
    diagnose_with(audio, standard, beats, &Params::default())
}

/// [`check_with`]'s evidence without moving the beats.
pub fn diagnose_with(
    audio: &Audio,
    standard: Option<&BeatGrid>,
    beats: &[f64],
    params: &Params,
) -> Diagnostics {
    let Some(period) = period(beats) else {
        return Diagnostics::default();
    };
    let (low, high) = band_rises(audio, params);
    let half = period / 2.0;
    let (on, off) = on_off(&low, beats, half, params);
    let (high_on, high_off) = on_off(&high, beats, half, params);
    let standard_half = standard.is_some_and(|g| half_away(g, beats, params));
    let ratio = if standard_half {
        params.off_ratio_agreed
    } else {
        params.off_ratio
    };
    // A low-band off-beat rise the high band doesn't share is a bassline
    // note, not a kick, whether or not the standard grid agrees.
    let bass_only = standard.is_some() && high_off < params.high_share * high_on;
    let moved = off > ratio * on && off > 0.0 && !bass_only;
    Diagnostics {
        on,
        off,
        high_on,
        high_off,
        ratio,
        standard_half,
        bass_only,
        moved,
    }
}

/// Whether `beats` sit half a beat away from `grid`'s beats, throughout.
fn half_away(grid: &BeatGrid, beats: &[f64], params: &Params) -> bool {
    if grid.is_empty() || beats.is_empty() {
        return false;
    }
    let mut away: Vec<f64> = beats
        .iter()
        .map(|&b| {
            let n = grid.beat_at(b);
            (n - n.round()).abs()
        })
        .collect();
    let mut sorted = away.clone();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    away.retain(|a| (a - median).abs() < params.half_spread);
    median >= params.half_away && away.len() as f64 >= params.half_share * beats.len() as f64
}

/// The beats' period (seconds), from their median gap.
fn period(beats: &[f64]) -> Option<f64> {
    if beats.len() < 2 {
        return None;
    }
    let mut gaps: Vec<f64> = beats.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_by(f64::total_cmp);
    let p = gaps[gaps.len() / 2];
    (p > 0.0).then_some(p)
}

/// Counts samples into frames of `rate` a second on average. A frame
/// isn't always the same whole number of samples (44 100 / 200 isn't
/// whole), so frame `k` still starts at `k / rate` seconds over a long
/// track.
pub(crate) struct Frames {
    per_frame: f64,
    samples: u64,
    frames: u64,
    in_frame: usize,
}

impl Frames {
    pub(crate) fn new(sample_rate: u32, rate: f64) -> Self {
        Self {
            per_frame: f64::from(sample_rate) / rate,
            samples: 0,
            frames: 0,
            in_frame: 0,
        }
    }

    /// Counts one sample; at the end of a frame, the frame's length.
    pub(crate) fn tick(&mut self) -> Option<usize> {
        self.samples += 1;
        self.in_frame += 1;
        let end = ((self.frames + 1) as f64 * self.per_frame).round() as u64;
        if self.samples < end {
            return None;
        }
        self.frames += 1;
        Some(std::mem::take(&mut self.in_frame))
    }
}

/// A second-order low-pass filter (RBJ's cookbook), one sample at a time.
pub(crate) struct LowPass {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl LowPass {
    pub(crate) fn new(hz: f32, rate: f32) -> Self {
        let w = std::f32::consts::TAU * hz / rate;
        let alpha = w.sin() / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let cos = w.cos();
        let a0 = 1.0 + alpha;
        let b1 = (1.0 - cos) / a0;
        Self {
            b: [b1 / 2.0, b1, b1 / 2.0],
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }

    pub(crate) fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// Sums the strongest rises on the beats and half a beat after them.
fn on_off(rise: &[f32], beats: &[f64], half: f64, params: &Params) -> (f64, f64) {
    beats.iter().fold((0.0, 0.0), |(on, off), &b| {
        (
            on + rise_at(rise, b, params),
            off + rise_at(rise, b + half, params),
        )
    })
}

/// How sharply the low and high bands' levels rise, [`RATE`] frames a
/// second. A low-band rise only counts when the level then falls: a kick
/// decays quickly, a bass note stays up.
fn band_rises(audio: &Audio, params: &Params) -> (Vec<f32>, Vec<f32>) {
    let rate = audio.sample_rate as f32;
    let mut frames = Frames::new(audio.sample_rate, params.rate.max(1.0));
    let mut low = (
        LowPass::new(params.low_hz, rate),
        LowPass::new(params.low_hz, rate),
    );
    let mut mid = (
        LowPass::new(params.high_hz, rate),
        LowPass::new(params.high_hz, rate),
    );
    let (mut low_level, mut high_level) = (Vec::new(), Vec::new());
    let (mut low_sum, mut high_sum) = (0f32, 0f32);
    for chunk in audio.decoded_chunks() {
        for f in chunk {
            let x = (f[0] + f[1]) * 0.5;
            let l = low.1.run(low.0.run(x));
            let h = x - mid.1.run(mid.0.run(x));
            low_sum += l * l;
            high_sum += h * h;
            if let Some(len) = frames.tick() {
                low_level.push((low_sum / len as f32).sqrt());
                high_level.push((high_sum / len as f32).sqrt());
                low_sum = 0.0;
                high_sum = 0.0;
            }
        }
    }
    let decays = |i: usize| {
        let peak = low_level.get(i + 1).copied().unwrap_or(0.0);
        let after = low_level.get(i + 1 + params.decay).copied().unwrap_or(peak);
        after < params.decay_share * peak
    };
    let low = low_level
        .windows(2)
        .map(|w| (w[1] - w[0]).max(0.0))
        .enumerate()
        .map(|(i, r)| if decays(i) { r } else { 0.0 })
        .chain(std::iter::once(0.0))
        .collect();
    let high = high_level
        .windows(2)
        .map(|w| (w[1] - w[0]).max(0.0))
        .chain(std::iter::once(0.0))
        .collect();
    (low, high)
}

/// The strongest band rise within [`NEAR`] of `t`.
fn rise_at(rise: &[f32], t: f64, params: &Params) -> f64 {
    let rate = params.rate.max(1.0);
    let lo = ((t - params.near) * rate).floor().max(0.0) as usize;
    let hi = (((t + params.near) * rate).ceil().max(0.0) as usize).min(rise.len());
    rise[lo.min(hi)..hi]
        .iter()
        .fold(0f32, |m, &r| m.max(r))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 22050;
    const PERIOD: f64 = 0.5;
    const BEATS: usize = 128;

    fn add(frames: &mut [[f32; 2]], at: f64, len: usize, voice: impl Fn(f32) -> f32) {
        let start = (at * f64::from(SR)) as usize;
        for i in 0..len {
            let Some(f) = frames.get_mut(start + i) else {
                break;
            };
            let v = voice(i as f32 / SR as f32);
            f[0] += v;
            f[1] += v;
        }
    }

    /// A kick on every beat and a chord stab on every off-beat.
    fn off_beat_stabs() -> Audio {
        use std::f32::consts::TAU;
        let mut frames =
            vec![[0f32; 2]; (BEATS as f64 * PERIOD * f64::from(SR)) as usize + SR as usize];
        for i in 0..BEATS {
            let at = i as f64 * PERIOD;
            add(&mut frames, at, SR as usize / 10, |t| {
                0.8 * (TAU * 55.0 * t).sin() * (-t * 30.0).exp()
            });
            add(&mut frames, at + PERIOD / 2.0, SR as usize / 8, |t| {
                0.5 * ((TAU * 440.0 * t).sin() + (TAU * 660.0 * t).sin()) * (-t * 12.0).exp()
            });
        }
        Audio::from_frames(SR, frames)
    }

    /// A steady 4/4 track: a kick on every beat and a sustained bass note
    /// in the low band between the kicks.
    fn kick_with_bass_between() -> Audio {
        use std::f32::consts::TAU;
        let mut frames =
            vec![[0f32; 2]; (BEATS as f64 * PERIOD * f64::from(SR)) as usize + SR as usize];
        for i in 0..BEATS {
            let at = i as f64 * PERIOD;
            add(&mut frames, at, SR as usize / 10, |t| {
                0.8 * (TAU * 55.0 * t).sin() * (-t * 30.0).exp()
            });
            let bass = at + PERIOD / 2.0;
            add(&mut frames, bass, SR as usize / 5, |t| {
                1.1 * (TAU * 55.0 * t).sin() * (-t * 2.0).exp()
            });
        }
        Audio::from_frames(SR, frames)
    }

    /// A kick on every beat with a bass swell and a slightly quieter hat
    /// between kicks: the low band is much stronger off-beat while the high
    /// band is almost as strong there as on the beat.
    fn kick_with_offbeat_bass_and_hat() -> Audio {
        use std::f32::consts::TAU;
        let mut frames =
            vec![[0f32; 2]; (BEATS as f64 * PERIOD * f64::from(SR)) as usize + SR as usize];
        for i in 0..BEATS {
            let at = i as f64 * PERIOD;
            add(&mut frames, at, SR as usize / 10, |t| {
                0.8 * (TAU * 55.0 * t).sin() * (-t * 30.0).exp()
                    + 0.2 * (TAU * 1800.0 * t).sin() * (-t * 60.0).exp()
            });
            let off = at + PERIOD / 2.0;
            add(&mut frames, off, SR as usize / 10, |t| {
                1.4 * (TAU * 55.0 * t).sin() * (-t * 30.0).exp()
                    + 0.15 * (TAU * 1800.0 * t).sin() * (-t * 60.0).exp()
            });
        }
        Audio::from_frames(SR, frames)
    }

    fn grid(offset: f64) -> (Vec<f64>, Vec<f64>) {
        let beats: Vec<f64> = (0..BEATS).map(|i| i as f64 * PERIOD + offset).collect();
        let downbeats = beats.iter().step_by(4).copied().collect();
        (beats, downbeats)
    }

    #[test]
    fn beats_on_the_off_beat_move_onto_the_kick() {
        let audio = off_beat_stabs();
        // A tracker that followed the stabs.
        let (mut beats, mut downbeats) = grid(PERIOD / 2.0);
        assert!(check(&audio, None, &mut beats, &mut downbeats));
        assert!((beats[0] - PERIOD).abs() < 1e-9);
        assert!((downbeats[0] - PERIOD).abs() < 1e-9);
    }

    #[test]
    fn beats_on_the_kick_stay() {
        let audio = off_beat_stabs();
        let (mut beats, mut downbeats) = grid(0.0);
        let before = beats.clone();
        assert!(!check(&audio, None, &mut beats, &mut downbeats));
        assert_eq!(beats, before);
    }

    #[test]
    fn bass_between_kicks_keeps_the_beats_on_the_kick() {
        let audio = kick_with_bass_between();
        let (mut beats, mut downbeats) = grid(0.0);
        let before = beats.clone();
        assert!(!check(&audio, None, &mut beats, &mut downbeats));
        assert_eq!(beats, before);
    }

    #[test]
    fn a_standard_grid_agreeing_with_the_beats_blocks_a_swelling_offbeat_bass() {
        let audio = kick_with_offbeat_bass_and_hat();
        let (mut beats, mut downbeats) = grid(0.0);
        let before = beats.clone();
        let standard = BeatGrid::constant(120.0, 0.0);
        let d = diagnose(&audio, Some(&standard), &beats);
        assert!(d.off > 1.4 * d.on, "low off {} on {}", d.off, d.on);
        assert!(
            d.high_off > 0.8 * d.high_on && d.high_off < d.high_on,
            "high off {} on {}",
            d.high_off,
            d.high_on
        );
        assert!(d.bass_only, "high off {} on {}", d.high_off, d.high_on);
        assert!(!check(&audio, Some(&standard), &mut beats, &mut downbeats));
        assert_eq!(beats, before);
    }

    #[test]
    fn a_standard_grid_agreeing_with_the_beats_blocks_a_high_less_rise() {
        let audio = kick_with_offbeat_bass_and_hat();
        let (mut beats, mut downbeats) = grid(0.0);
        let before = beats.clone();
        let standard = BeatGrid::constant(120.0, 0.0);
        let d = diagnose(&audio, Some(&standard), &beats);
        assert!(d.off > d.ratio * d.on, "low off {} on {}", d.off, d.on);
        assert!(
            d.high_off < d.high_on,
            "high off {} on {}",
            d.high_off,
            d.high_on
        );
        assert!(d.bass_only, "high off {} on {}", d.high_off, d.high_on);
        assert!(!check(&audio, Some(&standard), &mut beats, &mut downbeats));
        assert_eq!(beats, before);
    }

    #[test]
    fn a_standard_grid_half_a_beat_away_does_not_bypass_the_high_band_guard() {
        let audio = kick_with_offbeat_bass_and_hat();
        let (mut beats, mut downbeats) = grid(0.0);
        let before = beats.clone();
        let standard = BeatGrid::constant(120.0, PERIOD / 2.0);
        let d = diagnose(&audio, Some(&standard), &beats);
        assert!(d.standard_half);
        assert!(d.bass_only, "high off {} on {}", d.high_off, d.high_on);
        assert!(!check(&audio, Some(&standard), &mut beats, &mut downbeats));
        assert_eq!(beats, before);
    }

    #[test]
    fn the_standard_grid_half_a_beat_away_is_seen() {
        let (beats, _) = grid(PERIOD / 2.0);
        assert!(half_away(
            &BeatGrid::constant(120.0, 0.0),
            &beats,
            &Params::default()
        ));
        let (beats, _) = grid(0.0);
        assert!(!half_away(
            &BeatGrid::constant(120.0, 0.0),
            &beats,
            &Params::default()
        ));
    }
}

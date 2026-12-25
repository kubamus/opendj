//! Neural beat and downbeat detection with Beat This! (Foscarin, Schlüter
//! and Widmer, ISMIR 2024; MIT licence), run through the `beat-this` crate
//! on its pure-Rust runtime.
//!
//! The DSP analysis gives a track its tempo and a first grid within a
//! second or so; this runs after it, finds each beat and downbeat, and fits
//! the grid again through them (see [`crate::gridfit`]), so bar 1 lands on
//! a downbeat. Its two model files are downloaded the first time they are
//! needed, as the stem models are; without them the DSP grid stays.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use beat_this::{BeatThis, RtenRuntime, Runtime};

use crate::analysis::{tag_tempo, Analysis, TempoHint};
use crate::beats::{clean_downbeats, BeatGrid};
use crate::gridfit::{self, GridMode};
use crate::separation::model_or_fetch;
use crate::track::{Audio, Waveform};
use crate::{barphase, beatphase};

/// Meters considered when the audio's beat pattern picks the bar length.
/// Autocorrelation runs to twice this so a two-bar repeat can still show the
/// bar length when consecutive bars alternate.
const MAX_METER: usize = 12;
/// Low-band weight in the meter's onset correlation: the kick and bass
/// often mark a half-bar or a pulse against the bar (polymeter), so the
/// mid and high accents carry the meter and the low band only half counts.
const LOW_WEIGHT: f64 = 0.5;
/// How strong a period the audio must repeat at before it names a meter.
const MIN_AC: f64 = 0.2;
/// A meter is a strong period when its correlation is at least this share
/// of the strongest one (multiples of the bar can correlate strongly too).
const FUNDAMENTAL: f64 = 0.7;
/// Low-band onset contrast (in deviations) needed to pick the bar phase
/// from the audio; below it the longer bar-change novelty picks the phase.
const PHASE_CONTRAST: f64 = 0.35;
/// Share of downbeat spans that must agree on a meter for clean downbeats
/// to set it without listening to the beat pattern.
const DOWNBEAT_TRUST: f64 = 0.85;
/// Plausible bar lengths in seconds: a meter that puts a bar outside this
/// range is a half-bar or an over-counted pattern on the beat grid.
const MIN_BAR_SECONDS: f64 = 1.2;
const MAX_BAR_SECONDS: f64 = 6.0;
/// Stronger audio period needed when clean downbeats point at two or four
/// beats, so a noisy pattern does not overrule a four-beat bar.
const MIN_GAP_AC: f64 = 0.5;

/// How near a beat a downbeat must be to align with the fitted meter.
const ALIGN_BEAT_TOLERANCE: f64 = 0.25;

/// The log-mel front end Beat This! runs on.
pub const MEL: &str = "beat-this-mel.onnx";
/// The small beat model (2M parameters).
pub const SMALL: &str = "beat-this-small.onnx";

/// Each model file and its SHA-256, as the `stem-models` release of openDJ
/// has them (`.github/workflows/stem-models.yml`).
pub const MODELS: [(&str, &str); 2] = [
    (
        MEL,
        "fdd59e65c515331308e4c8841edf99972deca646bdf6197744c2a5b7755e3de9",
    ),
    (
        SMALL,
        "a5f8d39d989f31859454ba27afe61c5317ca95e4d9373e6853e5361b8937172f",
    ),
];

static ENABLED: AtomicBool = AtomicBool::new(true);
/// The models couldn't be had (no network, say): stop trying until Beat
/// This! is turned on again, so each track isn't decoded again for nothing.
static UNAVAILABLE: AtomicBool = AtomicBool::new(false);

/// Whether tracks get their beats from Beat This!, unless changed with
/// [`set_enabled`].
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Sets whether tracks analysed from now on get their beats from Beat This!.
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
    UNAVAILABLE.store(false, Ordering::Relaxed);
}

/// Whether `analysis` should be refined with [`refine`]: it has a tempo, and
/// its beats came from the DSP analysis while Beat This! is on.
pub fn wanted(analysis: &Analysis) -> bool {
    enabled()
        && !UNAVAILABLE.load(Ordering::Relaxed)
        && !analysis.neural_beats
        && analysis.bpm > 0.0
}

/// Beat and downbeat times (seconds) in the decoded `audio`.
fn detect(audio: &Audio) -> Result<(Vec<f64>, Vec<f64>), String> {
    // Loaded once; one track at a time.
    type Model = <RtenRuntime as Runtime>::Model;
    static TRACKER: Mutex<Option<BeatThis<Model>>> = Mutex::new(None);
    let mut tracker = TRACKER.lock().unwrap_or_else(|e| e.into_inner());
    if tracker.is_none() {
        let loaded = model_or_fetch(MEL, &MODELS).and_then(|mel| {
            let small = model_or_fetch(SMALL, &MODELS)?;
            BeatThis::new(&RtenRuntime, &mel, &small).map_err(|e| e.to_string())
        });
        match loaded {
            Ok(bt) => *tracker = Some(bt),
            Err(e) => {
                UNAVAILABLE.store(true, Ordering::Relaxed);
                return Err(e);
            }
        }
    }
    crate::background::lower_rten_priority();
    let bt = tracker.as_mut().unwrap();
    let mut stream = bt.stream(audio.sample_rate).map_err(|e| e.to_string())?;
    let mut mono = Vec::new();
    for chunk in audio.decoded_chunks() {
        mono.clear();
        mono.extend(chunk.iter().map(|f| (f[0] + f[1]) * 0.5));
        stream.push(&mono).map_err(|e| e.to_string())?;
    }
    let found = stream.finish().map_err(|e| e.to_string())?;
    let secs = |v: Vec<f32>| v.into_iter().map(f64::from).collect();
    Ok((secs(found.beats), secs(found.downbeats)))
}

/// Gives `analysis` the grid Beat This!'s beats and downbeats fit, at the
/// tempo of those beats folded into the BPM range (the DSP tempo can be
/// far off on slow, soft music, so it isn't used); the range is the
/// track's genre's when it has a known one. A tempo from tags (in `hint`,
/// as [`crate::analysis::analyse`] takes it) stays steady, with bar 1
/// moved onto a downbeat, unless the hint asks for a Flexible grid. When
/// the downbeats split between places in the bar, [`barphase::settle`]
/// picks one by where the sections change. The beats are kept in
/// `analysis`, for [`refit`].
pub fn refine(
    analysis: &mut Analysis,
    audio: &Audio,
    hint: impl Into<TempoHint>,
) -> Result<(), String> {
    refine_with_beats(analysis, audio, hint).map(|_| ())
}

/// Runs [`refine`], also returning Beat This!'s beats and downbeats (seconds)
/// as the network found them, before phase checks and the grid fit, for
/// benchmarks.
pub fn refine_with_beats(
    analysis: &mut Analysis,
    audio: &Audio,
    hint: impl Into<TempoHint>,
) -> Result<(Vec<f64>, Vec<f64>), String> {
    let (mut beats, mut downbeats) = detect(audio)?;
    let raw = (beats.clone(), downbeats.clone());
    beatphase::check(audio, Some(&analysis.grid), &mut beats, &mut downbeats);
    analysis.beats = beats;
    analysis.downbeats = downbeats.clone();
    analysis.neural_beats = true;
    let hint = hint.into();
    let measured = measure(Some(audio), &analysis.waveform, &analysis.beats, &downbeats);
    let meter = measured.meter;
    fit(analysis, audio.duration(), hint.clone(), measured)?;
    if analysis.grid_unsure && barphase::settle(audio, &analysis.grid, &mut downbeats) {
        let measured = Measured {
            downbeats: downbeats.clone(),
            raw_downbeats: downbeats,
            meter,
            phase_time: None,
        };
        fit(analysis, audio.duration(), hint, measured)?;
    }
    Ok(raw)
}

/// Fits `analysis`'s grid again from the beats [`refine`] kept, in the
/// hint's mode, without listening again; an error when there are none.
pub fn refit(
    analysis: &mut Analysis,
    duration: f64,
    hint: impl Into<TempoHint>,
) -> Result<(), String> {
    let raw_bpm = tempo(&analysis.beats);
    let cleaned = clean_downbeats(&analysis.beats, &analysis.downbeats, raw_bpm);
    let trusted = trusted_meter(&analysis.beats, &analysis.downbeats, &cleaned, raw_bpm);
    let (meter, phase_time) = match trusted {
        Some(meter) => (meter, None),
        None if !analysis.grid.is_empty() => (
            analysis.grid.beats_per_bar(),
            grid_phase_time(&analysis.grid, &analysis.beats),
        ),
        None => (4.0, None),
    };
    let measured = Measured {
        downbeats: cleaned,
        raw_downbeats: analysis.downbeats.clone(),
        meter,
        phase_time,
    };
    fit(analysis, duration, hint.into(), measured)
}

/// What fitting a grid needs to know about the meter and bar phase.
struct Measured {
    /// Downbeats with duplicates and dense detections cleaned out, for
    /// fitting and the trust check.
    downbeats: Vec<f64>,
    /// The tracker's downbeats before cleaning, for aligning one per bar
    /// on the fitted grid without losing bars.
    raw_downbeats: Vec<f64>,
    meter: f64,
    /// A moment near a bar line when the audio beat pattern picked the
    /// phase instead of clean downbeats.
    phase_time: Option<f64>,
}

/// Cleans the downbeats, then reads the meter and bar phase: from clean
/// downbeats when they agree on a whole number of beats, otherwise from
/// the audio's repeating beat pattern (with the downbeats ignored when
/// they are dense or split).
fn measure(
    audio: Option<&Audio>,
    waveform: &Waveform,
    beats: &[f64],
    downbeats: &[f64],
) -> Measured {
    let raw_bpm = tempo(beats);
    let cleaned = clean_downbeats(beats, downbeats, raw_bpm);
    if let Some(meter) = trusted_meter(beats, downbeats, &cleaned, raw_bpm) {
        let fit_downbeats = if (meter - 4.0).abs() < 1e-6 {
            downbeats.to_vec()
        } else {
            cleaned
        };
        return Measured {
            downbeats: fit_downbeats,
            raw_downbeats: downbeats.to_vec(),
            meter,
            phase_time: None,
        };
    }
    if let (Some(audio), Some(fitted)) = (
        audio,
        gridfit::fit_mode_bars(beats, None, raw_bpm, GridMode::Auto, 4.0),
    ) {
        let grid = &fitted.grid;
        if let Some((meter, phase, score)) = infer_audio_meter(audio, waveform, grid) {
            let Some(meter) = usable_audio_meter(beats, downbeats, raw_bpm, meter, score) else {
                return Measured {
                    downbeats: downbeats.to_vec(),
                    raw_downbeats: downbeats.to_vec(),
                    meter: 4.0,
                    phase_time: None,
                };
            };
            let first = grid.beat_at(0.0).ceil() as i64;
            let phase_index = first + (phase as i64 - first).rem_euclid(meter as i64);
            return Measured {
                downbeats: cleaned,
                raw_downbeats: downbeats.to_vec(),
                meter: meter as f64,
                phase_time: Some(grid.seconds_at(phase_index as f64)),
            };
        }
    }
    Measured {
        meter: 4.0,
        downbeats: downbeats.to_vec(),
        raw_downbeats: downbeats.to_vec(),
        phase_time: None,
    }
}

/// The most common whole-beat gap between cleaned downbeats, even when it is
/// not trusted enough to set the meter outright; None when no gap holds at
/// least half the spans. A 4 from this is enough to overrule a doubled or
/// wrong audio meter (8/9 on a four-beat track).
fn downbeat_gap_meter(beats: &[f64], downbeats: &[f64], bpm: f64) -> Option<f64> {
    if bpm <= 0.0 || beats.len() < 2 || downbeats.len() < 2 {
        return None;
    }
    let period = 60.0 / median_tempo(beats);
    let cleaned = clean_downbeats(beats, downbeats, 60.0 / period);
    let mut spans: Vec<i64> = cleaned
        .windows(2)
        .filter_map(|w| {
            let n = ((w[1] - w[0]) / period).round() as i64;
            (2..=16).contains(&n).then_some(n)
        })
        .collect();
    if spans.is_empty() {
        return None;
    }
    spans.sort_unstable();
    let median = spans[spans.len() / 2];
    let same = spans.iter().filter(|&&n| n == median).count() as f64;
    (same / spans.len() as f64 >= 0.5).then_some(median as f64)
}

/// Whether a meter puts the bar in a plausible musical length at `bpm`.
fn meter_fits_tempo(meter: f64, bpm: f64) -> bool {
    let bar = meter * 60.0 / bpm;
    bpm > 0.0 && (MIN_BAR_SECONDS..=MAX_BAR_SECONDS).contains(&bar)
}

/// Keeps the audio meter when its bar length is plausible, it is at least
/// three beats (DJ grids read two-beat patterns such as dembow as four), and
/// it is not an implausible 8 or higher while most clean downbeats sit two or
/// four beats apart: a doubled four-beat bar or a meter read against the wrong
/// grid tempo defaults back to four.
fn usable_audio_meter(
    beats: &[f64],
    downbeats: &[f64],
    bpm: f64,
    meter: usize,
    score: f64,
) -> Option<usize> {
    let gap = downbeat_gap_meter(beats, downbeats, bpm);
    let suspicious = matches!(gap, Some(2.0 | 4.0));
    if meter < 3
        || !meter_fits_tempo(meter as f64, bpm)
        || suspicious && (meter > 7 || score < MIN_GAP_AC)
    {
        None
    } else {
        Some(meter)
    }
}

/// The meter when the cleaned downbeats mostly agree on one downbeat gap
/// AND are not so dense that they are mostly false detections.
fn trusted_meter(beats: &[f64], downbeats: &[f64], cleaned: &[f64], bpm: f64) -> Option<f64> {
    if bpm <= 0.0 || cleaned.len() < 4 || downbeats.len() * 2 > beats.len() {
        return None;
    }
    let period = 60.0 / bpm;
    let mut spans: Vec<i64> = cleaned
        .windows(2)
        .filter_map(|w| {
            let n = ((w[1] - w[0]) / period).round() as i64;
            (2..=16).contains(&n).then_some(n)
        })
        .collect();
    let windows = cleaned.len() - 1;
    if spans.len() * 4 < windows * 3 {
        return None;
    }
    spans.sort_unstable();
    let median = spans[spans.len() / 2];
    let same = spans.iter().filter(|&&n| n == median).count() as f64;
    let meter = median as f64;
    (same / spans.len() as f64 >= DOWNBEAT_TRUST && meter_fits_tempo(meter, bpm)).then_some(meter)
}

/// Reads a repeating bar length and phase from the waveform's low, mid and
/// high band levels on a beat grid fitted to the tracker's beats. Onsets
/// (rises from beat to beat) emphasize the accented beats; the meter is the
/// shortest strong period of that onset pattern, and the phase is where the
/// low band's onsets concentrate (falling back to the longer bar-change
/// novelty when the onset accents are flat).
fn infer_audio_meter(
    audio: &Audio,
    waveform: &Waveform,
    grid: &BeatGrid,
) -> Option<(usize, usize, f64)> {
    let finest = waveform.levels.first()?;
    if finest.is_empty() || waveform.bins_per_second <= 0.0 {
        return None;
    }
    let duration = finest.len() as f64 / waveform.bins_per_second;
    let first = grid.beat_at(0.0).ceil() as i64;
    let last = grid.beat_at(duration).floor() as i64;
    let n = (last - first).max(0) as usize;
    if n < 16 {
        return None;
    }
    let bps = waveform.bins_per_second;
    let slice = |s: f64| ((s * bps).max(0.0) as usize).min(finest.len());
    let mut onsets: Vec<[f64; 3]> = Vec::with_capacity(n);
    let mut prev = [0.0f64; 3];
    for i in 0..n {
        let t0 = grid.seconds_at((first + i as i64) as f64);
        let t1 = grid.seconds_at((first + i as i64 + 1) as f64);
        let (a0, b0) = (slice(t0), slice(t1));
        let mut sum = [0.0f64; 3];
        let f = if b0 > a0 {
            for bin in &finest[a0..b0] {
                for (k, s) in sum.iter_mut().enumerate() {
                    *s += (bin[4 + k] as f64 / 255.0).powi(2);
                }
            }
            let len = (b0 - a0) as f64;
            std::array::from_fn(|k| (sum[k] / len + 1e-9).ln())
        } else {
            [0.0; 3]
        };
        onsets.push(std::array::from_fn(|k| (f[k] - prev[k]).max(0.0)));
        prev = f;
    }
    for k in 0..3 {
        let len = onsets.len().max(1) as f64;
        let mean = onsets.iter().map(|v| v[k]).sum::<f64>() / len;
        let var = onsets.iter().map(|v| (v[k] - mean).powi(2)).sum::<f64>() / len;
        let sd = var.sqrt().max(1e-9);
        for v in onsets.iter_mut() {
            v[k] = (v[k] - mean) / sd;
        }
    }
    let (meter, score) = meter_from_onsets(&onsets)?;
    let mut phase_scores = vec![0.0f64; meter];
    let mut counts = vec![0usize; meter];
    for (i, onset) in onsets.iter().enumerate() {
        let p = ((first + i as i64).rem_euclid(meter as i64)) as usize;
        phase_scores[p] += onset[0];
        counts[p] += 1;
    }
    let means: Vec<f64> = phase_scores
        .iter()
        .zip(&counts)
        .map(|(s, &c)| s / c.max(1) as f64)
        .collect();
    let min = means.iter().copied().fold(f64::INFINITY, f64::min);
    let max = means.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let argmax = |scores: &[f64]| {
        scores
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map_or(0, |(p, _)| p)
    };
    let phase = if max - min >= PHASE_CONTRAST {
        argmax(&means)
    } else {
        let novelty = barphase::phase_scores(audio, grid, meter);
        if novelty.iter().any(|&s| s > 0.0) {
            argmax(&novelty)
        } else {
            0
        }
    };
    Some((meter, phase, score))
}

/// The shortest strong period of `onsets` (standardised rises per beat and
/// low/mid/high band), in 2..=MAX_METER beats. A meter above half
/// `MAX_METER` may be supported by its two-bar repeat when consecutive bars
/// alternate; the low band counts half as much (see [`LOW_WEIGHT`]).
fn meter_from_onsets(onsets: &[[f64; 3]]) -> Option<(usize, f64)> {
    let n = onsets.len();
    let ac = |lag: usize| -> f64 {
        let count = n.saturating_sub(lag);
        if count < 16 {
            return 0.0;
        }
        let dots: f64 = (0..count)
            .map(|i| {
                let (a, b) = (onsets[i], onsets[i + lag]);
                LOW_WEIGHT * a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
            })
            .sum();
        dots / count as f64
    };
    let an = (2..=MAX_METER)
        .map(|m| {
            let one = ac(m);
            let two = if 2 * m > MAX_METER {
                ac(2 * m)
            } else {
                f64::NEG_INFINITY
            };
            (m, one.max(two))
        })
        .collect::<Vec<_>>();
    let (_, max) = an.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1))?;
    if max < MIN_AC {
        return None;
    }
    let strong = FUNDAMENTAL * max;
    an.iter()
        .find(|&&(m, score)| {
            score >= strong
                && score >= MIN_AC
                && (n.saturating_sub(2 * m) < 16 || ac(2 * m) >= strong)
        })
        .copied()
}

/// Fits `analysis`'s grid from its beats using the measured meter and phase.
fn fit(
    analysis: &mut Analysis,
    duration: f64,
    hint: TempoHint,
    measured: Measured,
) -> Result<(), String> {
    if analysis.beats.is_empty() {
        return Err("no beats kept to fit a grid from".into());
    }
    let downbeats = &measured.downbeats;
    let (beats, bpm, meter) = fit_beats(
        analysis.beats.clone(),
        downbeats,
        hint.range(),
        measured.meter,
    );
    let fitted = gridfit::fit_mode_bars_phase(
        &beats,
        Some(downbeats),
        bpm,
        hint.mode,
        meter,
        measured.phase_time,
    )
    .ok_or("too few beats to fit a grid")?;
    let grid = match tag_tempo(hint.bpm) {
        Some(bpm) if hint.mode != GridMode::Flexible => {
            BeatGrid::constant(bpm, fitted.grid.markers()[0].seconds)
        }
        _ => fitted.grid,
    };
    let grid = grid.with_beats_per_bar(meter);
    let downbeats = align_downbeats(&grid, &measured.raw_downbeats);
    analysis.bpm = grid.main_bpm(duration);
    analysis.first_beat = grid.first_beat();
    analysis.grid = grid;
    analysis.downbeats = downbeats;
    analysis.grid_unsure = fitted.unsure;
    analysis.grid_mode = hint.mode;
    Ok(())
}

/// Fits the tracker's beats into the tempo range without halving an odd
/// meter's bar into a fraction: folding a 5-beat bar to half tempo would
/// leave 2.5 beats per bar, so an odd meter keeps its actual beats even
/// when the tempo is above the range.
fn fit_beats(
    beats: Vec<f64>,
    downbeats: &[f64],
    range: (f64, f64),
    meter: f64,
) -> (Vec<f64>, f64, f64) {
    let raw_bpm = if (meter - 4.0).abs() < 1e-6 {
        median_tempo(&beats)
    } else {
        tempo(&beats)
    };
    if raw_bpm <= 0.0 {
        return (beats, raw_bpm, meter);
    }
    let out_of_range = raw_bpm > range.1 || raw_bpm < range.0;
    let even = (meter.round() as i64).rem_euclid(2) == 0;
    let adjusted = if raw_bpm > range.1 {
        meter / 2.0
    } else {
        meter * 2.0
    };
    if out_of_range && even && (2.0..=16.0).contains(&adjusted) && adjusted.fract().abs() < 1e-6 {
        let (folded, bpm) = in_range(beats, downbeats, range);
        (folded, bpm, adjusted)
    } else {
        (beats, raw_bpm, meter)
    }
}

/// Keeps the detected downbeats that sit on the fitted grid's bar lines,
/// one per bar, snapped to the table; nearest duplicates disappear.
fn align_downbeats(grid: &BeatGrid, downbeats: &[f64]) -> Vec<f64> {
    let meter = grid.beats_per_bar().round().max(1.0) as i64;
    let mut found: std::collections::BTreeMap<i64, (f64, f64)> = std::collections::BTreeMap::new();
    for &d in downbeats {
        let n = grid.beat_at(d);
        if (n - n.round()).abs() > ALIGN_BEAT_TOLERANCE {
            continue;
        }
        let ni = n.round() as i64;
        if ni.rem_euclid(meter) != 0 {
            continue;
        }
        let bar = ni.div_euclid(meter);
        let snapped = grid.seconds_at(ni as f64);
        let distance = (d - snapped).abs();
        match found.get(&bar) {
            Some(&(old, _)) if old <= distance => {}
            _ => {
                found.insert(bar, (distance, snapped));
            }
        }
    }
    found.into_values().map(|(_, t)| t).collect()
}

/// A time on a bar line of `grid` near the first kept beat, for refitting
/// without listening when the stored downbeats cannot vote for it.
fn grid_phase_time(grid: &BeatGrid, beats: &[f64]) -> Option<f64> {
    let first = *beats.first()?;
    if grid.is_empty() {
        return None;
    }
    let meter = grid.beats_per_bar().round().max(1.0) as i64;
    let n = grid.beat_at(first).round() as i64;
    let down = n - n.rem_euclid(meter);
    let bar = if n - down <= meter - (n - down) {
        down
    } else {
        down + meter
    };
    Some(grid.seconds_at(bar as f64))
}

/// The tempo of `beats` (from a lower-middle gap, so missed beats that
/// double a gap do not stretch the tempo).
fn tempo(beats: &[f64]) -> f64 {
    let mut gaps: Vec<f64> = beats.windows(2).map(|w| w[1] - w[0]).collect();
    if gaps.is_empty() {
        return 0.0;
    }
    let mid = gaps.len() * 2 / 5;
    60.0 / *gaps.select_nth_unstable_by(mid, f64::total_cmp).1
}

/// The tempo of `beats` from their median gap, as the grid fit uses.
fn median_tempo(beats: &[f64]) -> f64 {
    let mut gaps: Vec<f64> = beats.windows(2).map(|w| w[1] - w[0]).collect();
    if gaps.is_empty() {
        return 0.0;
    }
    let mid = gaps.len() / 2;
    60.0 / *gaps.select_nth_unstable_by(mid, f64::total_cmp).1
}

/// The tempo of `beats` (from the median gap) and the beats at that tempo,
/// halved or doubled into `range`: halving keeps the beats that fall on
/// more downbeats, doubling adds one between each two.
fn in_range(mut beats: Vec<f64>, downbeats: &[f64], (lo, hi): (f64, f64)) -> (Vec<f64>, f64) {
    let mut bpm = tempo(&beats);
    // Twice is enough for any range at least an octave wide.
    for _ in 0..2 {
        if bpm > hi {
            let on_downbeat = |&b: &f64| downbeats.iter().any(|d| (d - b).abs() < 0.07);
            let odd = beats
                .iter()
                .skip(1)
                .step_by(2)
                .filter(|b| on_downbeat(b))
                .count();
            let even = beats.iter().step_by(2).filter(|b| on_downbeat(b)).count();
            beats = beats
                .into_iter()
                .skip(usize::from(odd > even))
                .step_by(2)
                .collect();
        } else if bpm > 0.0 && bpm < lo {
            let mids: Vec<f64> = beats.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect();
            beats.extend(mids);
            beats.sort_by(f64::total_cmp);
        } else {
            break;
        }
        bpm = tempo(&beats);
    }
    (beats, bpm)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::analyse;
    use crate::fixtures;
    use crate::synth;

    #[test]
    fn folds_the_beats_tempo_into_the_range() {
        let at = |bpm: f64, n: usize| {
            (0..n)
                .map(|k| 0.3 + k as f64 * 60.0 / bpm)
                .collect::<Vec<_>>()
        };
        let (beats, bpm) = in_range(at(67.2, 100), &[], (60.0, 180.0));
        assert_eq!(beats.len(), 100);
        assert!((bpm - 67.2).abs() < 0.01, "{bpm}");
        // Too fast: every other beat, the ones on downbeats.
        let fast = at(200.0, 100);
        let downbeats: Vec<f64> = fast.iter().skip(1).step_by(8).copied().collect();
        let (beats, bpm) = in_range(fast.clone(), &downbeats, (60.0, 180.0));
        assert!((bpm - 100.0).abs() < 0.01, "{bpm}");
        assert_eq!(beats[0], fast[1]);
        // Too slow: a beat between each two.
        let (beats, bpm) = in_range(at(62.0, 50), &[], (70.0, 180.0));
        assert!((bpm - 124.0).abs() < 0.01, "{bpm}");
        assert_eq!(beats.len(), 99);
    }

    /// Runs only where the models are in `OPENDJ_MODELS` (they aren't
    /// downloaded in tests).
    #[test]
    fn puts_bar_one_on_a_downbeat() {
        if MODELS
            .iter()
            .any(|(n, _)| crate::separation::model(n).is_none())
        {
            eprintln!("skipped: no Beat This! models in OPENDJ_MODELS");
            return;
        }
        let audio = synth::render_with(124.0, 0.3, 40.0, 7);
        let mut a = analyse(&audio, None);
        let raw = refine_with_beats(&mut a, &audio, None).unwrap();
        assert!(!raw.0.is_empty());
        assert!(!raw.1.is_empty());
        assert!(a.neural_beats);
        assert!(!a.grid.is_dynamic(), "{:?}", a.grid);
        assert!((a.bpm - 124.0).abs() < 0.1, "{}", a.bpm);
        let beat = 60.0 / 124.0;
        let off = (a.first_beat - 0.3).rem_euclid(beat);
        assert!(off.min(beat - off) < 0.03, "first beat {}", a.first_beat);
    }

    fn grid_beat(fixture: &fixtures::Fixture) -> (f64, f64) {
        let bar = fixture.meter as f64 * 60.0 / fixture.bpm;
        (bar, 60.0 / fixture.bpm)
    }

    #[test]
    fn split_four_beat_downbeats_overrule_doubled_or_wrong_audio_meters() {
        let period = 0.5;
        let beats: Vec<f64> = (0..128).map(|k| k as f64 * period).collect();
        let bpm = 60.0 / period;
        // Like a four-beat track whose tracker also marks beat 3 on some bars:
        // four still leads, but not enough to pass the trust threshold.
        let mut downbeats = Vec::new();
        for bar in 0..16 {
            let at = bar as f64 * 4.0 * period;
            downbeats.push(at);
            if bar % 4 == 0 && bar < 15 {
                downbeats.push(at + 2.0 * period);
            }
        }
        let cleaned = clean_downbeats(&beats, &downbeats, bpm);
        assert_eq!(trusted_meter(&beats, &downbeats, &cleaned, bpm), None);
        assert_eq!(downbeat_gap_meter(&beats, &downbeats, bpm), Some(4.0));
        // A doubled four-beat bar or a wrong-tempo nine falls back to four;
        // a genuine odd meter is kept.
        assert_eq!(usable_audio_meter(&beats, &downbeats, bpm, 8, 1.0), None);
        assert_eq!(usable_audio_meter(&beats, &downbeats, bpm, 9, 1.0), None);
        assert_eq!(usable_audio_meter(&beats, &downbeats, bpm, 7, 1.0), Some(7));
        assert_eq!(usable_audio_meter(&beats, &downbeats, bpm, 5, 1.0), Some(5));
        // A noisy pattern does not overrule the four-beat downbeats.
        assert_eq!(usable_audio_meter(&beats, &downbeats, bpm, 5, 0.3), None);
        // Dense half-bar downbeats (2-beat gaps) are likewise a four-beat
        // track with split detections, not an eight-beat meter.
        let mut half = Vec::new();
        for bar in 0..16 {
            let at = bar as f64 * 4.0 * period;
            half.push(at);
            if bar < 8 {
                half.push(at + 2.0 * period);
            }
        }
        assert_eq!(downbeat_gap_meter(&beats, &half, bpm), Some(2.0));
        assert_eq!(usable_audio_meter(&beats, &half, bpm, 8, 1.0), None);
        // A two-beat bar is too short at 120 BPM, and a measured two-beat
        // meter always falls back to four, even at tempos where its bar would
        // fit.
        assert_eq!(usable_audio_meter(&beats, &half, bpm, 2, 1.0), None);
        assert_eq!(usable_audio_meter(&beats, &half, 70.0, 2, 1.0), None);
        let halves: Vec<f64> = beats.iter().step_by(2).copied().collect();
        let clean = clean_downbeats(&beats, &halves, bpm);
        assert_eq!(trusted_meter(&beats, &halves, &clean, bpm), None);
    }

    #[test]
    fn dembow_two_beat_meter_falls_back_to_four() {
        // Dembow-96 repeats its snare every two beats at 96 BPM, where a
        // two-beat bar (1.25 s) passes the bar length limit. The measured
        // audio meter of two must still leave the grid at four.
        let period = 60.0 / 96.0;
        let beats: Vec<f64> = (0..128).map(|k| k as f64 * period).collect();
        let downbeats: Vec<f64> = beats.iter().copied().step_by(2).collect();
        assert_eq!(downbeat_gap_meter(&beats, &downbeats, 96.0), Some(2.0));
        assert_eq!(usable_audio_meter(&beats, &downbeats, 96.0, 2, 1.0), None);
        // Through the full measurement path, dense downbeats skip the trust
        // check, the audio pattern measures two, and the grid gets four.
        let fixture = fixtures::odd_meter(2, 96.0, 16);
        let analysed = analyse(&fixture.audio, Some(fixture.bpm));
        let measured = measure(
            Some(&fixture.audio),
            &analysed.waveform,
            &fixture.beats,
            &fixture.beats,
        );
        assert_eq!(measured.meter, 4.0);
        assert_eq!(measured.phase_time, None);
    }

    #[test]
    fn clean_downbeats_drops_duplicates_and_dense_splits() {
        let period = 0.5;
        let beats: Vec<f64> = (0..64).map(|k| k as f64 * period).collect();
        // True four-beat bars with a duplicate and a split detection on
        // every bar: only one clean downbeat per bar survives.
        let mut downbeats = Vec::new();
        for bar in 0..16 {
            let at = bar as f64 * 4.0 * period;
            downbeats.extend([at, at + 0.01, at + period]);
        }
        let clean = clean_downbeats(&beats, &downbeats, 120.0);
        assert_eq!(clean.len(), 16);
        for (i, &d) in clean.iter().enumerate() {
            assert!((d - i as f64 * 2.0).abs() < 1e-9, "{d}");
        }
        // Dense downbeats on every beat are thinned before meter use.
        let dense = clean_downbeats(&beats, &beats, 120.0);
        assert!(dense.len() * 2 <= beats.len());
        assert!(dense.windows(2).all(|w| w[1] - w[0] >= 0.75));
    }

    #[test]
    fn trusted_downbeats_find_four_but_dense_ones_do_not() {
        let period = 0.5;
        let beats: Vec<f64> = (0..128).map(|k| k as f64 * period).collect();
        let downbeats: Vec<f64> = beats.iter().step_by(4).copied().collect();
        let cleaned = clean_downbeats(&beats, &downbeats, 120.0);
        assert_eq!(
            trusted_meter(&beats, &downbeats, &cleaned, 120.0),
            Some(4.0)
        );
        let dense = beats.clone();
        let cleaned = clean_downbeats(&beats, &dense, 120.0);
        assert_eq!(trusted_meter(&beats, &dense, &cleaned, 120.0), None);
    }

    #[test]
    fn audio_meter_finds_fixture_meter_despite_dense_downbeats() {
        for (expected, fixture) in [
            (4, fixtures::odd_meter(4, 120.0, 16)),
            (5, fixtures::odd_meter(5, 120.0, 16)),
            (7, fixtures::odd_meter(7, 120.0, 16)),
        ] {
            let analysed = analyse(&fixture.audio, Some(fixture.bpm));
            let prefit =
                gridfit::fit_mode_bars(&fixture.beats, None, fixture.bpm, GridMode::Auto, 4.0)
                    .unwrap();
            let (meter, phase, _score) =
                infer_audio_meter(&fixture.audio, &analysed.waveform, &prefit.grid).unwrap();
            assert_eq!(meter, expected);
            let first = prefit.grid.beat_at(0.0).ceil() as i64;
            let phase_index = first + (phase as i64 - first).rem_euclid(meter as i64);
            let phase_time = prefit.grid.seconds_at(phase_index as f64);
            let (bar, _) = grid_beat(&fixture);
            assert!(
                (phase_time / bar - (phase_time / bar).round()).abs() < 0.05,
                "meter {expected}: phase at {phase_time} s"
            );
            // Dense downbeats on every beat do not get in the way: the meter
            // is still the fixture's and a bar line is still chosen from the audio.
            let measured = measure(
                Some(&fixture.audio),
                &analysed.waveform,
                &fixture.beats,
                &fixture.beats,
            );
            assert_eq!(measured.meter, expected as f64);
            let phase_time = measured.phase_time.expect("audio phase");
            assert!((phase_time / bar - (phase_time / bar).round()).abs() < 0.05);
        }
    }

    #[test]
    fn two_bar_alternation_keeps_seven_over_a_four_beat_pulse() {
        const LOW: [f64; 8] = [-1.0, -1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 1.0];
        // 56 beats is both eight seven-beat bars and seven eight-beat bars;
        // the low band pulses every eight, and the mid band answers each
        // seven-beat bar with the opposite sign, repeating every fourteen.
        let onsets: Vec<[f64; 3]> = (0..56 * 8)
            .map(|i| {
                let low = LOW[i % 8];
                let mid = match i % 14 {
                    0 => 7f64.sqrt(),
                    7 => -7f64.sqrt(),
                    _ => 0.0,
                };
                [low, mid, 0.0]
            })
            .collect();
        assert_eq!(meter_from_onsets(&onsets).map(|(meter, _)| meter), Some(7));
    }

    #[test]
    fn dense_downbeats_align_one_per_five_beat_bar() {
        let fixture = fixtures::odd_meter(5, 120.0, 16);
        let fitted = gridfit::fit_mode_bars(
            &fixture.beats,
            Some(&fixture.downbeats),
            fixture.bpm,
            GridMode::Auto,
            5.0,
        )
        .unwrap();
        assert_eq!(fitted.grid.beats_per_bar(), 5.0);
        let aligned = align_downbeats(&fitted.grid, &fixture.beats);
        assert_eq!(aligned.len(), fixture.bars);
        let (bar, _) = grid_beat(&fixture);
        for (i, d) in aligned.iter().enumerate() {
            assert!((d - i as f64 * bar).abs() < 0.05, "{i}: {d}");
        }
        assert!(aligned.windows(2).all(|w| w[1] - w[0] > 0.05));
    }

    #[test]
    fn refit_keeps_an_odd_meter_from_clean_downbeats() {
        let fixture = fixtures::odd_meter(5, 120.0, 16);
        let mut a = analyse(&fixture.audio, Some(fixture.bpm));
        a.beats = fixture.beats.clone();
        a.downbeats = fixture.downbeats.clone();
        a.neural_beats = true;
        a.grid = BeatGrid::constant(fixture.bpm, 0.0);
        refit(&mut a, fixture.audio.duration(), None).unwrap();
        assert_eq!(a.grid.beats_per_bar(), 5.0);
        assert!(!a.grid.is_empty());
    }

    #[test]
    fn odd_meters_keep_their_beats_above_the_tempo_range() {
        let beat = 60.0 / 188.0;
        let beats: Vec<f64> = (0..300).map(|k| k as f64 * beat).collect();
        let downbeats: Vec<f64> = beats.iter().step_by(5).copied().collect();
        let (kept, bpm, meter) = fit_beats(beats.clone(), &downbeats, (60.0, 180.0), 5.0);
        assert_eq!(kept.len(), beats.len());
        assert!((bpm - 188.0).abs() < 0.1, "{bpm}");
        assert_eq!(meter, 5.0);
        // Even meters still fold into the range, with their meter folded
        // along with the beats.
        let fast: Vec<f64> = (0..200).map(|k| k as f64 * 0.3).collect();
        let downbeats: Vec<f64> = fast.iter().skip(1).step_by(8).copied().collect();
        let (folded, bpm, meter) = fit_beats(fast, &downbeats, (60.0, 180.0), 8.0);
        assert_eq!(folded.len(), 100);
        assert!((bpm - 100.0).abs() < 0.1, "{bpm}");
        assert_eq!(meter, 4.0);
    }
}

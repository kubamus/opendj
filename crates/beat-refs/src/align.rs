//! Finds where beats annotated on one copy of a track fall in another copy
//! (a YouTube rip against the DJ's own file): the same music, but its start
//! can be a little earlier or later.
//!
//! With the annotated copy's audio at hand, lining up the two copies'
//! waveforms gives the offset to the millisecond ([`align_to_copy`]).
//! Without it ([`align`]), the beats alone give it to the beat: onsets line
//! up with the annotated beats at the right offset, give or take whole
//! beats, and the section changes only weakly tell which beat, from the
//! loudness jumping there. So a beats-only fit is trusted for beats and
//! tempo, and for bars only when the section changes are clear; a
//! reference a beat off would mark right grids wrong.

use opendj_engine::track::Audio;

/// Analysis frames per second.
const FPS: f64 = 172.0;

/// One annotated beat: its time on the annotated copy, and whether a new
/// section starts on it.
#[derive(Clone, Copy, Debug)]
pub struct Beat {
    pub seconds: f64,
    pub section_start: bool,
}

/// How the beats fit the audio.
#[derive(Clone, Copy, Debug)]
pub struct Fit {
    /// Add this to an annotated time to get the time in the audio.
    pub offset: f64,
    /// How much better the beats fit onsets here than half a beat away
    /// (1 is no better: the annotation may be on the off-beat).
    pub on_beat: f64,
    /// How much better the offset fits than the next best a whole beat or
    /// more away (1 is a tie): from the section changes, or from the
    /// annotated copy's own audio when there is one.
    pub whole_beat: f64,
    /// How alike the two copies' waveforms are at the offset (Pearson's
    /// correlation), when lined up on the annotated copy; `None` from the
    /// beats alone.
    pub copy_match: Option<f64>,
}

impl Fit {
    /// The beats fall on the track's beats, not between them. Lined up on
    /// the annotated copy, the annotators' beats are taken as they are when
    /// the copies are clearly the same recording: the onset check can't
    /// tell a kick from the off-beat bass and hats of a house track.
    pub fn beats_trusted(&self) -> bool {
        match self.copy_match {
            Some(m) => m >= 0.5,
            None => self.on_beat >= 1.2,
        }
    }

    /// The offset is right to the beat too, so the bars are. On the copy's
    /// waveform even a small lead over a beat away is real.
    pub fn bars_trusted(&self) -> bool {
        let need = if self.copy_match.is_some() {
            1.05
        } else {
            1.15
        };
        self.beats_trusted() && self.whole_beat >= need
    }
}

/// Onset strength and loudness, `FPS` frames a second.
struct Envelope {
    onset: Vec<f32>,
    loud: Vec<f32>,
}

fn envelope(audio: &Audio) -> Envelope {
    let sr = audio.sample_rate as f64;
    // Frames end on the sample nearest each 1/FPS second, so frame k starts
    // at k/FPS seconds at any sample rate: a rounded fixed hop would drift
    // (256 samples at 44.1 kHz is 172.27 frames a second, 0.15 s off
    // after 100 s) and two copies at different rates wouldn't line up.
    let frame_end = |k: usize| ((k + 1) as f64 * sr / FPS).round() as usize;
    // A one-pole low-pass near 120 Hz for the kick and bass.
    let a = (-std::f64::consts::TAU * 120.0 / sr).exp() as f32;
    let (mut lp, mut n, mut i) = (0.0f32, 0usize, 0usize);
    let (mut e_low, mut e_all) = (0.0f32, 0.0f32);
    let (mut low, mut all) = (Vec::new(), Vec::new());
    for chunk in audio.decoded_chunks() {
        for f in chunk {
            let x = 0.5 * (f[0] + f[1]);
            lp = a * lp + (1.0 - a) * x;
            e_low += lp * lp;
            e_all += x * x;
            n += 1;
            i += 1;
            if i == frame_end(low.len()) {
                low.push((e_low / n as f32 + 1e-9).ln());
                all.push((e_all / n as f32 + 1e-9).ln());
                (e_low, e_all, n) = (0.0, 0.0, 0);
            }
        }
    }
    // Rise from the frame before, so a held note doesn't count, then each
    // band scaled to its own average.
    let rise = |v: &[f32]| -> Vec<f32> {
        let r: Vec<f32> = (0..v.len())
            .map(|i| {
                if i == 0 {
                    return 0.0;
                }
                (v[i] - v[i - 1]).max(0.0)
            })
            .collect();
        let mean = r.iter().sum::<f32>() / r.len().max(1) as f32;
        r.into_iter().map(|x| x / mean.max(1e-6)).collect()
    };
    let (ol, oa) = (rise(&low), rise(&all));
    Envelope {
        onset: ol.iter().zip(&oa).map(|(l, a)| l + 0.5 * a).collect(),
        loud: low.iter().zip(&all).map(|(l, a)| 0.5 * (l + a)).collect(),
    }
}

fn frame(seconds: f64) -> isize {
    (seconds * FPS).round() as isize
}

/// The mean onset strength at the beats moved by `offset`; beats that fall
/// outside the audio don't count.
fn beat_score(env: &Envelope, beats: &[Beat], offset: f64) -> f64 {
    let (mut sum, mut n) = (0.0f64, 0usize);
    for b in beats {
        // Hand-marked beats wander a frame or two: frames near the beat
        // count less the further they are.
        let f = frame(b.seconds + offset);
        let mut v = 0.0f64;
        for (j, w) in [(-2, 0.25), (-1, 0.5), (0, 1.0), (1, 0.5), (2, 0.25)] {
            let Some(&o) = usize::try_from(f + j).ok().and_then(|i| env.onset.get(i)) else {
                v = f64::NAN;
                break;
            };
            v += w * o as f64;
        }
        if v.is_finite() {
            sum += v / 2.5;
            n += 1;
        }
    }
    if n < beats.len() / 2 {
        return 0.0;
    }
    sum / n as f64
}

/// How much the loudness jumps at the section starts with the beats moved
/// by `offset`: the four beats after each start against the four before.
fn section_score(env: &Envelope, beats: &[Beat], offset: f64) -> f64 {
    let per_beat: Vec<Option<f64>> = beats
        .windows(2)
        .map(|w| {
            let (a, b) = (frame(w[0].seconds + offset), frame(w[1].seconds + offset));
            let (a, b) = (usize::try_from(a).ok()?, usize::try_from(b).ok()?);
            let v = env.loud.get(a..b.min(env.loud.len()))?;
            (!v.is_empty()).then(|| v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64)
        })
        .collect();
    let mean = |r: std::ops::Range<usize>| -> Option<f64> {
        let v = per_beat.get(r)?;
        let n = v.len() as f64;
        v.iter()
            .try_fold(0.0, |s, x| Some(s + (*x)?))
            .map(|s| s / n)
    };
    let (mut sum, mut n) = (0.0, 0);
    for (k, b) in beats.iter().enumerate() {
        if !b.section_start || k < 4 {
            continue;
        }
        if let (Some(before), Some(after)) = (mean(k - 4..k), mean(k..k + 4)) {
            sum += (after - before).abs();
            n += 1;
        }
    }
    if n == 0 {
        0.0
    } else {
        sum / n as f64
    }
}

/// Finds the offset within `search` seconds either way of `centre`.
pub fn align(audio: &Audio, beats: &[Beat], centre: f64, search: f64) -> Option<Fit> {
    if beats.len() < 16 {
        return None;
    }
    let env = envelope(audio);
    let period = median_gap(beats);
    let steps = (search * FPS).round() as isize;
    let scores: Vec<(f64, f64)> = (-steps..=steps)
        .map(|k| {
            let d = centre + k as f64 / FPS;
            (d, beat_score(&env, beats, d))
        })
        .collect();
    let top = scores.iter().map(|s| s.1).fold(0.0, f64::max);
    if top <= 0.0 {
        return None;
    }
    // The beat-aligned candidates: local peaks near the best score.
    let peaks: Vec<(f64, f64)> = (1..scores.len().saturating_sub(1))
        .filter(|&i| {
            scores[i].1 >= 0.85 * top
                && scores[i].1 >= scores[i - 1].1
                && scores[i].1 >= scores[i + 1].1
        })
        .map(|i| (scores[i].0, section_score(&env, beats, scores[i].0)))
        .collect();
    let &(offset, best) = peaks.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let runner_up = peaks
        .iter()
        .filter(|p| (p.0 - offset).abs() > 0.5 * period)
        .map(|p| p.1)
        .fold(0.0, f64::max);
    let off_beat = beat_score(&env, beats, offset + 0.5 * period).max(beat_score(
        &env,
        beats,
        offset - 0.5 * period,
    ));
    Some(Fit {
        offset,
        on_beat: beat_score(&env, beats, offset) / off_beat.max(1e-9),
        whole_beat: if runner_up > 0.0 {
            best / runner_up
        } else {
            f64::INFINITY
        },
        copy_match: None,
    })
}

fn median_gap(beats: &[Beat]) -> f64 {
    let mut gaps: Vec<f64> = beats
        .windows(2)
        .map(|w| w[1].seconds - w[0].seconds)
        .collect();
    gaps.sort_by(f64::total_cmp);
    gaps.get(gaps.len() / 2).copied().unwrap_or(0.5)
}

/// The audio as mono at `rate` samples a second: each sample the mean of
/// the samples in its span, which also takes off what `rate` can't hold.
fn decimated(audio: &Audio, rate: f64) -> Vec<f32> {
    let sr = audio.sample_rate as f64;
    let end = |k: usize| ((k + 1) as f64 * sr / rate).round() as usize;
    let (mut out, mut sum, mut n, mut i) = (Vec::new(), 0.0f32, 0usize, 0usize);
    for chunk in audio.decoded_chunks() {
        for f in chunk {
            sum += 0.5 * (f[0] + f[1]);
            n += 1;
            i += 1;
            if i == end(out.len()) {
                out.push(sum / n as f32);
                (sum, n) = (0.0, 0);
            }
        }
    }
    out
}

/// How alike `a` and `b` are with `b` moved `lag` samples later
/// (Pearson's correlation over where they overlap).
fn likeness(a: &[f32], b: &[f32], lag: isize) -> f64 {
    let (mut sa, mut sb, mut saa, mut sbb, mut sab, mut n) = (0.0f64, 0.0, 0.0, 0.0, 0.0, 0.0);
    let from = (-lag).max(0) as usize;
    let to = b.len().min((a.len() as isize - lag).max(0) as usize);
    for i in from..to {
        let (x, y) = (a[(i as isize + lag) as usize] as f64, b[i] as f64);
        (sa, sb, saa, sbb, sab, n) = (
            sa + x,
            sb + y,
            saa + x * x,
            sbb + y * y,
            sab + x * y,
            n + 1.0,
        );
    }
    if n < 2.0 {
        return 0.0;
    }
    let cov = sab / n - sa / n * sb / n;
    let va = (saa / n - (sa / n).powi(2)).max(0.0);
    let vb = (sbb / n - (sb / n).powi(2)).max(0.0);
    cov / (va * vb).sqrt().max(1e-12)
}

/// Samples a second for lining up two copies' waveforms: enough for the
/// kick, bass and the body of most sounds, little enough to be quick.
const WAVE_RATE: f64 = 2000.0;

/// Finds the offset from `copy` (the audio the beats were annotated on) to
/// `audio`, within `search` seconds either way of `centre`. The onsets give
/// the offsets where the beats line up; of those, the waveforms themselves
/// match only at the true one (a beat away the kicks line up but the rest
/// doesn't), and that to half a millisecond.
pub fn align_to_copy(
    audio: &Audio,
    copy: &Audio,
    beats: &[Beat],
    centre: f64,
    search: f64,
) -> Option<Fit> {
    if beats.len() < 16 {
        return None;
    }
    let env = envelope(audio);
    let (a, b) = (envelope(audio).onset, envelope(copy).onset);
    let steps = (search * FPS).round() as isize;
    let c = frame(centre);
    let corr: Vec<(isize, f64)> = (-steps..=steps)
        .map(|k| (c + k, likeness(&a, &b, c + k)))
        .collect();
    let top = corr.iter().map(|p| p.1).fold(f64::MIN, f64::max);
    let (wa, wb) = (decimated(audio, WAVE_RATE), decimated(copy, WAVE_RATE));
    let per_frame = WAVE_RATE / FPS;
    // Each onset peak, refined on the waveforms within a frame either way.
    let candidates: Vec<(f64, f64)> = (1..corr.len().saturating_sub(1))
        .filter(|&i| {
            corr[i].1 >= 0.5 * top && corr[i].1 >= corr[i - 1].1 && corr[i].1 >= corr[i + 1].1
        })
        .map(|i| {
            let around = (corr[i].0 as f64 * per_frame).round() as isize;
            let reach = per_frame.ceil() as isize;
            (around - reach..=around + reach)
                .map(|lag| (lag as f64 / WAVE_RATE, likeness(&wa, &wb, lag)))
                .max_by(|x, y| x.1.total_cmp(&y.1))
                .unwrap_or((0.0, 0.0))
        })
        .collect();
    let &(offset, best) = candidates.iter().max_by(|x, y| x.1.total_cmp(&y.1))?;
    let period = median_gap(beats);
    let runner_up = candidates
        .iter()
        .filter(|p| (p.0 - offset).abs() > 0.5 * period)
        .map(|p| p.1)
        .fold(0.0, f64::max);
    let off_beat = beat_score(&env, beats, offset + 0.5 * period).max(beat_score(
        &env,
        beats,
        offset - 0.5 * period,
    ));
    Some(Fit {
        offset,
        on_beat: beat_score(&env, beats, offset) / off_beat.max(1e-9),
        whole_beat: if best <= 0.0 {
            0.0
        } else if runner_up > 0.0 {
            best / runner_up
        } else {
            f64::INFINITY
        },
        copy_match: Some(best),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use opendj_engine::synth;

    /// A rendered track (intro, build, drop, breakdown, drop, outro on
    /// eighths of its beats) and its beats, annotated as on a copy that
    /// starts `lead` seconds later.
    fn case(bpm: f64, lead: f64, seed: u64) -> (Audio, Vec<Beat>) {
        let (first, duration) = (0.4, 150.0);
        let audio = synth::render_with(bpm, first, duration, seed);
        let beat = 60.0 / bpm;
        let total = ((duration - first) / beat).max(1.0);
        let n = total as usize;
        let section = |k: usize| (k as f64 / total * 8.0).floor() as i32;
        let beats = (0..n)
            .map(|k| Beat {
                seconds: first + k as f64 * beat - lead,
                section_start: k > 0 && section(k) != section(k - 1),
            })
            .collect();
        (audio, beats)
    }

    #[test]
    fn beats_alone_give_the_offset_to_a_beat() {
        for (bpm, lead, seed) in [(126.0, 1.37, 3), (174.0, -0.9, 7), (122.0, 2.95, 11)] {
            let (audio, beats) = case(bpm, lead, seed);
            let fit = align(&audio, &beats, 0.0, 4.0).expect("a fit");
            assert!(fit.beats_trusted(), "{bpm} BPM: {fit:?}");
            // On a beat within 15 ms (beat-bench counts a beat right within
            // 70), maybe a whole beat or more out...
            let beat = 60.0 / bpm;
            let off = fit.offset - lead;
            let within = off - (off / beat).round() * beat;
            assert!(within.abs() < 0.015, "{bpm} BPM: {fit:?} for {lead}");
            // ...but then not trusted for bars.
            if fit.bars_trusted() {
                assert!(off.abs() < 0.015, "{bpm} BPM: {fit:?} for {lead}");
            }
        }
    }

    #[test]
    fn the_annotated_copy_gives_the_offset_to_the_beat() {
        for (bpm, lead, seed) in [(126.0, 1.37, 3), (174.0, 2.2, 7)] {
            let (audio, beats) = case(bpm, lead, seed);
            // The copy starts `lead` seconds into the DJ's file.
            let skip = (lead * synth::SYNTH_RATE as f64) as usize;
            let frames: Vec<[f32; 2]> = audio
                .decoded_chunks()
                .flatten()
                .skip(skip)
                .copied()
                .collect();
            let copy = Audio::from_frames(audio.sample_rate, frames);
            let fit = align_to_copy(&audio, &copy, &beats, 0.0, 4.0).expect("a fit");
            assert!((fit.offset - lead).abs() < 0.002, "{bpm} BPM: {fit:?}");
            // These tracks repeat exactly every beat outside the section
            // changes, so a beat away matches almost as well; real music
            // doesn't, but here the right offset need only win.
            assert!(
                fit.beats_trusted() && fit.whole_beat > 1.0,
                "{bpm} BPM: {fit:?}"
            );
        }
    }

    #[test]
    fn beats_on_the_off_beat_are_not_trusted() {
        let bpm = 126.0;
        let (audio, mut beats) = case(bpm, 0.0, 5);
        for b in &mut beats {
            b.seconds += 30.0 / bpm;
        }
        // Searching only near the off-beat, the beats can't fit.
        let fit = align(&audio, &beats, 0.0, 0.1).expect("a fit");
        assert!(!fit.beats_trusted(), "{fit:?}");
    }
}

//! Deterministic synthetic tracks with known meters, beats and downbeats,
//! for ground-truth engine and phrase tests and the odd-meter diagnostics.
//!
//! Each fixture is rendered from fixed tables and a noise seed taken from
//! its meter, so two renders of the same fixture are identical. A kick plays
//! on every beat, stronger on the downbeat, with a snare pattern in the full
//! sections and no off-beat hats that a beat tracker might follow instead;
//! a bass and pad follow a root that changes every eight bars, so sections,
//! beats and downbeats are all known in advance.

use crate::synth::{Noise, Osc, SYNTH_RATE};
use crate::track::Audio;

/// Bars in the full 5/4 and 7/8 fixtures.
pub const BARS: usize = 32;
/// Bars in each section before the arrangement changes.
const SECTION_BARS: usize = 8;

/// A rendered synthetic track and the ground truth it was built from.
pub struct Fixture {
    /// `"5/4"` for five-beat bars, `"7/8"` for seven.
    pub name: &'static str,
    /// Beats per bar.
    pub meter: usize,
    pub bpm: f64,
    pub bars: usize,
    pub audio: Audio,
    /// Beat times in seconds, one per beat, starting at 0.
    pub beats: Vec<f64>,
    /// Downbeat times in seconds, the first beat of every bar.
    pub downbeats: Vec<f64>,
}

/// The 5/4 fixture: 120 BPM, 32 bars.
pub fn five_four() -> Fixture {
    odd_meter(5, 120.0, BARS)
}

/// The 7/8 fixture: 120 BPM, 32 bars.
pub fn seven_eight() -> Fixture {
    odd_meter(7, 120.0, BARS)
}

/// Both fixtures, 5/4 then 7/8.
pub fn all() -> Vec<Fixture> {
    vec![five_four(), seven_eight()]
}

/// A deterministic track in `meter` beats per bar at `bpm`, `bars` bars
/// long, with its known beat and downbeat times.
pub fn odd_meter(meter: usize, bpm: f64, bars: usize) -> Fixture {
    assert!(meter >= 2 && bpm > 0.0 && bars > 0);
    let sr = f64::from(SYNTH_RATE);
    let srf = SYNTH_RATE as f32;
    let name = match meter {
        5 => "5/4",
        7 => "7/8",
        _ => "odd-meter",
    };
    let beat = 60.0 / bpm;
    let duration = bars as f64 * meter as f64 * beat;
    let n = (duration * sr).round() as usize;
    let beat_samples = beat * sr;
    let beat_n = (beat_samples.round() as usize).max(1);
    let kick_n = ((0.30 * sr) as usize).min(beat_n);
    let snare_n = ((0.20 * sr) as usize).min(beat_n);

    let tau = std::f32::consts::TAU;
    let mut noise = Noise(0x9e37_79b9 ^ meter as u64);
    let mut kick_phase = 0.0f32;
    let kick: Vec<f32> = (0..kick_n)
        .map(|k| {
            let t = k as f32 / srf;
            kick_phase += tau * (48.0 + 110.0 * (-t * 28.0).exp()) / srf;
            kick_phase.sin() * (-t * 9.0).exp()
        })
        .collect();
    let snare: Vec<f32> = (0..snare_n)
        .map(|k| {
            let t = k as f32 / srf;
            (noise.next() * 0.7 + (tau * 190.0 * t).sin() * 0.4) * (-t * 22.0).exp()
        })
        .collect();

    const ROOTS: [f32; 4] = [55.0, 65.41, 49.0, 73.42];
    let mut pads = [0.0; 3].map(|_| Osc::new(ROOTS[0], srf));
    let mut bass = Osc::new(ROOTS[0], srf);
    let mut lfo = Osc::new(0.07, srf);
    let mut section = usize::MAX;
    let mut frames = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / sr;
        let beats = t / beat;
        let beat_index = beats.floor() as i64;
        let in_beat = beats - beat_index as f64;
        let since = ((in_beat * beat_samples) as usize).min(beat_n - 1);
        let bar_index = beat_index.div_euclid(meter as i64).max(0) as usize;
        let sec = (bar_index / SECTION_BARS) % 4;
        let in_bar = beat_index.rem_euclid(meter as i64) as usize;
        if sec != section {
            section = sec;
            let root = ROOTS[sec % ROOTS.len()];
            pads[0].set(root, srf);
            pads[1].set(root * 1.189, srf);
            pads[2].set(root * 1.498, srf);
            bass.set(root, srf);
        }
        let snare_on = matches!(sec, 1 | 3) && (in_bar == 1 || in_bar == meter - 2);
        let tb = in_beat as f32 * beat as f32;
        let bass_env = (-tb * 5.0).exp();
        let kick_amt = match sec {
            0 => 0.55,
            1 | 3 => 0.80,
            _ => 0.25,
        } * if in_bar == 0 { 1.0 } else { 0.55 };
        let snare_amt = if snare_on { 0.22 } else { 0.0 };
        let bass_amt = if matches!(sec, 1 | 3) { 0.32 } else { 0.0 };
        let pad_amt = [0.30, 0.45, 0.85, 0.50][sec % 4];

        let kick_s = kick.get(since).copied().unwrap_or(0.0);
        let snare_s = if snare_on {
            snare.get(since).copied().unwrap_or(0.0)
        } else {
            0.0
        };
        let (bc, bs) = bass.step();
        let bass_s = (bs + 0.35 * 2.0 * bs * bc) * bass_env * bass_amt;
        let pad_s = pads.iter_mut().map(|o| o.step().1).sum::<f32>() / 3.0 * pad_amt;
        let swell = 0.75 + 0.25 * lfo.step().1;
        let fade = ((duration - t) / 0.2).clamp(0.0, 1.0) as f32;
        let centre = kick_amt * kick_s + snare_amt * snare_s + bass_s + pad_s * swell;
        frames.push([centre * fade, centre * fade]);
    }
    let beats: Vec<f64> = (0..bars * meter).map(|i| i as f64 * beat).collect();
    let downbeats: Vec<f64> = (0..bars).map(|b| (b * meter) as f64 * beat).collect();
    Fixture {
        name,
        meter,
        bpm,
        bars,
        audio: Audio::from_frames(SYNTH_RATE, frames),
        beats,
        downbeats,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gridfit::{self, GridMode};

    #[test]
    fn fixtures_have_exact_deterministic_ground_truth() {
        let a = odd_meter(5, 120.0, 4);
        let b = odd_meter(5, 120.0, 4);
        assert_eq!(a.name, "5/4");
        assert_eq!(a.beats.len(), 20);
        assert_eq!(a.downbeats.len(), 4);
        assert_eq!(a.beats[20 - 1], 19.0 * 0.5);
        for (i, d) in a.downbeats.iter().enumerate() {
            assert_eq!(*d, a.beats[i * 5]);
        }
        assert!((a.audio.duration() - 10.0).abs() < 1e-9);
        // Same input, same audio: checked across the whole track.
        for i in (0..a.audio.len()).step_by(997) {
            assert_eq!(a.audio.frame(i), b.audio.frame(i), "frame {i}");
        }
        // A different meter gives different audio and ground truth.
        let seven = odd_meter(7, 120.0, 4);
        assert_eq!(seven.name, "7/8");
        assert_eq!(seven.beats.len(), 28);
        assert_eq!(seven.downbeats.len(), 4);
        for (i, d) in seven.downbeats.iter().enumerate() {
            assert_eq!(*d, seven.beats[i * 7]);
        }
        let at = (2.5 * f64::from(SYNTH_RATE)) as usize;
        assert_ne!(a.audio.frame(at), seven.audio.frame(at));
    }

    #[test]
    fn ground_truth_fits_engine_grids_with_its_meter() {
        for fixture in [five_four(), seven_eight()] {
            assert_eq!(fixture.beats.len(), fixture.bars * fixture.meter);
            assert_eq!(fixture.downbeats.len(), fixture.bars);
            let fitted = gridfit::fit_mode_bars(
                &fixture.beats,
                Some(&fixture.downbeats),
                fixture.bpm,
                GridMode::Auto,
                fixture.meter as f64,
            )
            .expect("fixture grid");
            assert_eq!(fitted.grid.beats_per_bar(), fixture.meter as f64);
            assert!(!fitted.unsure);
            let diag = gridfit::diagnose(&fitted.grid, &fixture.beats, &fixture.downbeats);
            assert_eq!(diag.downbeat_phase[0], fixture.bars);
            assert_eq!(diag.downbeat_phase.iter().sum::<usize>(), fixture.bars);
            assert_eq!(diag.duplicate_downbeats, 0);
        }
    }
}

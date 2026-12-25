//! Energy as the browser shows it, and the set stage: where a track tends
//! to sit in a set (Warm-up, Build or Peak), relative to the library.
//!
//! The stage follows Euphoria's set stage (github.com/lvndry/euphoria,
//! `docs/concepts/set-stage.md`): a track's percentile among the library's
//! tracks in tempo (weight 0.7), loudness (0.2) and narrowness of loudness
//! range (0.1), counting ties by half, combined and cut at 0.145 and 0.46.
//! The tempo is openDJ's own, so slow tracks aren't doubled into Peak. Both
//! depend on the whole library, so they are worked out for all of it at
//! once and never stored.

use std::collections::HashMap;

use opendj_engine::{energy, Track};

/// Where a track tends to sit in a set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SetStage {
    WarmUp,
    Build,
    Peak,
}

impl SetStage {
    pub const ALL: [SetStage; 3] = [SetStage::WarmUp, SetStage::Build, SetStage::Peak];

    /// As the browser shows it.
    pub fn label(self) -> &'static str {
        match self {
            SetStage::WarmUp => "Warm-up",
            SetStage::Build => "Build",
            SetStage::Peak => "Peak",
        }
    }

    /// From a search word: `warmup`, `warm-up`, `build`, `peak`.
    pub fn parse(s: &str) -> Option<SetStage> {
        match s.to_ascii_lowercase().replace(['-', ' ', '_'], "").as_str() {
            "warmup" | "warm" => Some(SetStage::WarmUp),
            "build" => Some(SetStage::Build),
            "peak" => Some(SetStage::Peak),
            _ => None,
        }
    }
}

/// How the Energy column reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EnergyScale {
    /// The rating analysis found: the same in every library.
    #[default]
    Fixed,
    /// The score ranked among the library's tracks, in ten equal steps, so
    /// a library of calm music spreads over the scale too.
    Library,
}

/// Below this score a track warms up…
const WARM_UP_BELOW: f64 = 0.145;
/// …and from this one it is a peak track.
const PEAK_FROM: f64 = 0.46;
/// With fewer tracks with a tempo, percentiles mean nothing.
const FEWEST: usize = 10;
const TEMPO: f64 = 0.7;
const LOUDNESS: f64 = 0.2;
const RANGE: f64 = 0.1;

/// A track's energy and stage as the browser shows them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// 1 to 10.
    pub energy: Option<u8>,
    pub stage: Option<SetStage>,
}

/// The energy and stage of a library's tracks, by track id.
#[derive(Clone, Debug, Default)]
pub struct Places(HashMap<usize, Place>);

impl Places {
    /// Works out every track's place among `tracks`.
    pub fn new<'a>(tracks: impl IntoIterator<Item = &'a Track>, scale: EnergyScale) -> Self {
        let tracks: Vec<&Track> = tracks.into_iter().collect();
        let tempos = Ranks::new(tracks.iter().map(|t| (t.bpm > 0.0).then_some(t.bpm)));
        let loudness = Ranks::new(tracks.iter().map(|t| t.info.lufs.map(f64::from)));
        // Narrower is higher, so the range ranks by its negative.
        let ranges = Ranks::new(
            tracks
                .iter()
                .map(|t| t.info.loudness_range.map(|r| -f64::from(r))),
        );
        let scores = Ranks::new(tracks.iter().map(|t| t.info.energy.map(f64::from)));
        let staged = tempos.len() >= FEWEST;
        let places = tracks
            .iter()
            .map(|t| {
                let energy = t.info.energy.map(|e| match scale {
                    EnergyScale::Fixed => energy::rating(e),
                    EnergyScale::Library => {
                        energy::rating(scores.percentile(f64::from(e)).unwrap_or(0.0) as f32)
                    }
                });
                let stage = (staged && t.bpm > 0.0)
                    .then(|| {
                        let parts = [
                            (TEMPO, tempos.percentile(t.bpm)),
                            (
                                LOUDNESS,
                                t.info.lufs.and_then(|l| loudness.percentile(l.into())),
                            ),
                            (
                                RANGE,
                                t.info
                                    .loudness_range
                                    .and_then(|r| ranges.percentile(-f64::from(r))),
                            ),
                        ];
                        stage_of(&parts)
                    })
                    .flatten();
                (t.id, Place { energy, stage })
            })
            .collect();
        Places(places)
    }

    pub fn get(&self, id: usize) -> Place {
        self.0.get(&id).copied().unwrap_or_default()
    }
}

/// The stage of weighted percentiles; the measures a track lacks are left
/// out and the others' weights scaled up to fill the score.
fn stage_of(parts: &[(f64, Option<f64>)]) -> Option<SetStage> {
    let (sum, weight) = parts
        .iter()
        .filter_map(|&(w, p)| p.map(|p| (w * p, w)))
        .fold((0.0, 0.0), |(s, n), (x, w)| (s + x, n + w));
    (weight > 0.0).then(|| {
        let score = sum / weight;
        if score < WARM_UP_BELOW {
            SetStage::WarmUp
        } else if score >= PEAK_FROM {
            SetStage::Peak
        } else {
            SetStage::Build
        }
    })
}

/// The values of one measure among the tracks that have it, sorted.
struct Ranks(Vec<f64>);

impl Ranks {
    fn new(values: impl Iterator<Item = Option<f64>>) -> Self {
        let mut v: Vec<f64> = values.flatten().filter(|x| x.is_finite()).collect();
        v.sort_by(f64::total_cmp);
        Ranks(v)
    }

    fn len(&self) -> usize {
        self.0.len()
    }

    /// The share of the values below `x`, counting those equal by half.
    fn percentile(&self, x: f64) -> Option<f64> {
        if self.0.is_empty() {
            return None;
        }
        let below = self.0.partition_point(|&v| v < x);
        let equal = self.0[below..].partition_point(|&v| v <= x);
        Some((below as f64 + equal as f64 / 2.0) / self.0.len() as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opendj_engine::synth;

    fn track(
        id: usize,
        bpm: f64,
        lufs: Option<f32>,
        range: Option<f32>,
        energy: Option<f32>,
    ) -> Track {
        let mut t = (*synth::sample_library()[0]).clone();
        t.id = id;
        t.bpm = bpm;
        t.info.lufs = lufs;
        t.info.loudness_range = range;
        t.info.energy = energy;
        t
    }

    #[test]
    fn percentiles_count_ties_by_half() {
        let r = Ranks::new([1.0, 2.0, 2.0, 3.0].map(Some).into_iter());
        assert_eq!(r.percentile(2.0), Some(0.5));
        assert_eq!(r.percentile(1.0), Some(0.125));
        assert_eq!(r.percentile(0.0), Some(0.0));
        assert_eq!(Ranks::new(std::iter::empty()).percentile(1.0), None);
    }

    #[test]
    fn slow_quiet_tracks_warm_up_and_fast_loud_ones_peak() {
        // 60 to 130 BPM, louder and narrower as they get faster.
        let tracks: Vec<Track> = (0..15)
            .map(|i| {
                let f = i as f32;
                track(
                    i,
                    60.0 + 5.0 * i as f64,
                    Some(-20.0 + f),
                    Some(10.0 - f * 0.5),
                    None,
                )
            })
            .collect();
        let places = Places::new(&tracks, EnergyScale::Fixed);
        assert_eq!(places.get(0).stage, Some(SetStage::WarmUp));
        assert_eq!(places.get(1).stage, Some(SetStage::WarmUp));
        // 70 BPM stays 70: not doubled into Peak.
        assert_eq!(places.get(2).stage, Some(SetStage::Build));
        assert_eq!(places.get(14).stage, Some(SetStage::Peak));
    }

    #[test]
    fn no_stage_without_a_tempo_or_enough_tracks() {
        let few: Vec<Track> = (0..9)
            .map(|i| track(i, 100.0 + i as f64, None, None, None))
            .collect();
        assert!(Places::new(&few, EnergyScale::Fixed).get(0).stage.is_none());
        let mut many: Vec<Track> = (0..12)
            .map(|i| track(i, 100.0 + i as f64, None, None, None))
            .collect();
        many[3].bpm = 0.0;
        let places = Places::new(&many, EnergyScale::Fixed);
        assert!(places.get(3).stage.is_none());
        // Tempo alone fills the score when loudness isn't known.
        assert_eq!(places.get(11).stage, Some(SetStage::Peak));
    }

    #[test]
    fn energy_on_the_library_scale_spreads_calm_tracks() {
        let tracks: Vec<Track> = (0..10)
            .map(|i| track(i, 0.0, None, None, Some(0.01 * i as f32)))
            .collect();
        let fixed = Places::new(&tracks, EnergyScale::Fixed);
        assert!((0..10).all(|i| fixed.get(i).energy == Some(1)));
        let mine = Places::new(&tracks, EnergyScale::Library);
        assert_eq!(mine.get(0).energy, Some(1));
        assert_eq!(mine.get(9).energy, Some(10));
        assert!(mine.get(4).energy < mine.get(6).energy);
        assert_eq!(
            Places::new(&tracks[..0], EnergyScale::Fixed).get(0),
            Place::default()
        );
    }

    #[test]
    fn stage_words() {
        assert_eq!(SetStage::parse("warm-up"), Some(SetStage::WarmUp));
        assert_eq!(SetStage::parse("Peak"), Some(SetStage::Peak));
        assert_eq!(SetStage::parse("closing"), None);
    }
}

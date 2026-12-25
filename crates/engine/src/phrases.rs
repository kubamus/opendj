//! Phrases: a track cut into sections of whole bars (intro, build, drop,
//! breakdown, outro) from its beat grid and waveform.
//!
//! Each bar gets the mean level of the low, mid and high bands. A dynamic
//! program then picks the cuts that fit those levels best with as few
//! sections as it can, allowing only lengths of 8 to 32 bars in steps of 4
//! (8 and 16 cost less), so short flickers never become phrases of their
//! own. The first and last section may be shorter, down to 4 bars, for a
//! pickup or a tail. Each cut then moves up to 4 bars to where the bass
//! comes in or drops out, so a kick entering early ends the intro there;
//! where the drums come or go too, the move waits for the kick on the
//! beat, so a bass swell or riser before them doesn't count.
//! A section is a drop when its bass and level come close
//! to the track's strongest section's, and a chorus (main groove) when they
//! are a little further off; the others are named by where they fall. Neighbours of the same kind merge.
//!
//! The method follows the research in the project notes
//! (phrase-analysis-review.md); it was written for openDJ.

use crate::track::{Chroma, Marker, MarkerKind, Track, WaveformBin};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhraseKind {
    Intro,
    /// Rising into a drop (an "up").
    Build,
    /// The peak.
    Drop,
    /// The bass gone (a break or bridge).
    Breakdown,
    Outro,
    /// Strong but short of the peak: the main groove or a chorus.
    Chorus,
    /// A song's verse: the bass playing, short of a chorus, and coming
    /// back later in the track.
    Verse,
}

impl PhraseKind {
    const ALL: [Self; 7] = [
        Self::Intro,
        Self::Build,
        Self::Drop,
        Self::Breakdown,
        Self::Outro,
        Self::Chorus,
        Self::Verse,
    ];

    /// What the library calls it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Intro => "Intro",
            Self::Build => "Build",
            Self::Drop => "Drop",
            Self::Breakdown => "Breakdown",
            Self::Outro => "Outro",
            Self::Chorus => "Chorus",
            Self::Verse => "Verse",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phrase {
    /// Where it starts, in seconds; the first phrase starts at 0.
    pub start: f64,
    pub kind: PhraseKind,
    /// How intense it is next to the rest of the track, 1 (its quietest
    /// part) to 10 (its peak); 0 when not known (phrases from the library,
    /// which are found again with their energy once the track loads).
    pub energy: u8,
}

/// Shortest and longest section in bars, apart from the first and last.
const MIN_BARS: usize = 8;
const MAX_BARS: usize = 32;
/// The first and last section can be this short.
const MIN_EDGE_BARS: usize = 4;
/// Fewer bars than this: too short for phrases.
const MIN_TRACK_BARS: usize = 16;
/// How much each band counts when fitting: bass most, as that is what
/// drops and breakdowns change.
const BAND_WEIGHT: [f32; 3] = [1.5, 1.0, 0.7];
/// The price of one more section, in squared level units. Higher means
/// fewer, longer phrases.
const PER_SECTION: f32 = 1.2;
/// The price of a length that is not a multiple of 8 bars, and of a first
/// or last section that is not a multiple of 4.
const NOT_EIGHT: f32 = 0.4;
const NOT_FOUR: f32 = 0.8;
/// How far a cut may move to where the bass comes in or drops out, and
/// how big that change must be (in normalised bass level).
const SNAP_BARS: usize = 4;
const SNAP_JUMP: f32 = 0.2;
/// The kick comes in (or drops out) with the bass when the side with drums
/// has at least this much more kick (normalised, see [`kick`]), and this
/// many times as much: a build's light drums count, next to a silent intro.
const KICK_JUMP: f32 = 0.03;
const KICK_RATIO: f32 = 2.0;
/// A drop: bass and overall level at least this share of the track's
/// strongest section's.
const DROP_SHARE: f32 = 0.85;
/// A chorus (main groove): short of a drop, but bass at least the first
/// share and level at least the second of the strongest section's.
const CHORUS_LOW_SHARE: f32 = 0.6;
const CHORUS_LEVEL_SHARE: f32 = 0.7;
/// Bars on each side of a possible cut that the harmony is compared over
/// (Foote's checkerboard novelty on the bars' chroma).
const NOVELTY_BARS: usize = 4;
/// How much a change of harmony counts towards a cut, in the same units as
/// `PER_SECTION`, and the novelty below which it doesn't count at all.
const NOVELTY_WEIGHT: f32 = 4.0;
const NOVELTY_FLOOR: f32 = 0.05;
/// Two sections whose bars match at least this well (0..1) are the same
/// part played again: a chorus coming back, or a second verse.
const REPEAT_SIM: f32 = 0.8;
/// The band difference (weighted RMS of normalised levels) at which two
/// bars stop counting as alike.
const BAND_APART: f32 = 0.4;
/// A verse keeps the bass going and much of the level: at least these
/// shares of the strongest section's.
const VERSE_LOW_SHARE: f32 = 0.35;
const VERSE_LEVEL_SHARE: f32 = 0.45;

/// Whether the track's waveform covers all of it, so its phrases can be
/// found (while it is still being analysed they can't).
pub fn waveform_ready(track: &Track) -> bool {
    let wave = &track.waveform;
    wave.bins_per_second > 0.0
        && track.duration > 0.0
        && wave
            .levels
            .first()
            .is_some_and(|l| l.len() as f64 / wave.bins_per_second >= track.duration - 0.5)
}

/// Phrases as the library keeps them: markers of kind phrase, each
/// ending where the next starts (the last at `duration`).
pub fn to_markers(phrases: &[Phrase], duration: f64) -> Vec<Marker> {
    phrases
        .iter()
        .enumerate()
        .map(|(i, p)| Marker {
            kind: MarkerKind::Phrase,
            seconds: p.start,
            end: Some(phrases.get(i + 1).map_or(duration, |n| n.start)),
            name: p.kind.name().to_string(),
            color: None,
            detected: true,
        })
        .collect()
}

/// The detected phrases stored with a track, earliest first.
pub fn stored(track: &Track) -> Vec<Phrase> {
    let mut out: Vec<Phrase> = track
        .info
        .markers
        .iter()
        .filter(|m| m.kind == MarkerKind::Phrase && m.detected)
        .filter_map(|m| {
            Some(Phrase {
                start: m.seconds,
                kind: PhraseKind::from_name(&m.name)?,
                energy: 0,
            })
        })
        .collect();
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

/// Whether the track has phrases from an import, which detected ones
/// don't replace.
pub fn imported(track: &Track) -> bool {
    track
        .info
        .markers
        .iter()
        .any(|m| m.kind == MarkerKind::Phrase && !m.detected)
}

/// `markers` with its detected phrases replaced by `phrases`.
pub fn with_phrases(markers: &[Marker], phrases: Vec<Marker>) -> Vec<Marker> {
    let mut out: Vec<Marker> = markers
        .iter()
        .filter(|m| !(m.kind == MarkerKind::Phrase && m.detected))
        .cloned()
        .chain(phrases)
        .collect();
    out.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    out
}

/// The phrases of a track, earliest first; empty without a tempo or
/// waveform, for a track shorter than 16 bars, or when it all sounds alike.
pub fn detect(track: &Track) -> Vec<Phrase> {
    detect_with(track, &Params::default())
}

/// The knobs of the section fit, for trying other settings (phrase-bench);
/// [`Params::default`] is what [`detect`] uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// See `PER_SECTION`.
    pub per_section: f32,
    /// See `NOVELTY_WEIGHT`.
    pub novelty_weight: f32,
    /// See `NOT_EIGHT`.
    pub not_eight: f32,
    /// See `BAND_WEIGHT`.
    pub band_weight: [f32; 3],
    /// Whether cuts move to where the bass comes in or drops out.
    pub snap: bool,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            per_section: PER_SECTION,
            novelty_weight: NOVELTY_WEIGHT,
            not_eight: NOT_EIGHT,
            band_weight: BAND_WEIGHT,
            snap: true,
        }
    }
}

/// What the detector measures in each whole bar of a track.
#[derive(Clone, Debug)]
pub struct BarFeatures {
    /// Where each bar starts, in seconds.
    pub starts: Vec<f64>,
    /// Low, mid and high band levels, each band scaled so the track's loud
    /// bars (90th percentile) are 1.
    pub levels: Vec<[f32; 3]>,
    /// The kick on the beat (see `kick`), scaled the same way.
    pub kicks: Vec<f32>,
    /// Each bar's chroma, unit length; None without one.
    pub chroma: Option<Vec<[f32; 12]>>,
}

/// The track's bars and what they sound like; None without a tempo or
/// waveform, or for a track shorter than 16 bars.
pub fn bar_features(track: &Track) -> Option<BarFeatures> {
    let wave = &track.waveform;
    let slices = wave.levels.first()?;
    if track.bpm <= 0.0 || slices.is_empty() || wave.bins_per_second <= 0.0 {
        return None;
    }
    // Bars start at the first bar line at or after the start (bar lines
    // every `bar` beats from beat 0, as the waveform draws them).
    let bar = track.beats_per_bar();
    let first = (track.beat_at(0.0) / bar - 1e-6).ceil() * bar;
    let mut starts = Vec::new();
    let mut ends = Vec::new();
    let mut levels = Vec::new();
    let mut kicks = Vec::new();
    let slice = |s: f64| ((s * wave.bins_per_second) as usize).min(slices.len());
    loop {
        let beat = first + bar * starts.len() as f64;
        let (a, b) = (track.seconds_at(beat), track.seconds_at(beat + bar));
        if b > track.duration {
            break;
        }
        let (i, j) = (slice(a), slice(b));
        if i >= j {
            break;
        }
        // RMS bytes are square roots of the level; squared, they are levels.
        let mut sum = [0f32; 3];
        for bin in &slices[i..j] {
            for (k, s) in sum.iter_mut().enumerate() {
                *s += (bin[4 + k] as f32 / 255.0).powi(2);
            }
        }
        starts.push(a);
        ends.push(b);
        levels.push(sum.map(|s| s / (j - i) as f32));
        kicks.push(kick(slices, bar, |b| slice(track.seconds_at(beat + b))));
    }
    if levels.len() < MIN_TRACK_BARS {
        return None;
    }
    normalise(&mut levels);
    normalise_one(&mut kicks);
    let chroma = bar_chroma(&wave.chroma, &starts, &ends);
    Some(BarFeatures {
        starts,
        levels,
        kicks,
        chroma,
    })
}

/// [`detect`] with other settings.
pub fn detect_with(track: &Track, params: &Params) -> Vec<Phrase> {
    bar_features(track).map_or_else(Vec::new, |f| detect_bars(&f, params))
}

/// [`detect_with`] on bars already measured.
pub fn detect_bars(f: &BarFeatures, params: &Params) -> Vec<Phrase> {
    let novelty = f
        .chroma
        .as_deref()
        .map_or_else(|| vec![0.0; f.levels.len()], novelty);
    let cuts = segment(&f.levels, &novelty, params);
    from_cuts(f, &cuts, params.snap)
}

/// Phrases from sections that start on bars `cuts` (ascending, the first
/// 0), found any way: each is moved to the bass when `snap`, then named,
/// and neighbours of the same kind merge.
pub fn from_cuts(f: &BarFeatures, cuts: &[usize], snap: bool) -> Vec<Phrase> {
    let (levels, starts) = (&f.levels, &f.starts);
    let cuts = if snap {
        refine(levels, &f.kicks, cuts)
    } else {
        cuts.to_vec()
    };
    let repeats = repeats(levels, f.chroma.as_deref(), &cuts);
    let kinds = classify(levels, &cuts, &repeats);
    let energy = Energy::of(levels);
    let n = levels.len();
    let mut phrases: Vec<Phrase> = Vec::new();
    // The first bar of each phrase kept, for its energy.
    let mut first_bars: Vec<usize> = Vec::new();
    for (i, (&cut, kind)) in cuts.iter().zip(kinds).enumerate() {
        if phrases.last().is_some_and(|p| p.kind == kind) {
            continue;
        }
        phrases.push(Phrase {
            start: if i == 0 { 0.0 } else { starts[cut] },
            kind,
            energy: 0,
        });
        first_bars.push(cut);
    }
    for (i, p) in phrases.iter_mut().enumerate() {
        let end = first_bars.get(i + 1).copied().unwrap_or(n);
        p.energy = energy.of_bars(levels, first_bars[i], end);
    }
    // One phrase for the whole track says nothing.
    if phrases.len() < 2 {
        phrases.clear();
    }
    phrases
}

/// Each bar's chroma (12 pitch classes, unit length; zero for a silent
/// bar), from the analysis's chroma steps whose middle falls in the bar;
/// None when the analysis kept no chroma.
fn bar_chroma(chroma: &Chroma, starts: &[f64], ends: &[f64]) -> Option<Vec<[f32; 12]>> {
    if chroma.steps.is_empty() || chroma.per_second <= 0.0 {
        return None;
    }
    let rate = chroma.per_second;
    let steps = &chroma.steps;
    let bars = starts
        .iter()
        .zip(ends)
        .map(|(&a, &b)| {
            let first = ((a * rate - 0.5).ceil().max(0.0)) as usize;
            let last = ((b * rate - 0.5).ceil().max(0.0)) as usize;
            let mut range = first.min(steps.len())..last.min(steps.len());
            if range.is_empty() {
                // A bar shorter than a step: the step it sits in.
                let k = ((a + b) / 2.0 * rate) as usize;
                range = k.min(steps.len().saturating_sub(1))..(k + 1).min(steps.len());
            }
            let mut v = [0f32; 12];
            for step in &steps[range] {
                (0..12).for_each(|c| v[c] += step[c] as f32);
            }
            let len = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            if len > 1e-6 {
                v.iter_mut().for_each(|x| *x /= len);
            }
            v
        })
        .collect();
    Some(bars)
}

/// How alike two bars' harmony is, 0..1: the cosine of their chroma (both
/// silent count as alike).
fn chroma_sim(a: &[f32; 12], b: &[f32; 12]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let silent = |v: &[f32; 12]| v.iter().all(|&x| x == 0.0);
    match (silent(a), silent(b)) {
        (true, true) => 1.0,
        (false, false) => dot.clamp(0.0, 1.0),
        _ => 0.0,
    }
}

/// For each bar, how much the harmony changes as it starts (0 for the first
/// and last few): Foote's checkerboard novelty, the mean likeness of the
/// bars on the same side of the bar line minus that of bars on opposite
/// sides, over `NOVELTY_BARS` either way. A chord loop shorter than that
/// averages out, so only a real change (new chords, a vocal or lead
/// entering on new notes) stands out, even at the same loudness.
fn novelty(chroma: &[[f32; 12]]) -> Vec<f32> {
    let n = chroma.len();
    let l = NOVELTY_BARS;
    let mut out = vec![0.0; n];
    if n < 2 * l {
        return out;
    }
    for (i, o) in out.iter_mut().enumerate().take(n - l + 1).skip(l) {
        let (mut same, mut across) = (0.0, 0.0);
        for a in i - l..i + l {
            for b in i - l..i + l {
                let sim = chroma_sim(&chroma[a], &chroma[b]);
                if (a < i) == (b < i) {
                    same += sim;
                } else {
                    across += sim;
                }
            }
        }
        let pairs = (2 * l * l) as f32;
        *o = ((same - across) / pairs).max(0.0);
    }
    out
}

/// How alike two bars are, 0..1: their band levels, and their harmony
/// when known (a chroma cosine of 0.5 or less counts as unlike).
fn bar_sim(levels: &[[f32; 3]], chroma: Option<&[[f32; 12]]>, a: usize, b: usize) -> f32 {
    let w: f32 = BAND_WEIGHT.iter().sum();
    let d = ((0..3)
        .map(|k| BAND_WEIGHT[k] * (levels[a][k] - levels[b][k]).powi(2))
        .sum::<f32>()
        / w)
        .sqrt();
    let bands = (1.0 - d / BAND_APART).clamp(0.0, 1.0);
    match chroma {
        Some(c) => {
            let harmony = ((chroma_sim(&c[a], &c[b]) - 0.5) / 0.5).clamp(0.0, 1.0);
            0.5 * bands + 0.5 * harmony
        }
        None => bands,
    }
}

/// For each pair of sections (`cuts` are their first bars), whether the
/// later one plays the earlier one again: their bars match, in order, at
/// least `REPEAT_SIM` on average, with up to 2 bars' slack in where each
/// was cut, and neither is under half the other's length.
fn repeats(levels: &[[f32; 3]], chroma: Option<&[[f32; 12]]>, cuts: &[usize]) -> Vec<Vec<bool>> {
    let n = levels.len();
    let ends: Vec<usize> = cuts.iter().skip(1).copied().chain([n]).collect();
    let s = cuts.len();
    let mut out = vec![vec![false; s]; s];
    for x in 0..s {
        for y in x + 1..s {
            let (lx, ly) = (ends[x] - cuts[x], ends[y] - cuts[y]);
            if 2 * lx.min(ly) < lx.max(ly) {
                continue;
            }
            let best = (-2i64..=2)
                .filter_map(|shift| {
                    let a0 = cuts[x];
                    let b0 = cuts[y] as i64 + shift;
                    if b0 < 0 {
                        return None;
                    }
                    let b0 = b0 as usize;
                    let len = lx.min(ly).min(n.saturating_sub(b0));
                    (len >= MIN_EDGE_BARS).then(|| {
                        (0..len)
                            .map(|k| bar_sim(levels, chroma, a0 + k, b0 + k))
                            .sum::<f32>()
                            / len as f32
                    })
                })
                .fold(0.0, f32::max);
            if best >= REPEAT_SIM {
                out[x][y] = true;
                out[y][x] = true;
            }
        }
    }
    out
}

/// A track's energy scale: its bars' intensity (bass weighted) between
/// its 5th and 95th percentile becomes 1 to 10.
struct Energy {
    low: f32,
    high: f32,
}

impl Energy {
    fn bar(l: &[f32; 3]) -> f32 {
        0.6 * l[0] + 0.2 * l[1] + 0.2 * l[2]
    }

    fn of(levels: &[[f32; 3]]) -> Self {
        let mut v: Vec<f32> = levels.iter().map(Self::bar).collect();
        v.sort_by(f32::total_cmp);
        let at = |q: usize| v[(v.len() - 1) * q / 100];
        Energy {
            low: at(5),
            high: at(95),
        }
    }

    /// The energy of bars `a..b`, 1 to 10.
    fn of_bars(&self, levels: &[[f32; 3]], a: usize, b: usize) -> u8 {
        let mean = levels[a..b].iter().map(Self::bar).sum::<f32>() / (b - a).max(1) as f32;
        let span = (self.high - self.low).max(1e-6);
        let t = ((mean - self.low) / span).clamp(0.0, 1.0);
        (1.0 + 9.0 * t).round() as u8
    }
}

/// A bar's kick: how much louder the bass is on each beat's first
/// quarter (a sixteenth note) than over the rest of the beat, averaged over
/// the bar's `beats` beats. A bassline or a riser swelling under the beat has
/// none; drums do. `at` gives the waveform slice of a beat offset into the bar.
fn kick(slices: &[WaveformBin], beats: f64, at: impl Fn(f64) -> usize) -> f32 {
    let low = |i: usize, j: usize| {
        let n = j.saturating_sub(i);
        if n == 0 {
            return 0.0;
        }
        slices[i..j]
            .iter()
            .map(|b| (b[4] as f32 / 255.0).powi(2))
            .sum::<f32>()
            / n as f32
    };
    let count = beats.round().max(1.0) as usize;
    (0..count)
        .map(|b| {
            let b = b as f64;
            let (s, m, e) = (at(b), at(b + 0.25), at(b + 1.0));
            (low(s, m) - low(m, e)).max(0.0)
        })
        .sum::<f32>()
        / count as f32
}

/// Scales one measure so the track's loud bars (90th percentile) are 1.
fn normalise_one(v: &mut [f32]) {
    let mut s = v.to_vec();
    if s.is_empty() {
        return;
    }
    s.sort_by(f32::total_cmp);
    let top = s[(s.len() - 1) * 9 / 10].max(1e-6);
    v.iter_mut().for_each(|x| *x /= top);
}

/// Scales each band so the track's loud bars (90th percentile) are 1.
fn normalise(levels: &mut [[f32; 3]]) {
    for k in 0..3 {
        let mut v: Vec<f32> = levels.iter().map(|l| l[k]).collect();
        v.sort_by(f32::total_cmp);
        let top = v[(v.len() - 1) * 9 / 10].max(1e-6);
        levels.iter_mut().for_each(|l| l[k] /= top);
    }
}

/// The price of a section `len` bars long, or None where it isn't allowed;
/// `edge` for the first or last section.
fn length_price(len: usize, edge: bool, not_eight: f32) -> Option<f32> {
    if len > MAX_BARS || len < if edge { MIN_EDGE_BARS } else { MIN_BARS } {
        return None;
    }
    if !len.is_multiple_of(4) {
        return edge.then_some(NOT_FOUR + not_eight);
    }
    Some(if len.is_multiple_of(8) {
        0.0
    } else {
        not_eight
    })
}

/// The first bar of each section, ascending, starting with 0. A cut where
/// the harmony changes (`novelty`, one per bar) costs less.
fn segment(levels: &[[f32; 3]], novelty: &[f32], p: &Params) -> Vec<usize> {
    let n = levels.len();
    // Prefix sums of the weighted levels and their squares, so a section's
    // squared deviation from its mean is a few subtractions.
    let mut s1 = vec![[0f32; 3]; n + 1];
    let mut s2 = vec![0f32; n + 1];
    for (i, l) in levels.iter().enumerate() {
        let w = [0, 1, 2].map(|k| l[k] * p.band_weight[k]);
        s1[i + 1] = [0, 1, 2].map(|k| s1[i][k] + w[k]);
        s2[i + 1] = s2[i] + w.iter().map(|v| v * v).sum::<f32>();
    }
    let sse = |a: usize, b: usize| {
        let len = (b - a) as f32;
        s2[b] - s2[a] - (0..3).map(|k| (s1[b][k] - s1[a][k]).powi(2)).sum::<f32>() / len
    };
    // best[j]: the cheapest way to cover bars 0..j; from[j]: where its last
    // section starts.
    let mut best = vec![f32::INFINITY; n + 1];
    let mut from = vec![0usize; n + 1];
    best[0] = 0.0;
    for j in 1..=n {
        for i in j.saturating_sub(MAX_BARS)..j {
            if !best[i].is_finite() {
                continue;
            }
            let Some(price) = length_price(j - i, i == 0 || j == n, p.not_eight) else {
                continue;
            };
            let bonus = if i == 0 {
                0.0
            } else {
                p.novelty_weight * (novelty[i] - NOVELTY_FLOOR).max(0.0)
            };
            let cost = best[i] + sse(i, j) + p.per_section + price - bonus;
            if cost < best[j] {
                best[j] = cost;
                from[j] = i;
            }
        }
    }
    if !best[n].is_finite() {
        // No allowed split (can't happen from 16 bars up, but stay safe).
        return vec![0];
    }
    let mut cuts = Vec::new();
    let mut j = n;
    while j > 0 {
        j = from[j];
        cuts.push(j);
    }
    cuts.reverse();
    cuts
}

/// Moves each cut to where the bass actually comes in or drops out, up to
/// `SNAP_BARS` either way: the fit above prefers whole 8- and 16-bar
/// sections, so a kick entering on its own a few bars early would otherwise
/// end up inside the intro. The bass crosses halfway between the levels on
/// either side; the earliest crossing in reach wins. Where the kick
/// (`kicks`, see [`kick`]) changes too, it must cross with the bass, so a
/// bassline or riser swelling in a bar or two before the drums doesn't
/// pull the cut early.
fn refine(levels: &[[f32; 3]], kicks: &[f32], cuts: &[usize]) -> Vec<usize> {
    let n = levels.len();
    let low = |a: usize, b: usize| levels[a..b].iter().map(|l| l[0]).sum::<f32>() / (b - a) as f32;
    let kick = |a: usize, b: usize| kicks[a..b].iter().sum::<f32>() / (b - a) as f32;
    let mut out = cuts.to_vec();
    for i in 1..cuts.len() {
        let (a, c) = (out[i - 1], cuts[i]);
        let b = cuts.get(i + 1).copied().unwrap_or(n);
        let (before, after) = (low(a, c), low(c, b));
        if (after - before).abs() < SNAP_JUMP {
            continue;
        }
        let half = (before + after) / 2.0;
        let rises = after > before;
        // The kick, where it comes in or drops out with the bass.
        let (kick_before, kick_after) = (kick(a, c), kick(c, b));
        let (lo_kick, hi_kick) = if rises {
            (kick_before, kick_after)
        } else {
            (kick_after, kick_before)
        };
        let kick_half = (hi_kick - lo_kick >= KICK_JUMP && hi_kick >= KICK_RATIO * lo_kick)
            .then_some((kick_before + kick_after) / 2.0);
        let kicked = |x: usize| {
            kick_half.is_none_or(|h| {
                let next = [kicks[x], kicks[(x + 1).min(n - 1)]];
                if rises {
                    next.iter().all(|&k| k >= h)
                } else {
                    next.iter().all(|&k| k < h)
                }
            })
        };
        // Both sides keep their least length.
        let min_left = if i == 1 { MIN_EDGE_BARS } else { MIN_BARS };
        let min_right = if i + 1 == cuts.len() {
            MIN_EDGE_BARS
        } else {
            MIN_BARS
        };
        let lo = c.saturating_sub(SNAP_BARS).max(a + min_left);
        let hi = (c + SNAP_BARS).min(b.saturating_sub(min_right));
        // A crossing: a bar on the old side of halfway, then two on the new.
        let crosses = |x: usize| {
            let next = [levels[x][0], levels[(x + 1).min(n - 1)][0]];
            if rises {
                levels[x - 1][0] < half && next.iter().all(|&l| l >= half)
            } else {
                levels[x - 1][0] >= half && next.iter().all(|&l| l < half)
            }
        };
        if let Some(x) = (lo..=hi).find(|&x| crosses(x) && kicked(x)) {
            out[i] = x;
        }
    }
    out
}

/// The kind of each section (`cuts` are their first bars; `repeats` says
/// which sections play another again, see [`repeats`]).
fn classify(levels: &[[f32; 3]], cuts: &[usize], repeats: &[Vec<bool>]) -> Vec<PhraseKind> {
    let n = levels.len();
    let mean = |a: usize, b: usize| {
        let mut m = [0f32; 3];
        for l in &levels[a..b] {
            (0..3).for_each(|k| m[k] += l[k] / (b - a) as f32);
        }
        m
    };
    let level = |m: [f32; 3]| (m[0] + m[1] + m[2]) / 3.0;
    let ends: Vec<usize> = cuts.iter().skip(1).copied().chain([n]).collect();
    let means: Vec<[f32; 3]> = cuts.iter().zip(&ends).map(|(&a, &b)| mean(a, b)).collect();
    let top_low = means.iter().map(|m| m[0]).fold(0.0, f32::max);
    let top_level = means.iter().map(|m| level(*m)).fold(0.0, f32::max);
    let drop: Vec<bool> = means
        .iter()
        .map(|m| m[0] >= DROP_SHARE * top_low && level(*m) >= DROP_SHARE * top_level)
        .collect();
    let chorus: Vec<bool> = means
        .iter()
        .map(|m| m[0] >= CHORUS_LOW_SHARE * top_low && level(*m) >= CHORUS_LEVEL_SHARE * top_level)
        .collect();
    let first_drop = drop.iter().position(|&d| d);
    let strong = |s: usize| drop[s] || chorus[s];
    let middle = |s: usize| s > 0 && s + 1 < cuts.len();
    // A section that plays a drop or chorus again, a little quieter (a
    // sparser last chorus, say), is that chorus coming back.
    let chorus_again: Vec<bool> = (0..cuts.len())
        .map(|s| {
            middle(s)
                && level(means[s]) >= 0.5 * top_level
                && (0..cuts.len()).any(|o| o != s && strong(o) && repeats[s][o])
        })
        .collect();
    // Songs: a strong part that comes back. Then a part short of it, with
    // the bass going, that also comes back is a verse, not a break.
    let song = (0..cuts.len())
        .any(|a| strong(a) && (0..cuts.len()).any(|b| b != a && strong(b) && repeats[a][b]));
    let verse: Vec<bool> = (0..cuts.len())
        .map(|s| {
            song && middle(s)
                && !strong(s)
                && means[s][0] >= VERSE_LOW_SHARE * top_low
                && level(means[s]) >= VERSE_LEVEL_SHARE * top_level
                && !rising(levels, cuts[s], ends[s])
                && (0..cuts.len()).any(|o| o != s && middle(o) && !strong(o) && repeats[s][o])
        })
        .collect();
    // The outro is the last section and whatever quieter ones lead into it
    // after the last strong section, drop or chorus: a full groove after
    // the last drop is not yet the outro.
    let last_strong = (0..cuts.len()).rposition(|s| drop[s] || chorus[s]);
    (0..cuts.len())
        .map(|s| {
            let strong_next = drop.get(s + 1) == Some(&true) || chorus.get(s + 1) == Some(&true);
            if drop[s] {
                PhraseKind::Drop
            } else if s == 0 {
                PhraseKind::Intro
            } else if s + 1 == cuts.len() {
                // The last section, short of a drop, is the outro even with
                // the groove still running.
                PhraseKind::Outro
            } else if chorus[s] || chorus_again[s] {
                PhraseKind::Chorus
            } else if verse[s] && last_strong.is_none_or(|l| s < l) {
                PhraseKind::Verse
            } else if last_strong.is_some_and(|l| s > l) {
                PhraseKind::Outro
            } else if first_drop.is_none_or(|f| s < f)
                || strong_next && rising(levels, cuts[s], ends[s])
            {
                // A lift into the first drop, or one that climbs into the next.
                PhraseKind::Build
            } else {
                PhraseKind::Breakdown
            }
        })
        .collect()
}

/// Whether the level climbs through bars `a..b`: its last quarter is
/// clearly louder than its first.
fn rising(levels: &[[f32; 3]], a: usize, b: usize) -> bool {
    let q = ((b - a) / 4).max(1);
    let avg = |r: &[[f32; 3]]| r.iter().map(|l| l[0] + l[1] + l[2]).sum::<f32>() / r.len() as f32;
    avg(&levels[b - q..b]) > avg(&levels[a..a + q]) * 1.25
}

/// The harmony-change curve the fit uses (see `novelty`), one per bar;
/// zeros without chroma. For phrase-bench.
pub fn harmony_novelty(f: &BarFeatures) -> Vec<f32> {
    f.chroma
        .as_deref()
        .map_or_else(|| vec![0.0; f.levels.len()], novelty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis;
    use crate::synth;
    use crate::track::{Source, Track};
    use std::sync::Arc;

    /// A synthetic track, analysed: its sections (intro, build, drop,
    /// breakdown, drop, outro) are each an eighth of it.
    fn analysed(bpm: f64, bars: usize, seed: u64) -> (Track, f64) {
        let bar = 240.0 / bpm;
        let duration = bars as f64 * bar;
        let audio = synth::render_with(bpm, 0.0, duration, seed);
        let a = analysis::analyse(&audio, Some(bpm));
        let mut t = Track {
            id: 0,
            artist: String::new(),
            title: String::new(),
            album: String::new(),
            genre: String::new(),
            rating: 0,
            bpm: 0.0,
            key: String::new(),
            duration,
            first_beat: 0.0,
            grid: Default::default(),
            source: Source::Synth { seed },
            waveform: Arc::new(a.waveform),
            audio: None,
            cover: None,
            info: Default::default(),
        };
        t.bpm = a.bpm;
        t.first_beat = a.first_beat;
        t.set_grid(a.grid);
        (t, bar)
    }

    #[test]
    fn phrases_are_kept_as_markers_beside_imported_ones() {
        let (mut t, _) = analysed(124.0, 128, 3);
        assert!(waveform_ready(&t));
        let p = detect(&t);
        let markers = to_markers(&p, t.duration);
        assert_eq!(markers.last().unwrap().end, Some(t.duration));
        let section = Marker {
            kind: MarkerKind::Section,
            seconds: 10.0,
            end: None,
            name: "Break 1".into(),
            color: None,
            detected: false,
        };
        t.info.markers = with_phrases(std::slice::from_ref(&section), markers.clone());
        // Kept without their energy, which is found again on load.
        let unknown = |p: &[Phrase]| -> Vec<Phrase> {
            p.iter().map(|p| Phrase { energy: 0, ..*p }).collect()
        };
        assert_eq!(stored(&t), unknown(&p));
        assert!(!imported(&t));
        // Found again: the old ones go, the section stays.
        t.info.markers = with_phrases(&t.info.markers, markers[..1].to_vec());
        assert_eq!(stored(&t), unknown(&p[..1]));
        assert!(t.info.markers.contains(&section));
        // Phrases from an import.
        t.info.markers.push(Marker {
            kind: MarkerKind::Phrase,
            detected: false,
            ..section
        });
        assert!(imported(&t));
        // Not ready while the waveform is still being made.
        t.duration *= 2.0;
        assert!(!waveform_ready(&t));
    }

    #[test]
    fn finds_the_sections_of_a_track() {
        let (t, bar) = analysed(124.0, 128, 3);
        let p = detect(&t);
        let kinds: Vec<_> = p.iter().map(|p| p.kind).collect();
        assert_eq!(kinds.first(), Some(&PhraseKind::Intro), "{p:?}");
        assert_eq!(kinds.last(), Some(&PhraseKind::Outro), "{p:?}");
        assert!(kinds.contains(&PhraseKind::Breakdown), "{p:?}");
        assert_eq!(
            kinds.iter().filter(|k| **k == PhraseKind::Drop).count(),
            2,
            "{p:?}"
        );
        // The breakdown starts where the synth's does (bar 64), give or take a bar.
        let breakdown = p.iter().find(|p| p.kind == PhraseKind::Breakdown).unwrap();
        assert!((breakdown.start / bar - 64.0).abs() <= 1.0, "{p:?}");
    }

    #[test]
    fn no_short_phrases() {
        for seed in 0..4 {
            let (t, bar) = analysed(128.0, 96, seed);
            let p = detect(&t);
            assert!(p.len() <= 8, "{p:?}");
            let ends = p.iter().skip(1).map(|p| p.start).chain([t.duration]);
            for (ph, end) in p.iter().zip(ends) {
                assert!(end - ph.start >= 4.0 * bar - 0.05, "{p:?}");
            }
        }
    }

    #[test]
    fn nothing_without_a_tempo_or_for_short_tracks() {
        let (mut t, _) = analysed(124.0, 64, 1);
        assert!(!detect(&t).is_empty());
        t.bpm = 0.0;
        t.grid = Default::default();
        assert!(detect(&t).is_empty());
        let (short, _) = analysed(124.0, 12, 1);
        assert!(detect(&short).is_empty());
    }

    #[test]
    fn segments_prefer_long_whole_phrases() {
        // 16 quiet bars, 32 loud, 3 bars of a blip, 13 loud, 16 quiet.
        let mut levels = vec![[0.2, 0.3, 0.3]; 16];
        levels.extend(vec![[1.0, 1.0, 1.0]; 32]);
        levels.extend(vec![[0.4, 0.8, 1.0]; 3]);
        levels.extend(vec![[1.0, 1.0, 1.0]; 13]);
        levels.extend(vec![[0.2, 0.3, 0.3]; 16]);
        let cuts = segment(&levels, &vec![0.0; levels.len()], &Params::default());
        assert!(cuts.contains(&16) && cuts.contains(&64), "{cuts:?}");
        let ends = cuts.iter().skip(1).copied().chain([levels.len()]);
        assert!(
            cuts.iter().zip(ends).all(|(a, b)| b - a >= MIN_BARS),
            "the blip is not its own phrase: {cuts:?}"
        );
    }

    #[test]
    fn the_intro_ends_where_the_kick_comes_in() {
        // 12 bars without bass, the kick alone for 4, then the full groove,
        // a break and the groove again: the fit alone likes a 16-bar intro.
        let mut levels = vec![[0.05, 0.4, 0.4]; 12];
        levels.extend(vec![[0.6, 0.45, 0.45]; 4]);
        levels.extend(vec![[1.0, 1.0, 1.0]; 32]);
        levels.extend(vec![[0.1, 0.6, 0.6]; 16]);
        levels.extend(vec![[1.0, 1.0, 1.0]; 16]);
        let kicks: Vec<f32> = levels.iter().map(|l| l[0]).collect();
        let cuts = refine(
            &levels,
            &kicks,
            &segment(&levels, &vec![0.0; levels.len()], &Params::default()),
        );
        assert_eq!(cuts.get(1), Some(&12), "{cuts:?}");
        // The others are where the bass changes already.
        assert!(cuts.contains(&48) && cuts.contains(&64), "{cuts:?}");
    }

    #[test]
    fn a_riser_before_the_drums_does_not_end_the_intro() {
        // 14 bars without bass, a bass swell (no kick) for 2, then the
        // drums: the intro ends where the kick comes in, not on the swell.
        let mut levels = vec![[0.05, 0.4, 0.4]; 14];
        levels.extend(vec![[0.6, 0.6, 0.4]; 2]);
        levels.extend(vec![[1.0, 1.0, 1.0]; 32]);
        levels.extend(vec![[0.1, 0.6, 0.6]; 16]);
        levels.extend(vec![[1.0, 1.0, 1.0]; 16]);
        let mut kicks = vec![0.0; 16];
        kicks.extend(vec![1.0; 32]);
        kicks.extend(vec![0.0; 16]);
        kicks.extend(vec![1.0; 16]);
        let cuts = refine(
            &levels,
            &kicks,
            &segment(&levels, &vec![0.0; levels.len()], &Params::default()),
        );
        assert_eq!(cuts.get(1), Some(&16), "{cuts:?}");
    }

    #[test]
    fn a_kick_is_a_hit_on_the_beat() {
        // 100 slices a beat: a hit on each beat's first sixteenth is a
        // kick; the same bass held through the beat is not.
        let bin = |low: u8| [0, 0, 0, 0, low, 0, 0, 0];
        let hits: Vec<WaveformBin> = (0..400)
            .map(|i| bin(if i % 100 < 25 { 200 } else { 20 }))
            .collect();
        let held: Vec<WaveformBin> = (0..400).map(|_| bin(200)).collect();
        let at = |b: f64| (b * 100.0) as usize;
        assert!(kick(&hits, 4.0, at) > 0.5, "{}", kick(&hits, 4.0, at));
        assert!(kick(&held, 4.0, at) < 1e-3);
    }

    #[test]
    fn seven_beat_bars_measure_on_their_bars() {
        let (mut t, _) = analysed(124.0, 64, 3);
        t.set_grid(t.beat_grid().with_beats_per_bar(7.0));
        assert_eq!(t.beats_per_bar(), 7.0);
        let f = bar_features(&t).expect("seven-beat bars");
        assert!(f.starts.len() >= MIN_TRACK_BARS);
        for w in f.starts.windows(2) {
            let beats = t.beat_at(w[1]) - t.beat_at(w[0]);
            assert!((beats - 7.0).abs() < 1e-3, "{beats} beats a bar");
        }
        let p = detect(&t);
        for phrase in p.iter().skip(1) {
            let bar = t.beat_at(phrase.start) / 7.0;
            assert!((bar - bar.round()).abs() < 1e-3, "bar {bar}");
        }
    }

    #[test]
    fn the_outro_starts_after_the_last_strong_section() {
        // Intro, drop, then the groove carries on until a quiet tail.
        let mut levels = vec![[0.3, 0.4, 0.4]; 16];
        levels.extend(vec![[1.0, 1.0, 1.0]; 16]);
        levels.extend(vec![[0.75, 0.75, 0.8]; 24]);
        levels.extend(vec![[0.1, 0.2, 0.2]; 16]);
        let cuts = [0, 16, 32, 56];
        use PhraseKind::*;
        assert_eq!(
            classify(&levels, &cuts, &none(cuts.len())),
            [Intro, Drop, Chorus, Outro]
        );
    }

    #[test]
    fn a_strong_section_short_of_the_peak_is_a_chorus() {
        // Intro, drop, main groove, break, drop, outro: 16 bars each, 8 for the break.
        let mut levels = vec![[0.3, 0.4, 0.4]; 16];
        levels.extend(vec![[1.0, 1.0, 1.0]; 16]);
        levels.extend(vec![[0.75, 0.75, 0.8]; 16]);
        levels.extend(vec![[0.1, 0.6, 0.6]; 8]);
        levels.extend(vec![[1.0, 1.0, 1.0]; 16]);
        levels.extend(vec![[0.3, 0.4, 0.4]; 16]);
        let cuts = [0, 16, 32, 48, 56, 72];
        use PhraseKind::*;
        assert_eq!(
            classify(&levels, &cuts, &none(cuts.len())),
            [Intro, Drop, Chorus, Breakdown, Drop, Outro]
        );
    }

    /// No section plays another again.
    fn none(sections: usize) -> Vec<Vec<bool>> {
        vec![vec![false; sections]; sections]
    }

    /// A unit chroma for the chord on these pitch classes.
    fn chord(classes: &[usize]) -> [f32; 12] {
        let mut v = [0f32; 12];
        for &c in classes {
            v[c] = 1.0 / (classes.len() as f32).sqrt();
        }
        v
    }

    #[test]
    fn harmony_changes_stand_out_but_chord_loops_do_not() {
        // A four-chord loop, one chord a bar, for 16 bars, then 16 bars of
        // two other chords.
        let (am, f, c, g) = (
            chord(&[9, 0, 4]),
            chord(&[5, 9, 0]),
            chord(&[0, 4, 7]),
            chord(&[7, 11, 2]),
        );
        let (dm, e) = (chord(&[2, 5, 9]), chord(&[4, 8, 11]));
        let mut bars: Vec<[f32; 12]> = (0..16).map(|i| [am, f, c, g][i % 4]).collect();
        bars.extend((0..16).map(|i| [dm, e][(i / 2) % 2]));
        let n = novelty(&bars);
        let peak = (0..n.len()).max_by(|&a, &b| n[a].total_cmp(&n[b])).unwrap();
        assert_eq!(peak, 16, "{n:?}");
        assert!(n[16] > 0.2, "{n:?}");
        // Inside the loop, next to nothing.
        assert!(n[8] < NOVELTY_FLOOR && n[24] < NOVELTY_FLOOR, "{n:?}");
    }

    #[test]
    fn a_change_of_chords_at_one_loudness_makes_a_cut() {
        // 48 bars all equally loud: only the harmony changes, at bar 24.
        let levels = vec![[0.8, 0.8, 0.8]; 48];
        let mut nov = vec![0.0; 48];
        nov[24] = 0.35;
        let cuts = segment(&levels, &nov, &Params::default());
        assert!(cuts.contains(&24), "{cuts:?}");
        // Without it, one long stretch is fine (cut only where lengths force it).
        let plain = segment(&levels, &[0.0; 48], &Params::default());
        assert!(!plain.contains(&24) || plain.len() > 2, "{plain:?}");
    }

    #[test]
    fn sections_played_again_are_found() {
        let a = chord(&[9, 0, 4]);
        let b = chord(&[2, 6, 9]);
        // Intro, part A, part B, part A a little quieter, part B, outro.
        let mut levels = vec![[0.2, 0.3, 0.3]; 8];
        let mut chroma = vec![a; 8];
        for (lv, ch) in [
            ([0.6, 0.6, 0.6], a),
            ([1.0, 1.0, 1.0], b),
            ([0.55, 0.6, 0.6], a),
            ([1.0, 1.0, 1.0], b),
        ] {
            levels.extend(vec![lv; 16]);
            chroma.extend(vec![ch; 16]);
        }
        levels.extend(vec![[0.2, 0.3, 0.3]; 8]);
        chroma.extend(vec![a; 8]);
        let cuts = [0, 8, 24, 40, 56, 72];
        let r = repeats(&levels, Some(&chroma), &cuts);
        assert!(r[1][3] && r[2][4], "{r:?}");
        assert!(!r[1][2] && !r[2][3], "{r:?}");
        // The same bands on other chords are not the same part.
        let mut other = chroma.clone();
        other[40..56].fill(chord(&[4, 8, 11]));
        assert!(!repeats(&levels, Some(&other), &cuts)[1][3]);
    }

    #[test]
    fn a_song_has_verses() {
        // Intro, verse, chorus, verse, chorus, outro.
        let mut levels = vec![[0.2, 0.3, 0.3]; 8];
        for lv in [
            [0.6, 0.6, 0.6],
            [1.0, 1.0, 1.0],
            [0.6, 0.6, 0.6],
            [1.0, 1.0, 1.0],
        ] {
            levels.extend(vec![lv; 16]);
        }
        levels.extend(vec![[0.2, 0.3, 0.3]; 8]);
        let cuts = [0, 8, 24, 40, 56, 72];
        let r = repeats(&levels, None, &cuts);
        use PhraseKind::*;
        assert_eq!(
            classify(&levels, &cuts, &r),
            [Intro, Verse, Drop, Verse, Drop, Outro]
        );
        // A dance track's break, between drops that repeat, stays a break:
        // the bass is gone.
        let mut dance = vec![[0.3, 0.4, 0.4]; 16];
        for lv in [[1.0, 1.0, 1.0], [0.1, 0.6, 0.6], [1.0, 1.0, 1.0]] {
            dance.extend(vec![lv; 16]);
        }
        dance.extend(vec![[0.3, 0.4, 0.4]; 16]);
        let cuts = [0, 16, 32, 48, 64];
        let r = repeats(&dance, None, &cuts);
        assert_eq!(
            classify(&dance, &cuts, &r),
            [Intro, Drop, Breakdown, Drop, Outro]
        );
    }

    #[test]
    fn energy_runs_from_the_quiet_parts_to_the_peak() {
        let (t, _) = analysed(124.0, 128, 3);
        let p = detect(&t);
        assert!(p.iter().all(|p| (1..=10).contains(&p.energy)), "{p:?}");
        let of = |k: PhraseKind| {
            p.iter()
                .filter(|p| p.kind == k)
                .map(|p| p.energy)
                .max()
                .unwrap()
        };
        assert!(of(PhraseKind::Drop) >= 8, "{p:?}");
        assert!(of(PhraseKind::Drop) > of(PhraseKind::Intro), "{p:?}");
        // The break, with the kick gone, is the quietest.
        let least = p.iter().map(|p| p.energy).min().unwrap();
        assert_eq!(of(PhraseKind::Breakdown), least, "{p:?}");
        assert!(least <= 3, "{p:?}");
    }

    #[test]
    fn analysis_keeps_the_harmony_for_phrases() {
        let (t, bar) = analysed(124.0, 32, 2);
        let c = &t.waveform.chroma;
        assert!(c.per_second > 1.0 && c.per_second < 2.0, "{}", c.per_second);
        assert!((c.steps.len() as f64 / c.per_second - 32.0 * bar).abs() < 2.0);
    }
}

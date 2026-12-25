//! The Arrangement: clips placed in song time on each track, automation
//! lanes under them, and the song's tempo lane, locators and loop brace.
//!
//! A track plays either its Session clip or the Arrangement, as in Live:
//! launching a Session clip takes the track off the Arrangement until
//! Back to Arrangement.

use crate::clip::Clip;
use serde::{Deserialize, Serialize};

/// A clip placed on a track's Arrangement: a window onto its notes or
/// recording, in song beats.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Placed {
    /// Where it starts in the song, in beats.
    pub start: f64,
    /// How long it plays, in beats.
    pub length: f64,
    /// Where in the clip it starts playing, in clip beats: from the
    /// clip's first beat, or from its loop start when it loops.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offset: f64,
    /// Plays the clip's loop round and round, else its content once from
    /// its first beat (silent past the end).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub looped: bool,
    /// Fades at its start and end, in beats (audio clips).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fade_in: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fade_out: f64,
    pub clip: Clip,
    /// The transition into it as the DJ played it, kept the first time a
    /// style redraws it so it can be brought back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_played: Option<AsPlayed>,
}

/// A transition's moves as played: how long the songs overlapped and the
/// lane points of both over the overlap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AsPlayed {
    /// The overlap, in beats.
    pub mix: f64,
    /// The outgoing song's points, in beats from the overlap's start.
    pub out: Vec<(Target, Vec<Point>)>,
    /// The incoming song's points, in beats from its start.
    #[serde(rename = "in")]
    pub inn: Vec<(Target, Vec<Point>)>,
}

impl Placed {
    pub fn new(start: f64, length: f64, clip: Clip) -> Placed {
        Placed {
            start,
            length,
            offset: 0.0,
            looped: false,
            fade_in: 0.0,
            fade_out: 0.0,
            clip,
            as_played: None,
        }
    }

    pub fn end(&self) -> f64 {
        self.start + self.length
    }
}

/// Sorts a track's placed clips by start and makes them not overlap: a
/// clip placed over another cuts the earlier one short, as in Live.
/// Clips with no length go.
pub fn tidy(clips: &mut Vec<Placed>) {
    clips.retain(|p| p.length > 1e-9 && p.start.is_finite());
    clips.sort_by(|a, b| a.start.total_cmp(&b.start));
    for i in 1..clips.len() {
        let next = clips[i].start;
        let prev = &mut clips[i - 1];
        if prev.end() > next {
            prev.length = next - prev.start;
            prev.fade_out = prev.fade_out.min(prev.length);
        }
    }
    clips.retain(|p| p.length > 1e-9);
}

/// Takes beats `from..to` out from under `clips`: clips across it are cut
/// at `from` and go on again from `to`, ones inside it go.
pub fn clear(clips: &mut Vec<Placed>, from: f64, to: f64) {
    let mut after = Vec::new();
    for p in clips.iter_mut() {
        if p.end() <= from || p.start >= to {
            continue;
        }
        if p.end() > to {
            let mut rest = p.clone();
            rest.trim_start(to);
            rest.fade_in = 0.0;
            after.push(rest);
        }
        p.length = (from - p.start).max(0.0);
        p.fade_out = p.fade_out.min(p.length);
    }
    clips.retain(|p| p.length > 1e-9);
    clips.extend(after);
    clips.sort_by(|a, b| a.start.total_cmp(&b.start));
}

/// The shortest a clip gets when trimmed, in beats.
pub const MIN_LENGTH: f64 = 1.0 / 16.0;

/// `beat` on the nearest line of a grid `grid` beats apart (0: as it is).
pub fn snap(beat: f64, grid: f64) -> f64 {
    if grid <= 0.0 {
        beat
    } else {
        (beat / grid).round() * grid
    }
}

impl Placed {
    /// Moves its left edge to `start`, keeping its right edge and what
    /// plays under it (a clip that doesn't loop can't start before its
    /// content does).
    pub fn trim_start(&mut self, start: f64) {
        let lowest = if self.looped {
            f64::NEG_INFINITY
        } else {
            self.start - self.offset
        };
        let start = start.max(lowest).min(self.end() - MIN_LENGTH);
        let d = start - self.start;
        self.start = start;
        self.length -= d;
        self.offset += d;
        self.fit_fades();
    }

    /// Moves its right edge to `end`.
    pub fn trim_end(&mut self, end: f64) {
        self.length = (end - self.start).max(MIN_LENGTH);
        self.fit_fades();
    }

    /// Slides what plays inside it by `beats` (later when positive),
    /// leaving the clip where it is.
    pub fn slip(&mut self, beats: f64) {
        self.offset -= beats;
        if !self.looped {
            self.offset = self.offset.max(0.0);
        }
    }

    /// Sets its fades, keeping them inside it.
    pub fn set_fades(&mut self, fade_in: f64, fade_out: f64) {
        self.fade_in = fade_in.max(0.0);
        self.fade_out = fade_out.max(0.0);
        self.fit_fades();
    }

    fn fit_fades(&mut self) {
        self.fade_in = self.fade_in.min(self.length);
        self.fade_out = self.fade_out.min(self.length - self.fade_in);
    }

    /// Cuts it at song beat `at` into two clips that play as it did:
    /// it keeps the part before, and the part after is returned. None when
    /// `at` isn't inside it.
    pub fn split(&mut self, at: f64) -> Option<Placed> {
        if at <= self.start + 1e-6 || at >= self.end() - 1e-6 {
            return None;
        }
        let mut after = self.clone();
        after.start = at;
        after.length = self.end() - at;
        after.offset = self.offset + (at - self.start);
        after.fade_in = 0.0;
        after.fade_out = self.fade_out.min(after.length);
        self.length = at - self.start;
        self.fade_out = 0.0;
        self.fade_in = self.fade_in.min(self.length);
        Some(after)
    }
}

/// Moves the lanes' points from song beat `from` to `to` by `by` beats,
/// as they go with a clip moved there; points already where they land go.
pub fn move_lanes(lanes: &mut [Lane], from: f64, to: f64, by: f64) {
    if by == 0.0 {
        return;
    }
    let inside = |b: f64| b >= from - 1e-9 && b <= to + 1e-9;
    for lane in lanes {
        let (mut moving, staying): (Vec<Point>, Vec<Point>) =
            lane.points.iter().partition(|p| inside(p.beat));
        for p in &mut moving {
            p.beat += by;
        }
        lane.points = staying
            .into_iter()
            .filter(|p| !(p.beat >= from + by - 1e-9 && p.beat <= to + by + 1e-9))
            .chain(moving)
            .collect();
        lane.points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    }
}

/// Takes out a stretch of the song from `start` to `end` on every track
/// and closes the gap: clips, lane points, locators and tempo points after
/// it move earlier by its length. Clips inside it go; a clip that crosses
/// an edge is cut there.
pub fn delete_time(
    tracks: &mut [(&mut Vec<Placed>, &mut Vec<Lane>)],
    timeline: &mut Timeline,
    start: f64,
    end: f64,
) {
    let len = end - start;
    if len <= 0.0 {
        return;
    }
    let shift = |b: f64| if b >= end { b - len } else { b };
    for (clips, lanes) in tracks.iter_mut() {
        let mut out = Vec::with_capacity(clips.len());
        for mut p in clips.drain(..) {
            if p.end() <= start {
                out.push(p);
            } else if p.start >= end {
                p.start -= len;
                out.push(p);
            } else {
                // It crosses the stretch: keep what is outside it.
                let mut tail = None;
                if p.end() > end {
                    let mut t = p.clone();
                    t.trim_start(end);
                    if !t.looped && t.start > end + 1e-9 {
                        // Its content started inside the stretch.
                        t.start = end;
                    }
                    t.start -= len;
                    tail = Some(t);
                }
                if p.start < start {
                    p.trim_end(start);
                    out.push(p);
                }
                out.extend(tail);
            }
        }
        **clips = out;
        for lane in lanes.iter_mut() {
            lane.points.retain(|pt| pt.beat < start || pt.beat >= end);
            for pt in &mut lane.points {
                pt.beat = shift(pt.beat);
            }
        }
    }
    timeline
        .locators
        .retain(|l| l.beat < start || l.beat >= end);
    for l in &mut timeline.locators {
        l.beat = shift(l.beat);
    }
    timeline.tempo.retain(|p| p.beat < start || p.beat >= end);
    for p in &mut timeline.tempo {
        p.beat = shift(p.beat);
    }
}

/// A point on an automation lane: the value from `beat`, and how it bends
/// on the way to the next point (0 straight, towards 1 slow then fast,
/// towards -1 fast then slow).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub beat: f64,
    pub value: f32,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub curve: f32,
}

impl Point {
    pub fn new(beat: f64, value: f32) -> Point {
        Point {
            beat,
            value,
            curve: 0.0,
        }
    }
}

/// What a lane moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// The track's fader, 0..1 as the fader shows it.
    Volume,
    /// The track's pan, 0 (left) to 1 (right).
    Pan,
    /// A knob of the track's built-in sound (see `sound::params`).
    Param(usize),
    /// A setting of a built-in device, by its place in the chain.
    Device { device: usize, index: usize },
}

/// An automation lane: a target and its points, sorted by beat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lane {
    pub target: Target,
    pub points: Vec<Point>,
}

impl Lane {
    pub fn value_at(&self, beat: f64) -> Option<f32> {
        value_at(&self.points, beat)
    }
}

/// The value of sorted `points` at `beat`: the first point's value before
/// it, the last one's after it, and on the way between two points along
/// the first one's curve.
pub fn value_at(points: &[Point], beat: f64) -> Option<f32> {
    let first = points.first()?;
    if beat <= first.beat {
        return Some(first.value);
    }
    // The first point after `beat`.
    let i = points.partition_point(|p| p.beat <= beat);
    if i == points.len() {
        return points.last().map(|p| p.value);
    }
    let (a, b) = (points[i - 1], points[i]);
    let span = b.beat - a.beat;
    if span <= 1e-12 {
        return Some(b.value);
    }
    let t = ((beat - a.beat) / span) as f32;
    Some(a.value + (b.value - a.value) * bend(t, a.curve))
}

/// `t` (0..1) bent by `curve` (-1..1).
fn bend(t: f32, curve: f32) -> f32 {
    let c = curve.clamp(-1.0, 1.0);
    if c.abs() < 1e-4 {
        t
    } else if c > 0.0 {
        t.powf(1.0 + 4.0 * c)
    } else {
        1.0 - (1.0 - t).powf(1.0 - 4.0 * c)
    }
}

/// A named place in the song.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Locator {
    pub name: String,
    pub beat: f64,
}

/// The loop brace: while it's on, playing past its end goes back to its
/// start.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Brace {
    pub start: f64,
    pub end: f64,
    pub on: bool,
}

impl Default for Brace {
    fn default() -> Brace {
        Brace {
            start: 0.0,
            end: 16.0,
            on: false,
        }
    }
}

impl Brace {
    /// Its start and end while it is on and not empty.
    pub fn active(&self) -> Option<(f64, f64)> {
        (self.on && self.end > self.start + 1e-6).then_some((self.start, self.end))
    }
}

/// The song's own lanes and marks: what isn't on any one track.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    /// Tempo in BPM by beat; empty keeps the set's tempo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tempo: Vec<Point>,
    /// Sorted by beat.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locators: Vec<Locator>,
    #[serde(default)]
    pub brace: Brace,
}

impl Timeline {
    pub fn is_empty(&self) -> bool {
        *self == Timeline::default()
    }

    /// The tempo lane's BPM at `beat`, if it has points.
    pub fn tempo_at(&self, beat: f64) -> Option<f64> {
        value_at(&self.tempo, beat).map(|v| (v as f64).clamp(20.0, 999.0))
    }

    /// Seconds from the song's start to `beat`, following the tempo lane
    /// (`tempo` where it has no points).
    pub fn seconds_at(&self, beat: f64, tempo: f64) -> f64 {
        if self.tempo.is_empty() {
            return beat * 60.0 / tempo.max(1.0);
        }
        // A step at a time: the lane bends between points.
        let mut s = 0.0;
        let mut b = 0.0;
        while b < beat {
            let step = (beat - b).min(1.0);
            let bpm = self.tempo_at(b + step / 2.0).unwrap_or(tempo);
            s += step * 60.0 / bpm;
            b += step;
        }
        s
    }

    /// Sorts the lanes and locators by beat.
    pub fn tidy(&mut self) {
        self.tempo.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        self.locators.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    }
}

/// A placed clip as the audio thread plays it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arranged {
    pub start: f64,
    pub end: f64,
    /// The beat the clip's beat 0 (or loop start) falls on: the beat it
    /// would have been launched on.
    pub launched: f64,
    pub fade_in: f64,
    pub fade_out: f64,
}

impl Arranged {
    /// The fades' gain at song beat `beat`.
    pub fn fade(&self, beat: f64) -> f32 {
        let mut g = 1.0f64;
        if self.fade_in > 0.0 {
            g = g.min((beat - self.start) / self.fade_in);
        }
        if self.fade_out > 0.0 {
            g = g.min((self.end - beat) / self.fade_out);
        }
        g.clamp(0.0, 1.0) as f32
    }
}

/// `p` as the audio thread plays it: where it sits, and the clip made to
/// play from beat 0 (looping only when placed looping).
pub fn compile(p: &Placed) -> (Arranged, Clip) {
    let at = Arranged {
        start: p.start,
        end: p.end(),
        launched: p.start - p.offset,
        fade_in: p.fade_in.max(0.0),
        fade_out: p.fade_out.max(0.0),
    };
    let clip = if p.looped || p.clip.stages.is_some() {
        p.clip.playable()
    } else {
        let mut once = p.clip.playable();
        let beats = (p.offset + p.length).max(1e-6);
        once.beats = beats;
        if let Some(a) = once.audio.as_mut() {
            a.start = 0.0;
        } else {
            once.notes = p
                .clip
                .notes
                .iter()
                .filter(|n| !n.muted && n.start >= 0.0 && n.start < beats)
                .copied()
                .collect();
        }
        once
    };
    (at, clip)
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_zero_f32(v: &f32) -> bool {
    *v == 0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::Note;

    #[test]
    fn lanes_hold_before_and_after_and_bend_between() {
        let pts = [
            Point::new(4.0, 0.0),
            Point {
                beat: 8.0,
                value: 1.0,
                curve: 1.0,
            },
            Point::new(12.0, 0.5),
        ];
        assert_eq!(value_at(&pts, 0.0), Some(0.0));
        assert_eq!(value_at(&pts, 6.0), Some(0.5));
        // Slow then fast on the way down from 1 to 0.5.
        let v = value_at(&pts, 10.0).unwrap();
        assert!(v > 0.9, "{v}");
        assert_eq!(value_at(&pts, 20.0), Some(0.5));
        assert_eq!(value_at(&[], 3.0), None);
    }

    #[test]
    fn a_clip_placed_over_another_cuts_it_short() {
        let c = Clip::new("c", 4.0, vec![Note::new(0.0, 1.0, 60, 1.0)]);
        let mut clips = vec![
            Placed::new(8.0, 8.0, c.clone()),
            Placed::new(0.0, 12.0, c.clone()),
            Placed::new(20.0, 0.0, c),
        ];
        tidy(&mut clips);
        assert_eq!(clips.len(), 2);
        assert_eq!((clips[0].start, clips[0].length), (0.0, 8.0));
        assert_eq!(clips[1].start, 8.0);
    }

    #[test]
    fn a_once_clip_plays_its_notes_from_beat_0_without_looping() {
        let c = Clip::with_loop(
            "c",
            4.0,
            4.0,
            vec![Note::new(1.0, 1.0, 60, 1.0), Note::new(5.0, 1.0, 62, 1.0)],
        );
        let mut p = Placed::new(16.0, 6.0, c);
        p.offset = 1.0;
        let (at, clip) = compile(&p);
        assert_eq!(at.launched, 15.0);
        assert_eq!(clip.beats, 7.0);
        assert_eq!(clip.notes.len(), 2);
        p.looped = true;
        let (_, clip) = compile(&p);
        // The loop (beats 4..8) from its start.
        assert_eq!(clip.beats, 4.0);
        assert_eq!(clip.notes.len(), 1);
        assert_eq!(clip.notes[0].start, 1.0);
    }

    fn placed(start: f64, length: f64) -> Placed {
        Placed::new(start, length, Clip::new("c", 64.0, vec![]))
    }

    #[test]
    fn snapping_goes_to_the_nearest_line() {
        assert_eq!(snap(5.9, 4.0), 4.0);
        assert_eq!(snap(6.1, 4.0), 8.0);
        assert_eq!(snap(6.1, 0.0), 6.1);
    }

    #[test]
    fn trimming_keeps_the_audio_where_it_was() {
        let mut p = placed(16.0, 16.0);
        p.offset = 4.0;
        p.trim_start(20.0);
        assert_eq!((p.start, p.length, p.offset), (20.0, 12.0, 8.0));
        // Not before its content starts.
        p.trim_start(0.0);
        assert_eq!((p.start, p.length, p.offset), (12.0, 20.0, 0.0));
        p.trim_end(13.0);
        assert_eq!(p.length, 1.0);
        p.trim_end(5.0);
        assert_eq!(p.length, MIN_LENGTH);
    }

    #[test]
    fn slipping_moves_the_content_not_the_clip() {
        let mut p = placed(16.0, 16.0);
        p.offset = 4.0;
        p.slip(1.0);
        assert_eq!((p.start, p.offset), (16.0, 3.0));
        p.slip(10.0);
        assert_eq!(p.offset, 0.0);
    }

    #[test]
    fn a_split_plays_as_before() {
        let mut p = placed(16.0, 16.0);
        p.offset = 2.0;
        p.set_fades(1.0, 2.0);
        let after = p.split(20.0).unwrap();
        assert_eq!(
            (p.start, p.length, p.fade_in, p.fade_out),
            (16.0, 4.0, 1.0, 0.0)
        );
        assert_eq!((after.start, after.length, after.offset), (20.0, 12.0, 6.0));
        assert_eq!((after.fade_in, after.fade_out), (0.0, 2.0));
        assert!(p.split(16.0).is_none());
        assert!(p.split(30.0).is_none());
    }

    #[test]
    fn fades_stay_inside_the_clip() {
        let mut p = placed(0.0, 4.0);
        p.set_fades(3.0, 3.0);
        assert_eq!((p.fade_in, p.fade_out), (3.0, 1.0));
    }

    #[test]
    fn deleting_time_closes_the_gap_on_every_track() {
        let mut a = vec![placed(0.0, 8.0), placed(8.0, 8.0), placed(16.0, 8.0)];
        let mut b = vec![placed(4.0, 16.0)];
        let mut la = vec![Lane {
            target: Target::Volume,
            points: vec![
                Point::new(2.0, 0.0),
                Point::new(10.0, 1.0),
                Point::new(20.0, 0.5),
            ],
        }];
        let mut lb = Vec::new();
        let mut t = Timeline {
            locators: vec![
                Locator {
                    name: "1".into(),
                    beat: 0.0,
                },
                Locator {
                    name: "2".into(),
                    beat: 8.0,
                },
                Locator {
                    name: "3".into(),
                    beat: 16.0,
                },
            ],
            ..Timeline::default()
        };
        delete_time(
            &mut [(&mut a, &mut la), (&mut b, &mut lb)],
            &mut t,
            8.0,
            16.0,
        );
        assert_eq!(a.len(), 2);
        assert_eq!((a[1].start, a[1].length), (8.0, 8.0));
        // Cut at both edges and joined up.
        assert_eq!(b.len(), 2);
        assert_eq!((b[0].start, b[0].length), (4.0, 4.0));
        assert_eq!((b[1].start, b[1].length, b[1].offset), (8.0, 4.0, 12.0));
        let beats: Vec<f64> = la[0].points.iter().map(|p| p.beat).collect();
        assert_eq!(beats, [2.0, 12.0]);
        let marks: Vec<f64> = t.locators.iter().map(|l| l.beat).collect();
        assert_eq!(marks, [0.0, 8.0]);
    }

    #[test]
    fn lanes_move_with_a_clip() {
        let mut lanes = vec![Lane {
            target: Target::Volume,
            points: vec![
                Point::new(0.0, 0.0),
                Point::new(4.0, 1.0),
                Point::new(8.0, 0.0),
                Point::new(12.0, 0.5),
            ],
        }];
        move_lanes(&mut lanes, 4.0, 8.0, 6.0);
        let beats: Vec<f64> = lanes[0].points.iter().map(|p| p.beat).collect();
        assert_eq!(beats, [0.0, 10.0, 14.0]);
    }

    #[test]
    fn seconds_follow_the_tempo_lane() {
        let mut t = Timeline::default();
        assert_eq!(t.seconds_at(8.0, 120.0), 4.0);
        t.tempo = vec![Point::new(0.0, 60.0)];
        assert!((t.seconds_at(8.0, 120.0) - 8.0).abs() < 1e-9);
    }

    #[test]
    fn fades_ramp_at_both_ends() {
        let a = Arranged {
            start: 0.0,
            end: 8.0,
            launched: 0.0,
            fade_in: 2.0,
            fade_out: 4.0,
        };
        assert_eq!(a.fade(1.0), 0.5);
        assert_eq!(a.fade(3.0), 1.0);
        assert_eq!(a.fade(6.0), 0.5);
    }
}

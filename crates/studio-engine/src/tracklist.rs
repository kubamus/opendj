//! A mixed set's tracklist: the songs on the Arrangement's deck tracks in
//! the order they come in, and the edits a DJ makes to it (reorder, add,
//! swap). Each edit lays the songs out again one after the other: a song
//! keeps its length and how long it overlaps the one before (its mix in),
//! the decks alternate, and its lane points and locator go with it.

use crate::arrangement::{AsPlayed, Lane, Locator, Placed, Point, Target, Timeline};
use crate::clip::Track;

/// The track that holds the recording itself: not part of the tracklist.
pub const REFERENCE: &str = "Reference";

/// How long a song dropped in overlaps the one before, in beats.
pub const MIX_BEATS: f64 = 32.0;

/// A song in the set: where its clip is.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub track: usize,
    pub index: usize,
    pub start: f64,
    pub end: f64,
}

/// The songs on the deck tracks (every audio clip on a track other than
/// the Reference, but for stretches of the recording itself, such as a
/// scratch), in the order they come in.
pub fn entries(tracks: &[Track]) -> Vec<Entry> {
    let recording: Vec<&std::path::Path> = tracks
        .iter()
        .filter(|t| t.name == REFERENCE)
        .flat_map(|t| &t.arrangement)
        .filter_map(|p| p.clip.audio.as_ref().map(|a| a.path.as_path()))
        .collect();
    let recording = recording.as_slice();
    let mut out: Vec<Entry> = tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| !beside_the_songs(t))
        .flat_map(|(ti, t)| {
            t.arrangement
                .iter()
                .enumerate()
                .filter(move |(_, p)| {
                    p.clip
                        .audio
                        .as_ref()
                        .is_some_and(|a| !recording.contains(&a.path.as_path()))
                })
                .map(move |(i, p)| Entry {
                    track: ti,
                    index: i,
                    start: p.start,
                    end: p.end(),
                })
        })
        .collect();
    out.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.track.cmp(&b.track)));
    out
}

/// Whether the set has an audio track (not the Reference) for songs.
pub fn can_add(tracks: &[Track]) -> bool {
    tracks
        .iter()
        .any(|t| !beside_the_songs(t) && t.sound == crate::clip::Sound::Audio)
}

/// The Reference, and a recorded set's Mic and Aux tracks: they play
/// beside the songs, not in the tracklist.
pub fn beside_the_songs(t: &Track) -> bool {
    t.name == REFERENCE || t.arrangement.iter().any(is_input)
}

/// Whether a clip plays a recorded set's Mic or Aux input.
pub fn is_input(p: &Placed) -> bool {
    p.clip.audio.as_ref().is_some_and(|a| {
        a.path
            .parent()
            .and_then(|d| d.file_name())
            .is_some_and(|d| d == opendj_engine::recorder::INPUTS_DIR)
    })
}

/// A song lifted out of the Arrangement to be laid out again.
#[derive(Clone, Debug)]
pub struct Item {
    pub placed: Placed,
    /// How long it overlaps the song before it, in beats.
    pub mix_in: f64,
    /// Its lane points, in beats from its start.
    pub lanes: Vec<(Target, Vec<Point>)>,
    /// Its locators' names (a locator where it starts).
    pub locators: Vec<String>,
    /// Its place in the list before the edit (none for a new song): a
    /// song that follows another one now loses its as-played transition.
    pub was: Option<usize>,
}

impl Item {
    /// A new song, crossfading in over `mix_in` beats and out over
    /// `mix_out`.
    pub fn new(placed: Placed, mix_in: f64, mix_out: f64) -> Item {
        let len = placed.length;
        let full = crate::control::UNITY;
        let (mix_in, mix_out) = (mix_in.min(len / 2.0), mix_out.min(len / 2.0));
        let mut points = Vec::new();
        if mix_in > 0.0 {
            points.push(Point::new(0.0, 0.0));
        }
        points.push(Point::new(mix_in, full));
        points.push(Point::new(len - mix_out, full));
        if mix_out > 0.0 {
            points.push(Point::new(len, 0.0));
        }
        Item {
            placed,
            mix_in,
            lanes: vec![(Target::Volume, points)],
            locators: Vec::new(),
            was: None,
        }
    }
}

/// What to do to the list.
#[derive(Clone, Debug)]
pub enum Edit {
    /// Move song `from` so it plays at place `to` (counted before the move).
    Move { from: usize, to: usize },
    /// Put a new song before place `at` (the list's length: at the end),
    /// overlapping the song before by `mix` beats.
    Insert { at: usize, placed: Placed, mix: f64 },
    /// Play another song at place `at`: on the same beat, keeping the mix
    /// in and out, as long as the old one or the new one's length if less.
    Swap { at: usize, placed: Placed },
    /// Take song `at` out, its lane points and locator with it; the songs
    /// after it come in sooner.
    Remove { at: usize },
    /// Song `at`'s transition from the one before: it overlaps it by
    /// `beats` (the songs after it move with it) and, with a style, the
    /// two songs' moves over the overlap are drawn in that style.
    Transition {
        at: usize,
        beats: f64,
        style: Option<Style>,
    },
}

/// How a transition moves, as Automix's styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Each song's volume fades across the whole overlap.
    Smooth,
    /// The incoming song comes up with its bass out; halfway the basses
    /// swap and the outgoing song fades.
    BassSwap,
    /// As Smooth, while the outgoing song is high-passed away.
    Filter,
    /// Over in a beat, halfway through.
    Cut,
    /// Back to how the DJ played it (when a style redrew it).
    AsPlayed,
}

impl Style {
    pub const ALL: [Style; 4] = [Style::Smooth, Style::BassSwap, Style::Filter, Style::Cut];

    pub fn name(self) -> &'static str {
        match self {
            Style::Smooth => "Smooth",
            Style::BassSwap => "Bass swap",
            Style::Filter => "Filter",
            Style::Cut => "Cut",
            Style::AsPlayed => "As played",
        }
    }
}

/// Applies `edit` to the set's songs and lays them out again. Returns the
/// place of the song the edit was about, afterwards. Nothing changes when
/// the place isn't there.
pub fn apply(tracks: &mut [Track], timeline: &mut Timeline, edit: Edit) -> Option<usize> {
    let list = entries(tracks);
    let mut decks: Vec<usize> = list.iter().map(|e| e.track).collect();
    decks.sort_unstable();
    decks.dedup();
    // A mix takes two decks: with fewer in use, the next audio tracks join
    // in. Songs only play on audio tracks.
    while decks.len() < 2 {
        let spare = tracks.iter().enumerate().position(|(i, t)| {
            !beside_the_songs(t) && !decks.contains(&i) && t.sound == crate::clip::Sound::Audio
        });
        match spare {
            Some(i) => decks.push(i),
            None => break,
        }
    }
    decks.sort_unstable();
    let first = decks.first().copied()?;
    match &edit {
        Edit::Move { from, to } if *from >= list.len() || *to > list.len() => return None,
        Edit::Insert { at, .. } if *at > list.len() => return None,
        Edit::Swap { at, .. } | Edit::Remove { at } if *at >= list.len() => return None,
        Edit::Transition { at, .. } if *at == 0 || *at >= list.len() => return None,
        _ => {}
    }
    let origin = list.first().map_or(0.0, |e| e.start);
    // The DJ Mixer the decks share (the same place on each), for styles.
    let mixer = tracks[first]
        .devices
        .iter()
        .position(|d| matches!(d.builtin, Some(crate::devices::Settings::DjMixer(_))));
    let mut items = lift(tracks, timeline, &list);
    let at = match edit {
        Edit::Move { from, to } => {
            let item = items.remove(from);
            let to = if to > from { to - 1 } else { to };
            items.insert(to, item);
            // A song that opened the set and now follows another takes
            // the mix in of the song that opens it now.
            if from == 0 || to == 0 {
                let opener = items[0].mix_in;
                if let Some(old) = items.iter_mut().skip(1).find(|i| i.mix_in == 0.0) {
                    old.mix_in = opener;
                }
                items[0].mix_in = 0.0;
            }
            to
        }
        Edit::Insert { at, placed, mix } => {
            let next_mix = items.get(at).map_or(0.0, |i| i.mix_in);
            let mix_in = if at == 0 { 0.0 } else { mix.max(0.0) };
            items.insert(at, Item::new(placed, mix_in, next_mix));
            at
        }
        Edit::Remove { at } => {
            items.remove(at);
            at
        }
        Edit::Transition {
            at,
            beats,
            style: Some(Style::AsPlayed),
        } => {
            let _ = beats;
            restore(&mut items, at, mixer);
            at
        }
        Edit::Transition { at, beats, style } => {
            if style.is_some() && items[at].placed.as_played.is_none() {
                items[at].placed.as_played = Some(keep(&items, at));
            }
            items[at].mix_in = beats.max(1.0);
            if let Some(style) = style {
                shape(&mut items, at, style, mixer);
            }
            at
        }
        Edit::Swap { at, mut placed } => {
            let old = &items[at];
            placed.length = placed.length.min(old.placed.length).max(1.0);
            placed.fade_in = old.placed.fade_in.min(placed.length);
            placed.fade_out = old.placed.fade_out.min(placed.length - placed.fade_in);
            let lanes = old
                .lanes
                .iter()
                .map(|(t, pts)| {
                    let mut pts = pts.clone();
                    // The mix out (the old song's second half) ends where
                    // the new song does.
                    let cut = old.placed.length - placed.length;
                    if cut > 0.0 {
                        let half = old.placed.length / 2.0;
                        for p in pts.iter_mut().filter(|p| p.beat > half) {
                            p.beat = (p.beat - cut).max(placed.length / 2.0);
                        }
                        pts.sort_by(|a, b| a.beat.total_cmp(&b.beat));
                    }
                    (*t, pts)
                })
                .collect();
            items[at] = Item {
                placed,
                mix_in: old.mix_in,
                lanes,
                locators: old.locators.clone(),
                was: None,
            };
            at
        }
    };
    // A song that follows another one than before loses how it was
    // played in.
    for k in 0..items.len() {
        let same =
            k > 0 && items[k].was.is_some() && items[k].was == items[k - 1].was.map(|w| w + 1);
        if !same {
            items[k].placed.as_played = None;
        }
    }
    // The deck the first song was on stays first.
    if let Some(e) = list.first() {
        let k = decks.iter().position(|&d| d == e.track).unwrap_or(0);
        decks.rotate_left(k);
    }
    lay_out(tracks, timeline, &decks, first, origin, items);
    Some(at)
}

/// Lays `songs` out after the set's songs, in order, the decks taking
/// turns, each overlapping the one before by `mix` beats, with a locator
/// at each named after it: a playlist, crate or History set opened as a
/// mix. Returns how many went in (none without an audio track).
pub fn add_list(
    tracks: &mut [Track],
    timeline: &mut Timeline,
    songs: Vec<Placed>,
    mix: f64,
) -> usize {
    let before = entries(tracks).len();
    for placed in songs {
        let at = entries(tracks).len();
        if apply(tracks, timeline, Edit::Insert { at, placed, mix }).is_none() {
            break;
        }
    }
    let list = entries(tracks);
    for e in &list[before.min(list.len())..] {
        let name = tracks[e.track].arrangement[e.index].clip.name.clone();
        timeline.locators.push(Locator {
            name,
            beat: e.start,
        });
    }
    timeline.tidy();
    list.len() - before.min(list.len())
}

/// Takes the songs out of the tracks, with their lane points and
/// locators, in order.
fn lift(tracks: &mut [Track], timeline: &mut Timeline, list: &[Entry]) -> Vec<Item> {
    let mut items = Vec::with_capacity(list.len());
    let mut prev_end: Option<f64> = None;
    for e in list {
        let p = tracks[e.track].arrangement[e.index].clone();
        let mix_in = prev_end.map_or(0.0, |end| (end - e.start).max(0.0));
        prev_end = Some(prev_end.map_or(e.end, |end| end.max(e.end)));
        let mut lanes = Vec::new();
        for lane in &mut tracks[e.track].automation {
            let (mine, rest): (Vec<Point>, Vec<Point>) = lane
                .points
                .iter()
                .partition(|pt| pt.beat >= e.start - 1e-9 && pt.beat <= e.end + 1e-9);
            if !mine.is_empty() {
                lane.points = rest;
                lanes.push((
                    lane.target,
                    mine.into_iter()
                        .map(|pt| Point {
                            beat: pt.beat - e.start,
                            ..pt
                        })
                        .collect(),
                ));
            }
        }
        let (here, rest): (Vec<Locator>, Vec<Locator>) = timeline
            .locators
            .drain(..)
            .partition(|l| (l.beat - e.start).abs() < 1e-6);
        timeline.locators = rest;
        items.push(Item {
            placed: p,
            mix_in,
            lanes,
            locators: here.into_iter().map(|l| l.name).collect(),
            was: Some(items.len()),
        });
    }
    // The clips go last, from the back, so the indices hold.
    let mut gone: Vec<(usize, usize)> = list.iter().map(|e| (e.track, e.index)).collect();
    gone.sort_unstable_by(|a, b| b.cmp(a));
    for (t, i) in gone {
        tracks[t].arrangement.remove(i);
    }
    items
}

/// Draws song `at`'s transition from the one before in `style`: both
/// songs' volume, and with a DJ Mixer their low EQ and filter, over the
/// overlap (what they had there before goes).
fn shape(items: &mut [Item], at: usize, style: Style, mixer: Option<usize>) {
    let m = mix_of(items, at).min(items[at - 1].placed.length / 2.0);
    if m <= 0.0 {
        return;
    }
    let full = crate::control::UNITY;
    let out_len = items[at - 1].placed.length;
    let a = out_len - m;
    let half = m / 2.0;
    // A step lands just before its beat, so it reads as a switch.
    let step = (m / 64.0).min(0.25);
    let (out_vol, in_vol): (Moves, Moves) = match style {
        Style::Smooth | Style::Filter | Style::AsPlayed => {
            (vec![(a, full), (out_len, 0.0)], vec![(0.0, 0.0), (m, full)])
        }
        Style::BassSwap => (
            vec![(a, full), (a + half, full), (out_len, 0.0)],
            vec![(0.0, 0.0), (half, full), (m, full)],
        ),
        Style::Cut => (
            vec![
                (a, full),
                (a + half - step, full),
                (a + half, 0.0),
                (out_len, 0.0),
            ],
            vec![(0.0, 0.0), (half - step, 0.0), (half, full), (m, full)],
        ),
    };
    set_lane(&mut items[at - 1], Target::Volume, (a, out_len), &out_vol);
    set_lane(&mut items[at], Target::Volume, (0.0, m), &in_vol);
    let Some(device) = mixer else { return };
    let low = Target::Device {
        device,
        index: crate::dj_mixer::LOW,
    };
    let filter = Target::Device {
        device,
        index: crate::dj_mixer::FILTER,
    };
    let kill = crate::dj_mixer::EQ_DB.0;
    let out_low = lane_value(&items[at - 1], low, a)
        .unwrap_or(0.0)
        .max(kill + 1.0);
    let in_low = lane_value(&items[at], low, m)
        .unwrap_or(0.0)
        .max(kill + 1.0);
    let out_filter = lane_value(&items[at - 1], filter, a).unwrap_or(0.0);
    let in_filter = lane_value(&items[at], filter, m).unwrap_or(0.0);
    let (lo_out, lo_in): (Moves, Moves) = match style {
        Style::BassSwap => (
            vec![(a, out_low), (a + half - step, out_low), (a + half, kill)],
            vec![(0.0, kill), (half - step, kill), (half, in_low)],
        ),
        _ => (
            vec![(a, out_low), (out_len, out_low)],
            vec![(0.0, in_low), (m, in_low)],
        ),
    };
    set_lane(&mut items[at - 1], low, (a, out_len), &lo_out);
    set_lane(&mut items[at], low, (0.0, m), &lo_in);
    let f_out: Vec<(f64, f32)> = match style {
        Style::Filter => vec![(a, out_filter), (out_len, 0.85)],
        _ => vec![(a, out_filter), (out_len, out_filter)],
    };
    set_lane(&mut items[at - 1], filter, (a, out_len), &f_out);
    set_lane(
        &mut items[at],
        filter,
        (0.0, m),
        &[(0.0, in_filter), (m, in_filter)],
    );
}

/// The transition into song `at` as it is now: its overlap and both
/// songs' lane points over it.
fn keep(items: &[Item], at: usize) -> AsPlayed {
    let m = mix_of(items, at).min(items[at - 1].placed.length / 2.0);
    let a = items[at - 1].placed.length - m;
    let span = |item: &Item, from: f64, to: f64, shift: f64| -> Vec<(Target, Vec<Point>)> {
        item.lanes
            .iter()
            .map(|(t, pts)| {
                let pts: Vec<Point> = pts
                    .iter()
                    .filter(|p| p.beat >= from - 1e-9 && p.beat <= to + 1e-9)
                    .map(|p| Point {
                        beat: p.beat - shift,
                        ..*p
                    })
                    .collect();
                (*t, pts)
            })
            .filter(|(_, pts)| !pts.is_empty())
            .collect()
    };
    AsPlayed {
        mix: m,
        out: span(&items[at - 1], a, a + m, a),
        inn: span(&items[at], 0.0, m, 0.0),
    }
}

/// Puts song `at`'s transition back as it was played: its overlap, and
/// both songs' lane points over it in place of what a style drew.
fn restore(items: &mut [Item], at: usize, mixer: Option<usize>) {
    let Some(played) = items[at].placed.as_played.clone() else {
        return;
    };
    // What a style may have drawn, cleared over the overlap now and then.
    let now = mix_of(items, at);
    items[at].mix_in = played.mix;
    let m = mix_of(items, at);
    let out_len = items[at - 1].placed.length;
    let mut targets = vec![Target::Volume];
    if let Some(device) = mixer {
        for index in [crate::dj_mixer::LOW, crate::dj_mixer::FILTER] {
            targets.push(Target::Device { device, index });
        }
    }
    for (t, _) in played.out.iter().chain(&played.inn) {
        if !targets.contains(t) {
            targets.push(*t);
        }
    }
    let wide = now.max(m);
    for t in targets {
        let pick = |side: &[(Target, Vec<Point>)], shift: f64| -> Vec<Point> {
            side.iter()
                .filter(|(o, _)| *o == t)
                .flat_map(|(_, pts)| {
                    pts.iter().map(move |p| Point {
                        beat: p.beat + shift,
                        ..*p
                    })
                })
                .collect()
        };
        let (out, inn) = (pick(&played.out, out_len - m), pick(&played.inn, 0.0));
        replace(&mut items[at - 1], t, (out_len - wide, out_len), out);
        replace(&mut items[at], t, (0.0, wide), inn);
    }
}

/// Puts `points` in place of an item's lane points over `span`; a lane it
/// hasn't got starts there, unless there are none to put.
fn replace(item: &mut Item, target: Target, span: (f64, f64), points: Vec<Point>) {
    let i = match item.lanes.iter().position(|(t, _)| *t == target) {
        Some(i) => i,
        None if points.is_empty() => return,
        None => {
            item.lanes.push((target, Vec::new()));
            item.lanes.len() - 1
        }
    };
    let pts = &mut item.lanes[i].1;
    pts.retain(|p| p.beat < span.0 - 1e-9 || p.beat > span.1 + 1e-9);
    pts.extend(points);
    pts.sort_by(|a, b| a.beat.total_cmp(&b.beat));
}

/// Lane points as (beat from the song's start, value).
type Moves = Vec<(f64, f32)>;

/// The value an item's lane has at `beat` (from its start), if it has one.
fn lane_value(item: &Item, target: Target, beat: f64) -> Option<f32> {
    let (_, pts) = item.lanes.iter().find(|(t, _)| *t == target)?;
    crate::arrangement::value_at(pts, beat)
}

/// Puts `points` in place of an item's lane points over `span` (beats
/// from its start); a lane it hasn't got starts there.
fn set_lane(item: &mut Item, target: Target, span: (f64, f64), points: &[(f64, f32)]) {
    let i = match item.lanes.iter().position(|(t, _)| *t == target) {
        Some(i) => i,
        None => {
            item.lanes.push((target, Vec::new()));
            item.lanes.len() - 1
        }
    };
    let pts = &mut item.lanes[i].1;
    pts.retain(|p| p.beat < span.0 - 1e-9 || p.beat > span.1 + 1e-9);
    pts.extend(points.iter().map(|&(b, v)| Point::new(b, v)));
    pts.sort_by(|a, b| a.beat.total_cmp(&b.beat));
}

/// How long song `k` overlaps the one before, once laid out.
fn mix_of(items: &[Item], k: usize) -> f64 {
    if k == 0 {
        0.0
    } else {
        items[k].mix_in.min(items[k].placed.length / 2.0)
    }
}

/// Gives each song's volume a fade in where it overlaps the song before
/// and a fade out where the next one comes in, when its lane has none
/// there (a song that opened the set, or ended it, before an edit).
fn fit_crossfades(items: &mut [Item]) {
    let full = crate::control::UNITY;
    let mixes: Vec<f64> = (0..items.len()).map(|k| mix_of(items, k)).collect();
    for (k, item) in items.iter_mut().enumerate() {
        let len = item.placed.length;
        let (mix_in, mix_out) = (mixes[k], mixes.get(k + 1).copied().unwrap_or(0.0));
        if mix_in <= 0.0 && mix_out <= 0.0 {
            continue;
        }
        let at = match item.lanes.iter().position(|(t, _)| *t == Target::Volume) {
            Some(i) => i,
            None => {
                item.lanes.push((
                    Target::Volume,
                    vec![Point::new(0.0, full), Point::new(len, full)],
                ));
                item.lanes.len() - 1
            }
        };
        let pts = &mut item.lanes[at].1;
        pts.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        // In: a lane that starts loud gets a fade in over the mix.
        if mix_in > 0.0 {
            if let Some(p0) = pts.first().copied() {
                let quiet_inside = pts.iter().skip(1).any(|p| p.beat < mix_in);
                if p0.beat <= 1e-6 && p0.value > 0.0 && !quiet_inside {
                    pts[0].value = 0.0;
                    pts.insert(1, Point::new(mix_in, p0.value));
                }
            }
        }
        // Out: a lane that doesn't end silent gets a fade out.
        if mix_out > 0.0 {
            if let Some(last) = pts.last().copied() {
                let from = len - mix_out;
                let silent_end = last.value <= 0.0 && last.beat >= from - 1e-6;
                if !silent_end {
                    let n = pts.len();
                    let before = n.checked_sub(2).map_or(0.0, |i| pts[i].beat);
                    if last.beat < from - 1e-6 {
                        // Loud to the end of its points: hold, then fade.
                        pts.push(Point::new(from, last.value));
                    } else if before < from - 1e-6 {
                        // Its last point (at its end) starts the fade.
                        pts[n - 1].beat = from;
                    }
                    pts.push(Point::new(len, 0.0));
                }
            }
        }
    }
}

/// Puts the songs back one after the other from `origin`, the decks
/// taking turns.
fn lay_out(
    tracks: &mut [Track],
    timeline: &mut Timeline,
    decks: &[usize],
    first: usize,
    origin: f64,
    items: Vec<Item>,
) {
    let mut items = items;
    fit_crossfades(&mut items);
    let mut end = origin;
    for (k, mut item) in items.into_iter().enumerate() {
        let mix = if k == 0 {
            0.0
        } else {
            item.mix_in.min(item.placed.length / 2.0)
        };
        let start = if k == 0 { origin } else { (end - mix).max(0.0) };
        let deck = if decks.is_empty() {
            first
        } else {
            decks[k % decks.len()]
        };
        item.placed.start = start;
        end = start + item.placed.length;
        let t = &mut tracks[deck];
        for (target, points) in item.lanes {
            let lane = match t.automation.iter().position(|l| l.target == target) {
                Some(i) => &mut t.automation[i],
                None => {
                    t.automation.push(Lane {
                        target,
                        points: Vec::new(),
                    });
                    t.automation.last_mut().expect("just pushed")
                }
            };
            lane.points.extend(points.into_iter().map(|p| Point {
                beat: p.beat + start,
                ..p
            }));
            lane.points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        }
        for name in item.locators {
            timeline.locators.push(Locator { name, beat: start });
        }
        t.arrangement.push(item.placed);
    }
    for t in tracks.iter_mut() {
        crate::arrangement::tidy(&mut t.arrangement);
    }
    timeline.tidy();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{AudioClip, Clip, Sound};

    fn song(name: &str, start: f64, length: f64) -> Placed {
        let mut c = Clip::new(name, length, vec![]);
        c.audio = Some(AudioClip {
            path: format!("{name}.wav").into(),
            data: None,
            stream: None,
            warp: Vec::new(),
            start: 0.0,
            gain: 1.0,
            vinyl: false,
            pitch: 0.0,
            begin: None,
            once: false,
        });
        Placed::new(start, length, c)
    }

    #[test]
    fn stretches_of_the_recording_are_not_songs() {
        let (mut tracks, _) = set();
        // A scratch: the recording itself, on deck 2.
        tracks[1].arrangement.push(song("mix", 120.0, 4.0));
        let names: Vec<&str> = entries(&tracks)
            .iter()
            .map(|e| tracks[e.track].arrangement[e.index].clip.name.as_str())
            .collect();
        assert_eq!(names, ["one", "two", "three"]);
    }

    /// Three songs of 64 beats, each overlapping the one before by 16, on
    /// two decks, a locator each.
    fn set() -> (Vec<Track>, Timeline) {
        let mut a = Track::new("Deck 1", Sound::Audio, vec![]);
        let mut b = Track::new("Deck 2", Sound::Audio, vec![]);
        let mut r = Track::new(REFERENCE, Sound::Audio, vec![]);
        a.arrangement = vec![song("one", 0.0, 64.0), song("three", 96.0, 64.0)];
        b.arrangement = vec![song("two", 48.0, 64.0)];
        r.arrangement = vec![song("mix", 0.0, 160.0)];
        b.automation = vec![Lane {
            target: Target::Volume,
            points: vec![Point::new(48.0, 0.0), Point::new(64.0, 0.9)],
        }];
        let t = Timeline {
            locators: ["one", "two", "three"]
                .iter()
                .zip([0.0, 48.0, 96.0])
                .map(|(n, b)| Locator {
                    name: n.to_string(),
                    beat: b,
                })
                .collect(),
            ..Timeline::default()
        };
        (vec![a, b, r], t)
    }

    fn order(tracks: &[Track]) -> Vec<(String, f64, usize)> {
        entries(tracks)
            .iter()
            .map(|e| {
                (
                    tracks[e.track].arrangement[e.index].clip.name.clone(),
                    e.start,
                    e.track,
                )
            })
            .collect()
    }

    #[test]
    fn the_list_leaves_out_the_reference() {
        let (tracks, _) = set();
        let names: Vec<String> = order(&tracks).into_iter().map(|o| o.0).collect();
        assert_eq!(names, ["one", "two", "three"]);
    }

    #[test]
    fn moving_a_song_lays_the_set_out_again() {
        let (mut tracks, mut t) = set();
        assert_eq!(
            apply(&mut tracks, &mut t, Edit::Move { from: 2, to: 0 }),
            Some(0)
        );
        assert_eq!(
            order(&tracks),
            [
                ("three".into(), 0.0, 0),
                ("one".into(), 64.0 - 16.0, 1),
                ("two".into(), 96.0, 0),
            ]
        );
        // "two"'s fade in went with it, to deck 1.
        let lane = &tracks[0].automation[0];
        assert!(lane.points.iter().any(|p| p.beat == 96.0 && p.value == 0.0));
        let marks: Vec<(&str, f64)> = t
            .locators
            .iter()
            .map(|l| (l.name.as_str(), l.beat))
            .collect();
        assert_eq!(marks, [("three", 0.0), ("one", 48.0), ("two", 96.0)]);
        // The recording stays where it is.
        assert_eq!(tracks[2].arrangement[0].start, 0.0);
    }

    #[test]
    fn a_song_added_pushes_the_rest_later() {
        let (mut tracks, mut t) = set();
        apply(
            &mut tracks,
            &mut t,
            Edit::Insert {
                at: 1,
                placed: song("new", 0.0, 80.0),
                mix: MIX_BEATS,
            },
        );
        let o = order(&tracks);
        assert_eq!(o.len(), 4);
        assert_eq!((o[1].0.as_str(), o[1].1), ("new", 64.0 - MIX_BEATS));
        // "two" now comes in 16 beats before "new" ends.
        assert_eq!((o[2].0.as_str(), o[2].1), ("two", 32.0 + 80.0 - 16.0));
        assert_ne!(o[1].2, o[2].2, "the decks take turns");
    }

    #[test]
    fn a_shorter_swap_pulls_the_rest_in() {
        let (mut tracks, mut t) = set();
        apply(
            &mut tracks,
            &mut t,
            Edit::Swap {
                at: 1,
                placed: song("short", 0.0, 40.0),
            },
        );
        let o = order(&tracks);
        assert_eq!((o[1].0.as_str(), o[1].1), ("short", 48.0));
        assert_eq!((o[2].0.as_str(), o[2].1), ("three", 48.0 + 40.0 - 16.0));
        // A longer one keeps the slot.
        apply(
            &mut tracks,
            &mut t,
            Edit::Swap {
                at: 1,
                placed: song("long", 0.0, 400.0),
            },
        );
        let o = order(&tracks);
        assert_eq!(
            tracks[o[1].2]
                .arrangement
                .iter()
                .find(|p| p.clip.name == "long")
                .map(|p| p.length),
            Some(40.0)
        );
    }

    #[test]
    fn a_transition_takes_its_length_and_style() {
        let (mut tracks, mut t) = set();
        for tr in tracks.iter_mut() {
            tr.devices.push(crate::clip::DeviceInfo {
                name: "DJ Mixer".into(),
                kind: "Built-in".into(),
                on: true,
                plugin: None,
                builtin: Some(crate::devices::Settings::DjMixer(Default::default())),
            });
        }
        let before = order(&tracks);
        apply(
            &mut tracks,
            &mut t,
            Edit::Transition {
                at: 1,
                beats: 32.0,
                style: Some(Style::BassSwap),
            },
        );
        let o = order(&tracks);
        // "two" now comes in 32 beats before "one" ends, "three" after it.
        assert_eq!(o[1].1, 64.0 - 32.0);
        assert_eq!(o[2].1, 32.0 + 64.0 - 16.0);
        let low = Target::Device {
            device: 0,
            index: crate::dj_mixer::LOW,
        };
        let at = |tracks: &[Track], track: usize, target: Target, beat: f64| {
            tracks[track]
                .automation
                .iter()
                .find(|l| l.target == target)
                .and_then(|l| l.value_at(beat))
        };
        let kill = crate::dj_mixer::EQ_DB.0;
        // The incoming bass is out until halfway, then in; the outgoing
        // bass the other way round.
        assert_eq!(at(&tracks, o[1].2, low, 40.0), Some(kill));
        assert_eq!(at(&tracks, o[1].2, low, 50.0), Some(0.0));
        assert_eq!(at(&tracks, o[0].2, low, 40.0), Some(0.0));
        assert_eq!(at(&tracks, o[0].2, low, 50.0), Some(kill));
        // The incoming volume is up by halfway.
        let full = crate::control::UNITY;
        assert_eq!(at(&tracks, o[1].2, Target::Volume, 48.0), Some(full));
        // How it was played is kept, and comes back.
        let entry = &entries(&tracks)[1];
        let kept = tracks[entry.track].arrangement[entry.index]
            .as_played
            .clone();
        assert_eq!(kept.as_ref().map(|k| k.mix), Some(64.0 - before[1].1));
        apply(
            &mut tracks,
            &mut t,
            Edit::Transition {
                at: 1,
                beats: 0.0,
                style: Some(Style::AsPlayed),
            },
        );
        let back = order(&tracks);
        assert_eq!(back[1].1, before[1].1, "its old overlap");
        assert_ne!(
            at(&tracks, back[1].2, low, back[1].1 + 1.0),
            Some(kill),
            "its bass is in"
        );
        // Reordering drops it: the song follows another one now.
        apply(&mut tracks, &mut t, Edit::Move { from: 2, to: 0 });
        assert!(entries(&tracks)
            .iter()
            .all(|e| tracks[e.track].arrangement[e.index].as_played.is_none()
                || tracks[e.track].arrangement[e.index].clip.name == "two"));
        // No transition into the first song.
        assert_eq!(
            apply(
                &mut tracks,
                &mut t,
                Edit::Transition {
                    at: 0,
                    beats: 8.0,
                    style: None
                }
            ),
            None
        );
    }

    #[test]
    fn a_list_lays_out_with_its_mix_and_a_locator_each() {
        let a = Track::new("Deck 1", Sound::Audio, vec![]);
        let b = Track::new("Deck 2", Sound::Audio, vec![]);
        let (mut tracks, mut t) = (vec![a, b], Timeline::default());
        let songs = ["one", "two", "three"]
            .iter()
            .map(|n| song(n, 0.0, 128.0))
            .collect();
        assert_eq!(add_list(&mut tracks, &mut t, songs, 64.0), 3);
        let o = order(&tracks);
        let starts: Vec<f64> = o.iter().map(|o| o.1).collect();
        assert_eq!(starts, [0.0, 64.0, 128.0], "16 bars over each");
        let decks: Vec<usize> = o.iter().map(|o| o.2).collect();
        assert_eq!(decks, [0, 1, 0]);
        let marks: Vec<(&str, f64)> = t
            .locators
            .iter()
            .map(|l| (l.name.as_str(), l.beat))
            .collect();
        assert_eq!(marks, [("one", 0.0), ("two", 64.0), ("three", 128.0)]);
    }

    #[test]
    fn songs_added_to_an_empty_set_take_turns_on_two_decks() {
        let a = Track::new("1 Audio", Sound::Audio, vec![]);
        let b = Track::new("2 Audio", Sound::Audio, vec![]);
        let (mut tracks, mut t) = (vec![a, b], Timeline::default());
        for (k, name) in ["one", "two", "three"].iter().enumerate() {
            apply(
                &mut tracks,
                &mut t,
                Edit::Insert {
                    at: k,
                    placed: song(name, 0.0, 64.0),
                    mix: MIX_BEATS,
                },
            );
        }
        let decks: Vec<usize> = order(&tracks).into_iter().map(|o| o.2).collect();
        assert_eq!(decks, [0, 1, 0]);
    }

    #[test]
    fn a_song_added_after_the_last_fades_it_out() {
        let a = Track::new("1 Audio", Sound::Audio, vec![]);
        let b = Track::new("2 Audio", Sound::Audio, vec![]);
        let (mut tracks, mut t) = (vec![a, b], Timeline::default());
        for (k, name) in ["one", "two"].iter().enumerate() {
            let placed = song(name, 0.0, 128.0);
            apply(
                &mut tracks,
                &mut t,
                Edit::Insert {
                    at: k,
                    placed,
                    mix: MIX_BEATS,
                },
            );
        }
        let lane = |t: &Track| -> Vec<(f64, f32)> {
            t.automation[0]
                .points
                .iter()
                .map(|p| (p.beat, p.value))
                .collect()
        };
        let full = crate::control::UNITY;
        // "one" fades out over the 32 beats "two" comes in.
        assert_eq!(lane(&tracks[0]), [(0.0, full), (96.0, full), (128.0, 0.0)]);
        assert_eq!(
            lane(&tracks[1]),
            [(96.0, 0.0), (128.0, full), (224.0, full)]
        );
        // Moved to the front, "two" plays loud from its start, "one" fades in.
        apply(&mut tracks, &mut t, Edit::Move { from: 1, to: 0 });
        let one = tracks
            .iter()
            .find(|t| t.arrangement.iter().any(|p| p.clip.name == "one"));
        let pts = lane(one.expect("one"));
        assert_eq!((pts[0].1, pts[1].1), (0.0, full));
    }

    #[test]
    fn a_song_taken_out_brings_the_next_in() {
        let (mut tracks, mut t) = set();
        apply(&mut tracks, &mut t, Edit::Remove { at: 1 });
        // "three" follows "one", overlapping it as it did "two", on the
        // other deck; the recording stays.
        assert_eq!(
            order(&tracks),
            [("one".into(), 0.0, 0), ("three".into(), 48.0, 1)]
        );
        let marks: Vec<&str> = t.locators.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(marks, ["one", "three"]);
        assert_eq!(tracks[2].arrangement.len(), 1);
    }

    #[test]
    fn edits_off_the_list_change_nothing() {
        let (mut tracks, mut t) = set();
        assert_eq!(
            apply(&mut tracks, &mut t, Edit::Move { from: 5, to: 0 }),
            None
        );
        assert_eq!(order(&tracks).len(), 3);
    }
}

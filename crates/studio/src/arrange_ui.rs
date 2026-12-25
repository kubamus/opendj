//! The Arrangement view's models: what is in view of the song, laid out
//! for the window, and the waveforms, notes and lane curves drawn for it.

use std::collections::HashSet;

use opendj_studio_engine::arrangement::{self, Lane, Placed, Target, Timeline};
use opendj_studio_engine::control::{fader_text, Controls};
use slint::{Color, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};

use crate::peaks;
use crate::{
    AppWindow, ArrClip, ArrLane, ArrMark, ArrTake, ArrTakeClip, ArrTick, ArrTrack, TrackData,
};
use slint::{ComponentHandle, Model};

/// The snap grids, by name and in beats (0 off).
pub const SNAPS: [(&str, f64); 5] = [
    ("Off", 0.0),
    ("1/16", 0.25),
    ("1/4", 1.0),
    ("1 Bar", 4.0),
    ("8 Bars", 32.0),
];

/// A track's clip row and each lane's height, in pixels, at the least:
/// a few tracks grow (up to `GROW` times) to fill the view's height.
const CLIP_H: f32 = 64.0;
const LANE_H: f32 = 30.0;
/// A take lane's height, at the least.
const TAKE_H: f32 = 40.0;
/// A take clip's title bar.
const TAKE_TITLE_H: f32 = 12.0;
const GROW: f32 = 2.2;
/// Room kept below the last track, for the note on dropping files.
const BELOW: f32 = 70.0;
/// The clip's title bar.
const TITLE_H: f32 = 15.0;

/// What the view shows and what was drawn last, to tell when to draw again.
pub struct View {
    pub selected: Option<(usize, usize)>,
    pub folded: HashSet<usize>,
    pub snap: usize,
    /// The view pages along with the song while it plays, until the view
    /// is scrolled by hand.
    pub follow: bool,
    /// Where the view started when it was last drawn, and whether the song
    /// was playing then: to tell a scroll by hand.
    shown: (f32, bool),
    drawn: Option<Drawn>,
}

#[derive(Clone, Copy, PartialEq)]
struct Drawn {
    start: f32,
    ppb: f32,
    width: f32,
    scale: f32,
    version: u64,
    peaks: u64,
    selected: Option<(usize, usize)>,
    folds: u64,
    snap: usize,
    tracks: usize,
    off: u64,
    height: i32,
}

impl Default for View {
    fn default() -> View {
        View {
            selected: None,
            folded: HashSet::new(),
            snap: 3,
            follow: true,
            shown: (0.0, false),
            drawn: None,
        }
    }
}

impl View {
    /// Draws again on the next refresh.
    pub fn dirty(&mut self) {
        self.drawn = None;
    }
}

/// Song beats and seconds, as the ruler and the clock show them.
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0);
    let (h, m, sec) = ((s / 3600.0) as u64, (s / 60.0) as u64 % 60, s as u64 % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

fn song_length(seconds: f64) -> String {
    let m = (seconds / 60.0).round() as u64;
    if m >= 60 {
        format!("{} h {:02}", m / 60, m % 60)
    } else {
        format!("{m} min")
    }
}

/// Lanes worth a row: ones whose value changes.
fn moving(lanes: &[Lane]) -> Vec<&Lane> {
    lanes
        .iter()
        .filter(|l| {
            l.points
                .first()
                .is_some_and(|f| l.points.iter().any(|p| (p.value - f.value).abs() > 1e-4))
        })
        .collect()
}

fn lane_name(c: &Controls, track: usize, target: Target) -> String {
    match target {
        Target::Volume => "Volume".into(),
        Target::Pan => "Pan".into(),
        Target::Param(i) => c.param_name(track, i).to_string(),
        Target::Device { device, index } => {
            let devices = c.devices(track);
            let name = devices
                .get(device)
                .map_or("Device", |d| d.name.as_str())
                .to_string();
            let param = c
                .builtin(track, device)
                .and_then(|s| s.params().get(index).map(|p| p.name.clone()))
                .unwrap_or_else(|| format!("{}", index + 1));
            format!("{name} · {param}")
        }
    }
}

fn lane_value(c: &Controls, track: usize, target: Target, v: f32) -> String {
    match target {
        Target::Volume => fader_text(v),
        Target::Pan => opendj_studio_engine::control::pan_text(v),
        // A device's setting, as its knob reads it.
        Target::Device { device, index } => c
            .builtin(track, device)
            .and_then(|s| s.params().get(index).cloned())
            .map_or_else(
                || format!("{v:.2}"),
                |mut p| {
                    p.value = v;
                    p.text()
                },
            ),
        _ => format!("{:.0}%", v * 100.0),
    }
}

/// The clip beat that plays at song beat `beat`, None outside what it
/// plays (a clip that doesn't loop is silent past its content).
fn clip_beat(p: &Placed, beat: f64) -> f64 {
    let into = p.offset + (beat - p.start);
    if p.looped {
        let lo = p.clip.audio.as_ref().map_or(p.clip.loop_start, |a| a.start);
        lo + into.rem_euclid(p.clip.beats.max(1e-6))
    } else {
        into
    }
}

fn rgb(c: Color) -> [u8; 3] {
    [c.red(), c.green(), c.blue()]
}

fn lighter(c: [u8; 3], k: f32) -> [u8; 3] {
    c.map(|v| (v as f32 + (255.0 - v as f32) * k) as u8)
}

struct Canvas {
    w: usize,
    h: usize,
    px: SharedPixelBuffer<Rgba8Pixel>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Canvas {
        let (w, h) = (w.max(1), h.max(1));
        Canvas {
            w,
            h,
            px: SharedPixelBuffer::new(w as u32, h as u32),
        }
    }

    /// Fills rows `y0..y1` of column `x`.
    fn column(&mut self, x: usize, y0: usize, y1: usize, c: [u8; 3], a: u8) {
        if x >= self.w {
            return;
        }
        let w = self.w;
        let buf = self.px.make_mut_slice();
        for y in y0.min(self.h)..y1.min(self.h) {
            let p = &mut buf[y * w + x];
            *p = Rgba8Pixel {
                r: c[0],
                g: c[1],
                b: c[2],
                a: p.a.max(a),
            };
        }
    }

    fn image(self) -> Image {
        Image::from_rgba8(self.px)
    }
}

/// The waveform (audio) or notes (MIDI) of `p` from song beat `b0` to
/// `b1`, `w` by `h` pixels.
fn draw_clip(
    p: &Placed,
    b0: f64,
    b1: f64,
    w: usize,
    h: usize,
    color: [u8; 3],
    tempo: f64,
) -> Image {
    let mut cv = Canvas::new(w, h);
    let ink = lighter(color, 0.55);
    let per = (b1 - b0) / w.max(1) as f64;
    if let Some(a) = p.clip.audio.as_ref() {
        let Some(pk) = peaks::get(&a.path) else {
            return cv.image();
        };
        let mid = h as f32 / 2.0;
        for x in 0..cv.w {
            let (s0, s1) = (b0 + x as f64 * per, b0 + (x + 1) as f64 * per);
            let (c0, c1) = (clip_beat(p, s0), clip_beat(p, s1));
            if !p.looped && c1 < 0.0 {
                continue;
            }
            let t0 = a.seconds(c0.max(0.0), tempo).0;
            let t1 = if c1 >= c0 { a.seconds(c1, tempo).0 } else { t0 };
            let v = pk.max(t0.min(t1), t0.max(t1)) * a.gain.max(0.0);
            let half = (v.min(1.0) * (mid - 1.0)).max(0.5);
            cv.column(
                x,
                (mid - half) as usize,
                (mid + half).ceil() as usize,
                ink,
                230,
            );
        }
    } else {
        let notes = &p.clip.notes;
        if notes.is_empty() {
            return cv.image();
        }
        let lo = notes.iter().map(|n| n.pitch).min().unwrap_or(60) as f32;
        let hi = notes.iter().map(|n| n.pitch).max().unwrap_or(60) as f32;
        let nh = ((h as f32 - 4.0) / (hi - lo + 1.0)).clamp(2.0, 6.0);
        let (loop_lo, loop_hi) = (p.clip.loop_start, p.clip.loop_start + p.clip.beats);
        for x in 0..cv.w {
            let cb = clip_beat(p, b0 + (x as f64 + 0.5) * per);
            for n in notes {
                if n.muted || cb < n.start || cb >= n.end() {
                    continue;
                }
                if p.looped && (n.start < loop_lo - 1e-9 || n.start >= loop_hi - 1e-9) {
                    continue;
                }
                let y = if hi > lo {
                    2.0 + (hi - n.pitch as f32) / (hi - lo) * (h as f32 - 4.0 - nh)
                } else {
                    (h as f32 - nh) / 2.0
                };
                cv.column(x, y as usize, (y + nh) as usize, ink, 240);
            }
        }
    }
    cv.image()
}

/// A lane's curve from song beat `b0` over `w` pixels at `per` beats each.
fn draw_lane(
    points: &[arrangement::Point],
    b0: f64,
    per: f64,
    w: usize,
    h: usize,
    color: [u8; 3],
) -> Image {
    let mut cv = Canvas::new(w, h);
    let top = 3.0;
    let span = h as f32 - 6.0;
    let y_of = |v: f32| (top + (1.0 - v.clamp(0.0, 1.0)) * span) as usize;
    let mut last: Option<usize> = None;
    for x in 0..cv.w {
        let v = arrangement::value_at(points, b0 + (x as f64 + 0.5) * per).unwrap_or(0.0);
        let y = y_of(v);
        cv.column(x, y, h, color, 38);
        let (a, b) = match last {
            Some(l) => (l.min(y), l.max(y)),
            None => (y, y),
        };
        cv.column(x, a, b + 2, color, 255);
        last = Some(y);
    }
    cv.image()
}

/// The whole song small: a band per track with its clips.
fn draw_overview(all: &[(Vec<Placed>, [u8; 3])], song: f64, w: usize, h: usize) -> Image {
    let mut cv = Canvas::new(w, h);
    let n = all.len().max(1);
    let band = (h as f32 / n as f32).max(1.0);
    for (i, (clips, color)) in all.iter().enumerate() {
        let y0 = ((i as f32 * band) as usize).min(h.saturating_sub(1));
        let y1 = (((i + 1) as f32 * band) as usize).max(y0 + 1);
        for p in clips {
            let x0 = (p.start / song * w as f64) as usize;
            let x1 = ((p.end() / song * w as f64).ceil() as usize).max(x0 + 1);
            for x in x0..x1.min(w) {
                cv.column(x, y0, y1, *color, 200);
            }
        }
    }
    cv.image()
}

/// Puts `new` in the window's model in place, row by row, so the rows
/// on screen (and a drag in one) live on; a new model the first time.
fn sync<T: Clone + PartialEq + 'static>(
    old: ModelRc<T>,
    new: Vec<T>,
    set: impl FnOnce(ModelRc<T>),
) {
    if let Some(m) = old.as_any().downcast_ref::<VecModel<T>>() {
        for (i, v) in new.iter().enumerate() {
            if i < m.row_count() {
                if m.row_data(i).as_ref() != Some(v) {
                    m.set_row_data(i, v.clone());
                }
            } else {
                m.push(v.clone());
            }
        }
        while m.row_count() > new.len() {
            m.remove(m.row_count() - 1);
        }
        return;
    }
    set(ModelRc::new(VecModel::from(new)));
}

/// Lays out what is in view and draws it, when anything changed.
pub fn refresh(
    w: &AppWindow,
    c: &Controls,
    v: &mut View,
    tempo: f64,
    playing: bool,
    playhead: f64,
    following: &dyn Fn(usize) -> bool,
) {
    let ppb = w.get_arr_ppb().max(0.05);
    let width = w.get_arr_timeline_width().max(1.0);
    let mut start = w.get_arr_view_start().max(0.0);
    // Follow the song while it plays. A scroll by hand stops that until
    // the playhead comes back into view, the song is located, or played
    // again.
    let visible = width as f64 / ppb as f64;
    let in_view = playhead >= start as f64 && playhead <= start as f64 + visible * 0.97;
    if playing && v.shown.1 && (start - v.shown.0).abs() > 1e-4 {
        v.follow = false;
    }
    if !playing || (!v.follow && in_view && playhead <= start as f64 + visible * 0.5) {
        v.follow = true;
    }
    if playing && v.follow && !in_view {
        start = (playhead - visible * 0.05).max(0.0) as f32;
        w.set_arr_view_start(start);
    }
    let scale = w.window().scale_factor().max(1.0);
    // On whole screen pixels of the song, so each pixel column of a
    // waveform always covers the same stretch: a view moved by an odd
    // amount (dragging the overview) otherwise redraws every peak a little
    // differently, and the waveforms shimmer.
    let px = (ppb * scale) as f64;
    let snapped = ((start as f64 * px).round() / px) as f32;
    if snapped != start {
        start = snapped;
        w.set_arr_view_start(start);
    }
    v.shown = (start, playing);
    let tracks_model = w.get_tracks();
    let n = tracks_model.row_count();
    let now = Drawn {
        start,
        ppb,
        width,
        scale,
        version: c.version(),
        peaks: peaks::version(),
        selected: v.selected,
        folds: v
            .folded
            .iter()
            .map(|t| 1u64 << (t % 64))
            .fold(0, |a, b| a | b),
        snap: v.snap,
        tracks: n,
        height: w.get_arr_body_height().round() as i32,
        off: (0..n)
            .filter(|&t| !following(t))
            .fold(0, |a, t| a | 1u64 << (t % 64)),
    };
    w.set_arr_playhead(playhead as f32);
    if v.drawn == Some(now) {
        return;
    }
    v.drawn = Some(now);
    let snap = SNAPS[v.snap.min(SNAPS.len() - 1)];
    w.set_arr_snap(snap.1 as f32);
    w.set_arr_snap_label(snap.0.into());

    let timeline = c.timeline();
    let b0 = start as f64;
    let b1 = b0 + visible;
    let ppb = ppb as f64;
    let x_of = |b: f64| ((b - b0) * ppb) as f32;

    let mut rows = Vec::with_capacity(n);
    let mut clips = Vec::new();
    let mut lanes_out = Vec::new();
    let mut takes_out = Vec::new();
    let mut take_clips = Vec::new();
    let mut overview = Vec::with_capacity(n);
    // The heights: grown to fill the view when the tracks are few.
    let natural: f32 = (0..n)
        .map(|t| {
            if v.folded.contains(&t) {
                return CLIP_H;
            }
            let lanes = moving(&c.automation(t)).len();
            CLIP_H + lanes as f32 * LANE_H + c.takes(t).len() as f32 * TAKE_H
        })
        .sum();
    let grow = ((w.get_arr_body_height() - BELOW) / natural.max(1.0)).clamp(1.0, GROW);
    let (clip_h, lane_h, take_h) = (
        (CLIP_H * grow).floor(),
        (LANE_H * grow).floor(),
        (TAKE_H * grow).floor(),
    );
    let mut y = 0.0f32;
    for t in 0..n {
        let td: TrackData = tracks_model.row_data(t).unwrap_or_default();
        let color = rgb(td.color);
        let placed = c.arrangement(t);
        let automation = c.automation(t);
        let shown = moving(&automation);
        let folded = v.folded.contains(&t);
        let takes = c.takes(t);
        let takes_h = if folded {
            0.0
        } else {
            takes.len() as f32 * take_h
        };
        let lanes_h = if folded {
            0.0
        } else {
            shown.len() as f32 * lane_h
        };
        let off = !following(t);
        let beside = td.name.as_str() == opendj_studio_engine::tracklist::REFERENCE
            || placed.iter().any(opendj_studio_engine::tracklist::is_input);
        for (i, p) in placed.iter().enumerate() {
            if p.end() < b0 || p.start > b1 {
                continue;
            }
            let x = x_of(p.start);
            let cw = (p.length * ppb) as f32;
            let vx0 = (-x).max(0.0);
            let vx1 = (width - x).min(cw).max(vx0);
            let (pw, ph) = (
                ((vx1 - vx0) * scale).round() as usize,
                ((clip_h - 2.0 - TITLE_H) * scale) as usize,
            );
            let wave = if pw > 0 {
                draw_clip(
                    p,
                    p.start + vx0 as f64 / ppb,
                    p.start + vx1 as f64 / ppb,
                    pw,
                    ph,
                    color,
                    tempo,
                )
            } else {
                Image::default()
            };
            clips.push(ArrClip {
                track: t as i32,
                index: i as i32,
                x,
                w: cw,
                y: y + 1.0,
                h: clip_h - 2.0,
                name: p.clip.name.as_str().into(),
                color: td.color,
                wave,
                vx: vx0,
                vw: vx1 - vx0,
                start: p.start as f32,
                length: p.length as f32,
                fade_in: p.fade_in as f32,
                fade_out: p.fade_out as f32,
                selected: v.selected == Some((t, i)),
                audio: p.clip.audio.is_some(),
                song: p.clip.audio.is_some() && !beside,
                off,
            });
        }
        if !folded {
            for (k, take) in takes.iter().enumerate() {
                takes_out.push(ArrTake {
                    track: t as i32,
                    take: k as i32,
                    y: y + clip_h + k as f32 * take_h,
                    h: take_h,
                    name: take.name.as_str().into(),
                    color: td.color,
                });
                for p in &take.clips {
                    if p.end() < b0 || p.start > b1 {
                        continue;
                    }
                    let x = x_of(p.start);
                    let cw = (p.length * ppb) as f32;
                    let vx0 = (-x).max(0.0);
                    let vx1 = (width - x).min(cw).max(vx0);
                    let (pw, ph) = (
                        ((vx1 - vx0) * scale).round() as usize,
                        ((take_h - 2.0 - TAKE_TITLE_H) * scale) as usize,
                    );
                    let wave = if pw > 0 {
                        draw_clip(
                            p,
                            p.start + vx0 as f64 / ppb,
                            p.start + vx1 as f64 / ppb,
                            pw,
                            ph,
                            color,
                            tempo,
                        )
                    } else {
                        Image::default()
                    };
                    take_clips.push(ArrTakeClip {
                        track: t as i32,
                        take: k as i32,
                        x,
                        w: cw,
                        h: take_h - 2.0,
                        name: p.clip.name.as_str().into(),
                        color: td.color,
                        wave,
                        vx: vx0,
                        vw: vx1 - vx0,
                    });
                }
            }
            for (k, lane) in shown.iter().enumerate() {
                let ly = y + clip_h + takes_h + k as f32 * lane_h;
                let (pw, ph) = ((width * scale) as usize, (lane_h * scale) as usize);
                let value = lane.value_at(playhead).unwrap_or(0.0);
                lanes_out.push(ArrLane {
                    track: t as i32,
                    y: ly,
                    h: lane_h,
                    name: lane_name(c, t, lane.target).into(),
                    value: lane_value(c, t, lane.target, value).into(),
                    color: td.color,
                    curve: draw_lane(&lane.points, b0, 1.0 / (ppb * scale as f64), pw, ph, color),
                });
            }
        }
        rows.push(ArrTrack {
            index: t as i32,
            y,
            h: clip_h + takes_h + lanes_h,
            clip_h,
            name: td.name.clone(),
            color: td.color,
            muted: td.muted,
            solo: td.solo,
            armed: td.armed,
            volume: td.volume,
            volume_text: td.volume_text.clone(),
            folded,
            lanes: (shown.len() + takes.len()) as i32,
            off,
            frozen: c.frozen(t),
            freezing: crate::freeze::freezing().is_some_and(|n| n == td.name.as_str()),
        });
        overview.push((placed, color));
        y += clip_h + takes_h + lanes_h;
    }

    let song = c
        .song_end()
        .max(timeline.locators.last().map_or(0.0, |l| l.beat))
        .max(64.0);
    w.set_arr_song_beats(song as f32);
    w.set_arr_song_length(song_length(timeline.seconds_at(song, tempo)).into());
    w.set_arr_content_height(y);
    let ow = (800.0 * scale) as usize;
    w.set_arr_overview(draw_overview(&overview, song, ow, (20.0 * scale) as usize));
    sync(
        w.get_arr_ticks(),
        ticks(&timeline, b0, b1, ppb, tempo),
        |m| w.set_arr_ticks(m),
    );
    sync(
        w.get_arr_marks(),
        timeline
            .locators
            .iter()
            .enumerate()
            .filter(|(_, l)| l.beat >= b0 - visible && l.beat <= b1)
            .map(|(i, l)| ArrMark {
                x: x_of(l.beat),
                // Up to the next locator, so names don't run over it.
                room: timeline
                    .locators
                    .get(i + 1)
                    .map_or(1.0e6, |n| x_of(n.beat) - x_of(l.beat) - 2.0)
                    .max(5.0),
                name: SharedString::from(l.name.as_str()),
                index: i as i32,
            })
            .collect::<Vec<_>>(),
        |m| w.set_arr_marks(m),
    );
    sync(w.get_arr_tracks(), rows, |m| w.set_arr_tracks(m));
    sync(w.get_arr_clips(), clips, |m| w.set_arr_clips(m));
    sync(w.get_arr_lanes(), lanes_out, |m| w.set_arr_lanes(m));
    sync(w.get_arr_takes(), takes_out, |m| w.set_arr_takes(m));
    sync(w.get_arr_take_clips(), take_clips, |m| {
        w.set_arr_take_clips(m)
    });
}

/// Plays take `take` from song beat `a` to `b` in `track`'s comp; a
/// click (`a == b`) picks the whole of the take's clip there. Whether
/// anything changed.
pub fn pick_take(c: &Controls, track: usize, take: usize, a: f64, b: f64) -> bool {
    let (a, b) = if (b - a).abs() < 1e-9 {
        let takes = c.takes(track);
        let Some(p) = takes
            .get(take)
            .and_then(|k| k.clips.iter().find(|p| p.start <= a && p.end() > a))
        else {
            return false;
        };
        (p.start, p.end())
    } else {
        (a.min(b), a.max(b))
    };
    c.pick_take(track, take, a, b)
}

/// The ruler: a numbered line every few bars (at least 60 pixels apart)
/// with the time under it, and beat or bar ticks between.
fn ticks(timeline: &Timeline, b0: f64, b1: f64, ppb: f64, tempo: f64) -> Vec<ArrTick> {
    let bar = 4.0;
    let every = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0, 256.0]
        .into_iter()
        .find(|k| k * bar * ppb >= 60.0)
        .unwrap_or(512.0);
    let minor = if ppb >= 8.0 {
        1.0
    } else if bar * ppb >= 6.0 {
        bar
    } else {
        every * bar
    };
    let mut out = Vec::new();
    let mut b = (b0 / minor).floor() * minor;
    while b <= b1 {
        let major = (b / (every * bar)).fract().abs() < 1e-9;
        out.push(ArrTick {
            x: ((b - b0) * ppb) as f32,
            bar: if major {
                format!("{}", (b / bar) as i64 + 1).into()
            } else {
                SharedString::new()
            },
            time: if major {
                clock(timeline.seconds_at(b, tempo)).into()
            } else {
                SharedString::new()
            },
            major,
        });
        b += minor;
    }
    out
}

/// The clip on `track` that starts nearest `start`, for keeping it
/// selected after an edit moves it.
pub fn find(c: &Controls, track: usize, start: f64) -> Option<usize> {
    c.arrangement(track)
        .iter()
        .enumerate()
        .min_by(|a, b| {
            (a.1.start - start)
                .abs()
                .total_cmp(&(b.1.start - start).abs())
        })
        .map(|(i, _)| i)
}

/// Applies a drag on a clip (its lanes move with it): 0 move to `value`, 1 left edge to `value`,
/// 2 right edge to `value`, 3 slip by `value`, 4 and 5 fade in and out
/// lengths. Returns the clip's start after.
pub fn edit_clip(c: &Controls, track: usize, index: usize, what: i32, value: f64) -> Option<f64> {
    let mut start = None;
    c.edit_arrangements(|tracks, _| {
        let Some(t) = tracks.get_mut(track) else {
            return;
        };
        let Some(p) = t.arrangement.get_mut(index) else {
            return;
        };
        match what {
            0 => {
                let (from, to) = (p.start, p.end());
                p.start = value.max(0.0);
                arrangement::move_lanes(&mut t.automation, from, to, p.start - from);
            }
            1 => p.trim_start(value.max(0.0)),
            2 => p.trim_end(value),
            3 => p.slip(value),
            4 => p.set_fades(value, p.fade_out),
            5 => p.set_fades(p.fade_in, value),
            _ => {}
        }
        start = Some(p.start);
    });
    start
}

/// Deletes the selected clip; `close_gap` also takes its stretch of time
/// out of the whole song, so what comes after moves up.
pub fn delete(c: &Controls, track: usize, index: usize, close_gap: bool) {
    let Some(p) = c.arrangement(track).get(index).cloned() else {
        return;
    };
    // A song in a mixed set: out of the tracklist, the songs after it
    // laid out again (taking the time out of every track would cut into
    // the song it overlaps).
    if close_gap {
        let songs = c.songs();
        if let Some(at) = songs
            .iter()
            .position(|(e, _)| e.track == track && e.index == index)
        {
            c.edit_tracklist(opendj_studio_engine::tracklist::Edit::Remove { at });
            return;
        }
    }
    c.edit_arrangements(|tracks, timeline| {
        if close_gap {
            let mut all: Vec<(&mut Vec<Placed>, &mut Vec<Lane>)> = tracks
                .iter_mut()
                .map(|t| (&mut t.arrangement, &mut t.automation))
                .collect();
            arrangement::delete_time(&mut all, timeline, p.start, p.end());
        } else if let Some(t) = tracks.get_mut(track) {
            if index < t.arrangement.len() {
                t.arrangement.remove(index);
            }
        }
    });
}

/// Splits the selected clip at `beat`, or with none selected every clip
/// under it.
pub fn split(c: &Controls, selected: Option<(usize, usize)>, beat: f64) {
    c.edit_arrangements(|tracks, _| {
        for (t, track) in tracks.iter_mut().enumerate() {
            let mut after = Vec::new();
            for (i, p) in track.arrangement.iter_mut().enumerate() {
                if selected.is_some_and(|s| s != (t, i)) {
                    continue;
                }
                after.extend(p.split(beat));
            }
            track.arrangement.extend(after);
        }
    });
}

/// Puts a locator at `beat`, numbered after the ones before it.
pub fn add_locator(c: &Controls, beat: f64) {
    c.edit_arrangements(|_, t| {
        if t.locators.iter().any(|l| (l.beat - beat).abs() < 1e-6) {
            return;
        }
        let n = t.locators.len() + 1;
        t.locators.push(arrangement::Locator {
            name: format!("{n}"),
            beat,
        });
    });
}

pub fn remove_locator(c: &Controls, index: usize) {
    c.edit_arrangements(|_, t| {
        if index < t.locators.len() {
            t.locators.remove(index);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_reads_minutes_or_hours() {
        assert_eq!(clock(65.0), "1:05");
        assert_eq!(clock(3725.0), "1:02:05");
        assert_eq!(song_length(7440.0), "2 h 04");
    }

    #[test]
    fn numbered_ruler_lines_stay_apart() {
        let t = Timeline::default();
        let ticks = ticks(&t, 0.0, 400.0, 2.0, 120.0);
        let majors: Vec<f32> = ticks.iter().filter(|t| t.major).map(|t| t.x).collect();
        assert!(majors.windows(2).all(|w| w[1] - w[0] >= 60.0));
        assert_eq!(ticks[0].bar, "1");
        assert_eq!(ticks[0].time, "0:00");
    }
}

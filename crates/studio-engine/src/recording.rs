//! A recorded DJ set opened as an Arrangement: a track per deck with a DJ
//! Mixer, clips of the original files where each deck played them, the
//! control log's mixer moves as automation, and the recording itself,
//! muted, on a Reference track to compare against.
//!
//! `opendj-engine`'s [`SetTimeline`] reads the log; this turns it into
//! tracks. The song runs at one tempo, the one the set started at, so
//! song time is the recording's time: each clip is warped to where its
//! deck was at each moment (following the pitch fader), and lands where
//! it played whatever the tempo did.

use std::path::{Path, PathBuf};

use opendj_engine::set_timeline::{CueTrack, LoadedTrack, Recording, SetTimeline};

use crate::arrangement::{Lane, Locator, Placed, Point, Target, Timeline};
use crate::clip::{AudioClip, Clip, DeviceInfo, Sound, Track};
use crate::dj_fx::{self, DjFxSettings};
use crate::dj_mixer::{self, DjMixerSettings};
use crate::tracklist::REFERENCE;

/// The decks' colours, as a new mixed set's.
pub const DECK_COLORS: [u32; 4] = [0x5d8cc9, 0xff8a65, 0x81c784, 0xba68c8];
/// The Reference track's.
const REFERENCE_COLOR: u32 = 0x9e9e9e;
/// The take lane holding each deck as the set played it.
pub const AS_PLAYED: &str = "As played";
/// The song's tempo when the log doesn't give one.
const FALLBACK_TEMPO: f64 = 120.0;
/// Log changes closer than this are thinned to one lane point.
const THIN: f64 = 0.01;
/// A change after a still stretch longer than this gets a point holding
/// the old value just before it, so a jump stays a jump.
const HOLD: f64 = 0.05;

/// A recording opened as tracks.
pub struct Opened {
    pub tracks: Vec<Track>,
    pub tempo: f64,
    pub timeline: Timeline,
    /// Opened from the cue sheet only (no control log): the mix on one
    /// track.
    pub cue_only: bool,
}

/// Opens the recording whose (first) audio file is `audio`. `scratches`
/// keeps hard moves (scratches, backspins) as clips of the recording on
/// their deck; without it they're left out. A song whose file isn't where
/// the log says (the music moved since) is looked for with `relink`.
pub fn open(
    audio: &Path,
    scratches: bool,
    slots: usize,
    relink: &dyn Fn(&LoadedTrack) -> Option<PathBuf>,
) -> Opened {
    match Recording::open(audio) {
        Recording::Logged(mut t) => {
            for lt in &mut t.tracks {
                if lt.path.as_deref().is_some_and(|p| !p.is_file()) {
                    if let Some(found) = relink(lt) {
                        lt.path = Some(found);
                    }
                }
            }
            from_timeline(&t, audio, scratches, slots)
        }
        Recording::CueOnly(cue) => from_cue(&cue, audio, recording_seconds(audio), slots),
    }
}

/// The recording's length, from the file, when it can be read.
fn recording_seconds(audio: &Path) -> f64 {
    opendj_engine::decode::Decoder::open(audio)
        .ok()
        .and_then(|d| d.frames())
        .map_or(0.0, |(rate, len)| len as f64 / rate.max(1) as f64)
}

/// One stretch of a deck's playback, in recording seconds.
#[derive(Clone, Debug)]
struct Run {
    track: usize,
    start: f64,
    end: f64,
    /// Seconds into the track at `start`.
    from: f64,
    what: What,
}

#[derive(Clone, Debug)]
enum What {
    /// The track as played, following the pitch fader.
    Play,
    /// A loop round and round: its bounds in the track, and the speed.
    Loop { start: f64, end: f64, speed: f64 },
    /// A stretch of the recording itself (a scratch kept).
    Recording,
    /// A scratch played from the track, through the deck's places as
    /// logged: (seconds into the recording, seconds into the track).
    Scratch(Vec<(f64, f64)>),
}

/// A hard move whose log has a place at least this often (seconds) plays
/// from the track rather than as a stretch of the recording.
const FOLLOW_GAP: f64 = 0.05;

/// Builds the tracks from a read log.
pub fn from_timeline(t: &SetTimeline, audio: &Path, scratches: bool, slots: usize) -> Opened {
    let tempo = t
        .clips
        .first()
        .map(|c| t.tracks[c.track].bpm * t.speed_at(c.deck, c.start).abs())
        .filter(|b| *b > 40.0 && *b < 300.0)
        .map_or(FALLBACK_TEMPO, |b| (b * 100.0).round() / 100.0);
    let beat = |s: f64| s * tempo / 60.0;
    let length = t
        .length
        .max(t.clips.iter().map(|c| c.end).fold(0.0, f64::max));

    let mut tracks = Vec::new();
    for (k, &deck) in t.decks().iter().enumerate() {
        let runs = runs(t, deck, scratches);
        let mut track = Track::new(&format!("Deck {}", k + 1), Sound::Audio, vec![None; slots]);
        track.color = Some(DECK_COLORS[k % DECK_COLORS.len()]);
        track.volume = Some(fader_position(1.0));
        let mut mixer = DjMixerSettings::default();
        let lanes = mixer_lanes(t, deck, &beat, &mut mixer);
        track.devices.push(DeviceInfo {
            name: "DJ Mixer".into(),
            kind: "Built-in".into(),
            on: true,
            plugin: None,
            builtin: Some(crate::devices::Settings::DjMixer(mixer)),
        });
        track.automation = lanes;
        // The FX units heard on this deck, a DJ FX each.
        for (n, (fx, lanes)) in fx_devices(t, deck, &beat).into_iter().enumerate() {
            let device = track.devices.len();
            track.devices.push(DeviceInfo {
                name: format!("DJ FX {}", n + 1),
                kind: "Built-in".into(),
                on: true,
                plugin: None,
                builtin: Some(crate::devices::Settings::DjFx(fx)),
            });
            track
                .automation
                .extend(lanes.into_iter().map(|(index, points)| Lane {
                    target: Target::Device { device, index },
                    points,
                }));
        }
        // The crossfader, through its curve, as the track's volume.
        let xf = crossfader_lane(t, deck, &beat);
        if let Some(first) = xf.points.first() {
            track.volume = Some(first.value);
        }
        if xf.points.len() > 1 {
            track.automation.push(xf);
        }
        for run in runs {
            if let Some(p) = placed(t, deck, &run, audio, tempo) {
                track.arrangement.push(p);
            }
        }
        crate::arrangement::tidy(&mut track.arrangement);
        // The set as it was played, to comp back from after editing.
        let played = crate::takes::Take::new(AS_PLAYED, track.arrangement.clone());
        crate::takes::keep(&mut track.takes, played);
        tracks.push(track);
    }
    // The microphone and Aux inputs, each from its own file.
    for (name, path) in opendj_engine::recorder::input_files(audio) {
        let mut t = reference(&path, length, tempo, slots);
        t.name = name.to_string();
        t.muted = false;
        t.color = None;
        if let Some(p) = t.arrangement.first_mut() {
            p.clip.name = name.to_string();
        }
        tracks.push(t);
    }
    tracks.push(reference(audio, length, tempo, slots));

    // A locator where each track first plays.
    let mut locators: Vec<Locator> = Vec::new();
    for (i, lt) in t.tracks.iter().enumerate() {
        if let Some(c) = t.clips.iter().find(|c| c.track == i) {
            locators.push(Locator {
                name: track_name(&lt.artist, &lt.title),
                beat: beat(c.start),
            });
        }
    }
    locators.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    Opened {
        tracks,
        tempo,
        timeline: Timeline {
            locators,
            ..Default::default()
        },
        cue_only: false,
    }
}

/// A recording with only a cue sheet: the mix on one track, a locator per
/// track on the sheet.
pub fn from_cue(cue: &[CueTrack], audio: &Path, length: f64, slots: usize) -> Opened {
    let tempo = FALLBACK_TEMPO;
    let beat = |s: f64| s * tempo / 60.0;
    let mut mix = reference(audio, length.max(1.0), tempo, slots);
    mix.name = "Mix".into();
    mix.muted = false;
    mix.color = Some(DECK_COLORS[0]);
    let locators = cue
        .iter()
        .map(|c| Locator {
            name: track_name(&c.performer, &c.title),
            beat: beat(c.start),
        })
        .collect();
    Opened {
        tracks: vec![mix],
        tempo,
        timeline: Timeline {
            locators,
            ..Default::default()
        },
        cue_only: true,
    }
}

fn track_name(artist: &str, title: &str) -> String {
    match (artist.is_empty(), title.is_empty()) {
        (false, false) => format!("{artist} – {title}"),
        (true, false) => title.to_string(),
        (false, true) => artist.to_string(),
        (true, true) => "Untitled".to_string(),
    }
}

/// The recording, muted, on the Reference track.
fn reference(audio: &Path, length: f64, tempo: f64, slots: usize) -> Track {
    let beats = length * tempo / 60.0;
    let name = audio.file_stem().map_or("Recording".to_string(), |n| {
        n.to_string_lossy().into_owned()
    });
    let mut clip = Clip::new(&format!("{name} (recording)"), beats, Vec::new());
    clip.audio = Some(AudioClip {
        path: audio.to_path_buf(),
        data: None,
        stream: None,
        warp: vec![(0.0, 0.0), (beats, length)],
        start: 0.0,
        gain: 1.0,
        vinyl: false,
        pitch: 0.0,
        begin: None,
        once: false,
    });
    let mut track = Track::new(REFERENCE, Sound::Audio, vec![None; slots]);
    track.color = Some(REFERENCE_COLOR);
    track.muted = true;
    track.volume = Some(fader_position(1.0));
    track.arrangement.push(Placed::new(0.0, beats, clip));
    track
}

/// The fader position that gives `gain` (see [`crate::control::fader_gain`]).
pub fn fader_position(gain: f64) -> f32 {
    if gain <= 1e-4 {
        return 0.0;
    }
    let db = 20.0 * gain.log10();
    (1.0 - (6.0 - db) / 66.0).clamp(0.0, 1.0) as f32
}

/// The deck's playback as runs: its clips, a loop as one run, and hard
/// moves as stretches of the recording (or left out).
fn runs(t: &SetTimeline, deck: usize, scratches: bool) -> Vec<Run> {
    let mut runs: Vec<Run> = t
        .clips
        .iter()
        .filter(|c| c.deck == deck && c.end > c.start)
        .map(|c| Run {
            track: c.track,
            start: c.start,
            end: c.end,
            from: c.track_start,
            what: What::Play,
        })
        .collect();
    // A loop: one run from loop on to loop off in place of its rounds.
    for l in t.loops.iter().filter(|l| l.deck == deck && l.end > l.start) {
        let at = place_at(t, deck, &runs, l.start).unwrap_or(l.loop_start);
        let speed = t.speed_at(deck, l.start).abs().max(0.01);
        cut(&mut runs, t, deck, l.start, l.end);
        runs.push(Run {
            track: l.track,
            start: l.start,
            end: l.end,
            from: at,
            what: What::Loop {
                start: l.loop_start,
                end: l.loop_end,
                speed,
            },
        });
    }
    for m in t
        .hard_moves
        .iter()
        .filter(|m| m.deck == deck && m.end > m.start)
    {
        cut(&mut runs, t, deck, m.start, m.end);
        let file = m
            .track
            .and_then(|k| t.tracks.get(k))
            .and_then(|l| l.path.as_ref())
            .is_some_and(|p| p.exists());
        if file && m.followed(FOLLOW_GAP) {
            runs.push(Run {
                track: m.track.unwrap_or(0),
                start: m.start,
                end: m.end,
                from: m.path[0].1,
                what: What::Scratch(m.path.clone()),
            });
        } else if scratches {
            runs.push(Run {
                track: m.track.unwrap_or(0),
                start: m.start,
                end: m.end,
                from: m.start,
                what: What::Recording,
            });
        }
    }
    runs.sort_by(|a, b| a.start.total_cmp(&b.start));
    runs
}

/// Where the deck was in its track at `at`, from the run playing then.
fn place_at(t: &SetTimeline, deck: usize, runs: &[Run], at: f64) -> Option<f64> {
    let r = runs
        .iter()
        .find(|r| matches!(r.what, What::Play) && r.start <= at && at <= r.end)?;
    Some(advance(t, deck, r.from, r.start, at))
}

/// The place in the track at `to`, from `place` at `from`, following the
/// pitch fader between.
fn advance(t: &SetTimeline, deck: usize, place: f64, from: f64, to: f64) -> f64 {
    let mut p = place;
    let mut at = from;
    for c in speed_changes(t, deck, from, to) {
        p += (c - at) * t.speed_at(deck, at);
        at = c;
    }
    p + (to - at) * t.speed_at(deck, at)
}

/// When the deck's speed changed in `from..to`.
fn speed_changes(t: &SetTimeline, deck: usize, from: f64, to: f64) -> Vec<f64> {
    let g = opendj_engine::deck_group(deck);
    let mut times: Vec<f64> = ["rate", "rateRange", "rate_dir", "reverse"]
        .iter()
        .flat_map(|item| t.points(&format!("{g},{item}")))
        .map(|p| p.0)
        .filter(|&s| s > from && s < to)
        .collect();
    times.sort_by(f64::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    times
}

/// Takes `from..to` out of the deck's playing runs, keeping what's either
/// side (the later part starting where the deck is then).
fn cut(runs: &mut Vec<Run>, t: &SetTimeline, deck: usize, from: f64, to: f64) {
    let mut out = Vec::with_capacity(runs.len() + 1);
    for r in runs.drain(..) {
        if r.end <= from || r.start >= to || !matches!(r.what, What::Play) {
            out.push(r);
            continue;
        }
        if r.start < from {
            out.push(Run {
                end: from,
                ..r.clone()
            });
        }
        if r.end > to {
            out.push(Run {
                start: to,
                from: advance(t, deck, r.from, r.start, to),
                ..r
            });
        }
    }
    *runs = out;
}

/// A run as an Arrangement clip, warped so it plays where and as it was
/// played.
fn placed(t: &SetTimeline, deck: usize, run: &Run, audio: &Path, tempo: f64) -> Option<Placed> {
    let lt = t.tracks.get(run.track);
    let beat = |s: f64| s * tempo / 60.0;
    let (start, length) = (beat(run.start), beat(run.end - run.start));
    if length <= 1e-6 {
        return None;
    }
    let name = lt.map_or("Untitled".to_string(), |l| track_name(&l.artist, &l.title));
    let file = |path: &Path, warp: Vec<(f64, f64)>, loop_start: f64| AudioClip {
        path: path.to_path_buf(),
        data: None,
        stream: None,
        warp,
        start: loop_start,
        gain: 1.0,
        vinyl: false,
        pitch: 0.0,
        begin: None,
        once: false,
    };
    match run.what {
        What::Play => {
            let path = lt.and_then(|l| l.path.clone())?;
            // A marker where it starts, where the pitch fader moved, and
            // where it ends.
            let mut warp = vec![(0.0, run.from)];
            let mut place = run.from;
            let mut at = run.start;
            for c in speed_changes(t, deck, run.start, run.end)
                .into_iter()
                .chain([run.end])
            {
                place += (c - at) * t.speed_at(deck, at);
                at = c;
                warp.push((beat(c - run.start), place));
            }
            // A deck played backwards can't be warped forwards: a stretch
            // of it isn't kept.
            if warp.windows(2).any(|w| w[1].1 < w[0].1) {
                return None;
            }
            let mut clip = Clip::new(&name, length, Vec::new());
            clip.audio = Some(file(&path, warp, 0.0));
            Some(Placed::new(start, length, clip))
        }
        What::Loop {
            start: ls,
            end: le,
            speed,
        } => {
            let path = lt.and_then(|l| l.path.clone())?;
            let round = beat((le - ls) / speed);
            if round <= 1e-6 {
                return None;
            }
            // The clip from the loop's start: its loop is the whole clip.
            let mut clip = Clip::new(&name, round, Vec::new());
            clip.audio = Some(file(&path, vec![(0.0, ls), (round, le)], 0.0));
            let mut p = Placed::new(start, length, clip);
            p.looped = true;
            p.offset = beat(((run.from - ls) / speed).max(0.0)) % round;
            Some(p)
        }
        What::Scratch(ref places) => {
            let path = lt.and_then(|l| l.path.clone())?;
            let warp = places
                .iter()
                .map(|&(at, s)| (beat(at - run.start), s))
                .collect();
            let mut clip = Clip::new(&format!("{name} (scratch)"), length, Vec::new());
            let mut audio = file(&path, warp, 0.0);
            audio.vinyl = true;
            clip.audio = Some(audio);
            Some(Placed::new(start, length, clip))
        }
        What::Recording => {
            let mut clip = Clip::new(&format!("{name} (scratch)"), length, Vec::new());
            clip.audio = Some(file(audio, vec![(0.0, run.start), (length, run.end)], 0.0));
            Some(Placed::new(start, length, clip))
        }
    }
}

/// A lane's points from a series of `(seconds, value)`: thinned, with a
/// point holding the old value before a jump after a still stretch.
fn lane_points(series: &[(f64, f32)], beat: &dyn Fn(f64) -> f64) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(series.len());
    let mut last: Option<(f64, f32)> = None;
    for &(s, v) in series {
        if let Some((ls, lv)) = last {
            if (v - lv).abs() < 1e-6 {
                continue;
            }
            if s - ls < THIN && out.len() > 1 {
                // Close to the one before: that one takes this value.
                if let Some(p) = out.last_mut() {
                    p.value = v;
                }
                last = Some((ls, v));
                continue;
            }
            if s - ls > HOLD {
                out.push(Point::new(beat(s - 0.005), lv));
            }
        }
        out.push(Point::new(beat(s), v));
        last = Some((s, v));
    }
    out
}

/// The times any of `controls` changed, the start first.
fn change_times(t: &SetTimeline, controls: &[String]) -> Vec<f64> {
    let mut times: Vec<f64> = controls
        .iter()
        .flat_map(|c| t.points(c))
        .map(|p| p.0)
        .chain([0.0])
        .collect();
    times.sort_by(f64::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    times
}

/// A control's value at `s`: its last change up to then, None before the
/// log first gives it.
fn logged(t: &SetTimeline, name: &str, s: f64) -> Option<f64> {
    let points = t.points(name);
    let i = points.partition_point(|p| p.0 <= s);
    (i > 0).then(|| points[i - 1].1)
}

/// The DJ Mixer's lanes for `deck` (only settings that moved), and its
/// settings at the start in `mixer`.
fn mixer_lanes(
    t: &SetTimeline,
    deck: usize,
    beat: &dyn Fn(f64) -> f64,
    mixer: &mut DjMixerSettings,
) -> Vec<Lane> {
    use opendj_engine::{deck_group, eq_group, quick_effect_group};
    let (g, eq, qe) = (deck_group(deck), eq_group(deck), quick_effect_group(deck));
    let value = |name: &str, s: f64, default: f64| logged(t, name, s).unwrap_or(default);
    // Each setting: the controls that drive it, and its value at a time.
    type Of<'a> = Box<dyn Fn(f64) -> f32 + 'a>;
    let mut settings: Vec<(usize, Vec<String>, Of)> = Vec::new();
    for (index, item) in [(dj_mixer::GAIN, "pregain"), (dj_mixer::FADER, "volume")] {
        let name = format!("{g},{item}");
        let g = g.clone();
        settings.push((
            index,
            vec![name.clone()],
            Box::new(move |s| {
                DjMixerSettings::from_control(&g, item, value(&name, s, 1.0)).map_or(0.0, |x| x.1)
            }),
        ));
    }
    for (index, n) in [(dj_mixer::LOW, 1), (dj_mixer::MID, 2), (dj_mixer::HIGH, 3)] {
        let knob = format!("{eq},parameter{n}");
        let kill = format!("{eq},button_parameter{n}");
        let eq = eq.clone();
        settings.push((
            index,
            vec![knob.clone(), kill.clone()],
            Box::new(move |s| {
                let item = if value(&kill, s, 0.0) > 0.5 {
                    format!("button_parameter{n}")
                } else {
                    format!("parameter{n}")
                };
                let v = if item.starts_with("button") {
                    1.0
                } else {
                    value(&knob, s, 1.0)
                };
                DjMixerSettings::from_control(&eq, &item, v).map_or(0.0, |x| x.1)
            }),
        ));
    }
    {
        let name = format!("{qe},super1");
        let qe = qe.clone();
        settings.push((
            dj_mixer::FILTER,
            vec![name.clone()],
            Box::new(move |s| {
                DjMixerSettings::from_control(&qe, "super1", value(&name, s, 0.5))
                    .map_or(0.0, |x| x.1)
            }),
        ));
    }
    let mut lanes = Vec::new();
    for (index, controls, of) in settings {
        let series: Vec<(f64, f32)> = change_times(t, &controls)
            .into_iter()
            .map(|s| (s, of(s)))
            .collect();
        if let Some(first) = series.first() {
            mixer.set(index, first.1);
        }
        let points = lane_points(&series, beat);
        if points.len() > 1 {
            lanes.push(Lane {
                target: Target::Device { device: 0, index },
                points,
            });
        }
    }
    lanes
}

/// A device setting's lane: its index and points.
type SettingLane = (usize, Vec<Point>);

/// The effect units heard on `deck` during the set, each as a DJ FX with
/// its settings at the start and its lanes (setting index, points) for the
/// settings that moved. A slot counts as on while its unit is on, sent to
/// the deck and the slot itself is on.
fn fx_devices(
    t: &SetTimeline,
    deck: usize,
    beat: &dyn Fn(f64) -> f64,
) -> Vec<(DjFxSettings, Vec<SettingLane>)> {
    use opendj_engine::{
        deck_group, effect_group, effect_unit_group, EFFECTS_PER_UNIT, MAX_PARAMETERS, MIC_FX_UNIT,
        NUM_EFFECT_UNITS,
    };
    let value = |name: &str, s: f64, default: f64| logged(t, name, s).unwrap_or(default);
    let route = format!("group_{}_enable", deck_group(deck));
    let mut out = Vec::new();
    for u in (0..NUM_EFFECT_UNITS).filter(|&u| u != MIC_FX_UNIT) {
        let ug = effect_unit_group(u);
        let (enabled, routed, mix) = (
            format!("{ug},enabled"),
            format!("{ug},{route}"),
            format!("{ug},mix"),
        );
        type Of<'a> = Box<dyn Fn(f64) -> f32 + 'a>;
        let mut settings: Vec<(usize, Vec<String>, Of)> = Vec::new();
        for slot in 0..EFFECTS_PER_UNIT.min(dj_fx::SLOTS) {
            let eg = effect_group(u, slot);
            let (loaded, on) = (format!("{eg},loaded_effect"), format!("{eg},enabled"));
            settings.push((
                dj_fx::effect(slot),
                vec![loaded.clone()],
                Box::new(move |s| value(&loaded, s, 0.0).round().max(0.0) as f32),
            ));
            let (enabled, routed) = (enabled.clone(), routed.clone());
            settings.push((
                dj_fx::on(slot),
                vec![on.clone(), enabled.clone(), routed.clone()],
                Box::new(move |s| {
                    let lit = |c: &str, d: f64| value(c, s, d) > 0.5;
                    (lit(&enabled, 1.0) && lit(&routed, 0.0) && lit(&on, 0.0)) as u8 as f32
                }),
            ));
            for k in 0..MAX_PARAMETERS {
                let name = format!("{eg},parameter{}", k + 1);
                settings.push((
                    dj_fx::parameter(slot, k),
                    vec![name.clone()],
                    Box::new(move |s| value(&name, s, 0.0).clamp(0.0, 1.0) as f32),
                ));
            }
        }
        settings.push((
            dj_fx::MIX,
            vec![mix.clone()],
            Box::new(move |s| value(&mix, s, 1.0).clamp(0.0, 1.0) as f32),
        ));
        let series: Vec<(usize, Vec<(f64, f32)>)> = settings
            .into_iter()
            .map(|(index, controls, of)| {
                let series = change_times(t, &controls)
                    .into_iter()
                    .map(|s| (s, of(s)))
                    .collect();
                (index, series)
            })
            .collect();
        // Heard on this deck: a slot with an effect on at some point.
        let heard = (0..dj_fx::SLOTS).any(|slot| {
            let of = |i: usize| series.iter().find(|(x, _)| *x == i).map(|(_, v)| v);
            of(dj_fx::on(slot)).is_some_and(|on| on.iter().any(|(_, v)| *v > 0.5))
        });
        if !heard {
            continue;
        }
        let mut fx = DjFxSettings::default();
        let mut lanes = Vec::new();
        for (index, series) in series {
            if let Some(first) = series.first() {
                fx.set(index, first.1);
            }
            let points = lane_points(&series, beat);
            if points.len() > 1 {
                lanes.push((index, points));
            }
        }
        out.push((fx, lanes));
    }
    out
}

/// The track's volume lane: the crossfader's gain for the deck, as fader
/// positions.
fn crossfader_lane(t: &SetTimeline, deck: usize, beat: &dyn Fn(f64) -> f64) -> Lane {
    let g = opendj_engine::deck_group(deck);
    let controls = [
        "[Master],crossfader".to_string(),
        "[Mixer],crossfader_enabled".to_string(),
        "[Mixer Profile],xFaderReverse".to_string(),
        "[Mixer Profile],xFaderShape".to_string(),
        "[Mixer Profile],xFaderCutIn".to_string(),
        format!("{g},orientation"),
    ];
    let series: Vec<(f64, f32)> = change_times(t, &controls)
        .into_iter()
        .map(|s| (s, fader_position(t.crossfader_gain(deck, s))))
        .collect();
    Lane {
        target: Target::Volume,
        points: lane_points(&series, beat),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A log: two tracks on decks 1 and 2, a crossfade at 60 s, deck 1's
    /// low killed at 50 s and its pitch up 4% at 30 s.
    fn log() -> String {
        let lines = [
            r#"{"opendj_recording":1,"started":"2026-11-30T20:00:00Z","audio":"set.wav"}"#,
            r#"{"t":0,"snapshot":{"[Master],crossfader":-1,"[Channel1],volume":1,"[Channel2],volume":1,"[Channel1],rateRange":0.08,"[Channel2],rateRange":0.08}}"#,
            r#"{"t":0,"load":{"deck":1,"artist":"A","title":"One","path":"/music/one.flac","bpm":125,"key":"8A"}}"#,
            r#"{"t":0,"c":"[Channel1],play","v":1}"#,
            r#"{"t":0,"pos":{"deck":1,"s":10}}"#,
            r#"{"t":30,"c":"[Channel1],rate","v":0.5}"#,
            r#"{"t":40,"load":{"deck":2,"artist":"B","title":"Two","path":"/music/two.flac","bpm":124,"key":"9A"}}"#,
            r#"{"t":50,"c":"[EqualizerRack1_[Channel1]_Effect1],button_parameter1","v":1}"#,
            r#"{"t":55,"c":"[Channel2],play","v":1}"#,
            r#"{"t":55,"pos":{"deck":2,"s":0}}"#,
            r#"{"t":60,"c":"[Master],crossfader","v":0}"#,
            r#"{"t":64,"c":"[Master],crossfader","v":1}"#,
            r#"{"t":70,"c":"[Channel1],play","v":0}"#,
            r#"{"t":100,"c":"[Channel2],play","v":0}"#,
            r#"{"t":100,"end":true}"#,
        ];
        lines.join("\n")
    }

    #[test]
    fn a_scratch_logged_every_block_plays_from_the_track() {
        let dir = std::env::temp_dir().join(format!("odj-scratch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("one.wav");
        std::fs::write(&song, b"").unwrap();
        let mut lines = vec![
            r#"{"opendj_recording":1,"started":"2026-12-08T20:00:00Z","audio":"set.wav"}"#
                .to_string(),
            r#"{"t":0,"snapshot":{"[Channel1],volume":1}}"#.to_string(),
            format!(
                r#"{{"t":0,"load":{{"deck":1,"artist":"A","title":"One","path":{:?},"bpm":120,"key":"8A"}}}}"#,
                song.display().to_string()
            ),
            r#"{"t":0,"c":"[Channel1],play","v":1}"#.to_string(),
            r#"{"t":0,"pos":{"deck":1,"s":10}}"#.to_string(),
            r#"{"t":20,"pos":{"deck":1,"s":30}}"#.to_string(),
            r#"{"t":20,"c":"[Channel1],scratch2_enable","v":1}"#.to_string(),
        ];
        // A hand pulls the record back half a second and lets it go, a
        // place every 10 ms.
        for k in 1..=50 {
            let t = 20.0 + k as f64 * 0.01;
            let s = if k <= 25 {
                30.0 - k as f64 * 0.02
            } else {
                29.5 + (k - 25) as f64 * 0.02
            };
            lines.push(format!(r#"{{"t":{t:.2},"pos":{{"deck":1,"s":{s:.2}}}}}"#));
        }
        lines.push(r#"{"t":20.5,"c":"[Channel1],scratch2_enable","v":0}"#.to_string());
        lines.push(r#"{"t":40,"c":"[Channel1],play","v":0}"#.to_string());
        lines.push(r#"{"t":40,"end":true}"#.to_string());
        let t = SetTimeline::parse(&lines.join("\n")).expect("log reads");
        let o = from_timeline(&t, Path::new("/rec/set.wav"), true, 8);
        let scratch = o.tracks[0]
            .arrangement
            .iter()
            .find(|p| p.clip.audio.as_ref().is_some_and(|a| a.vinyl))
            .expect("the scratch, from the track");
        let a = scratch.clip.audio.as_ref().unwrap();
        assert_eq!(a.path, song);
        // Where the hand was: back to 29.5 s at 20.25 s, then forward.
        assert!((scratch.start - 20.0 * 2.0).abs() < 1e-6);
        assert!((a.place(0.25 * 2.0) - 29.5).abs() < 1e-6, "{:?}", a.warp);
        assert!((a.place(0.5 * 2.0) - 30.0).abs() < 1e-6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_mic_recorded_beside_the_set_gets_its_own_track() {
        let dir = std::env::temp_dir().join(format!("odj-inputs-{}", std::process::id()));
        let inputs = dir.join(opendj_engine::recorder::INPUTS_DIR);
        std::fs::create_dir_all(&inputs).unwrap();
        let audio = dir.join("set.wav");
        std::fs::write(&audio, b"").unwrap();
        std::fs::write(inputs.join("set Mic.flac"), b"").unwrap();
        let t = SetTimeline::parse(&log()).expect("log reads");
        let o = from_timeline(&t, &audio, true, 8);
        let names: Vec<&str> = o.tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Deck 1", "Deck 2", "Mic", REFERENCE]);
        let mic = &o.tracks[2];
        assert!(!mic.muted);
        assert!(crate::tracklist::beside_the_songs(mic));
        // The tracklist is still the two songs.
        assert_eq!(crate::tracklist::entries(&o.tracks).len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_logged_set_opens_as_decks_and_a_reference() {
        let t = SetTimeline::parse(&log()).expect("log reads");
        let o = from_timeline(&t, Path::new("/rec/set.wav"), true, 8);
        assert_eq!(o.tempo, 125.0);
        let names: Vec<&str> = o.tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Deck 1", "Deck 2", REFERENCE]);
        assert!(o.tracks[2].muted);
        // Deck 1: one clip of "One" from 0 to 70 s, warped through the
        // pitch move at 30 s (4% faster after).
        let d1 = &o.tracks[0];
        assert_eq!(d1.arrangement.len(), 1);
        assert_eq!(d1.takes.len(), 1);
        assert_eq!(d1.takes[0].name, AS_PLAYED);
        let p = &d1.arrangement[0];
        assert_eq!(p.clip.name, "A – One");
        assert!((p.length - 70.0 * 125.0 / 60.0).abs() < 1e-6);
        let warp = &p.clip.audio.as_ref().unwrap().warp;
        assert_eq!(warp.first(), Some(&(0.0, 10.0)));
        let end = warp.last().unwrap();
        assert!(
            (end.1 - (10.0 + 30.0 + 40.0 * 1.04)).abs() < 1e-6,
            "{warp:?}"
        );
        // Its low is killed at 50 s, on the DJ Mixer's lane.
        let low = d1
            .automation
            .iter()
            .find(|l| {
                l.target
                    == (Target::Device {
                        device: 0,
                        index: dj_mixer::LOW,
                    })
            })
            .expect("a low lane");
        assert_eq!(low.points.last().unwrap().value, dj_mixer::EQ_DB.0);
        // Before that it was as the knob left it: flat, as the device
        // starts.
        assert_eq!(low.points.first().unwrap().value, 0.0);
        let Some(crate::devices::Settings::DjMixer(m)) = &d1.devices[0].builtin else {
            panic!("a DJ Mixer");
        };
        assert_eq!((m.low_db, m.filter, m.fader), (0.0, 0.0, 1.0));
        // The crossfader on the left, then over to the right: deck 1's
        // volume goes down to nothing.
        let vol = d1
            .automation
            .iter()
            .find(|l| l.target == Target::Volume)
            .unwrap();
        assert!(vol.points.first().unwrap().value > 0.85);
        assert_eq!(vol.points.last().unwrap().value, 0.0);
        // A locator per track, where each first plays.
        let locs: Vec<(&str, f64)> = o
            .timeline
            .locators
            .iter()
            .map(|l| (l.name.as_str(), l.beat))
            .collect();
        assert_eq!(locs.len(), 2);
        assert_eq!(locs[0].0, "A – One");
        assert!((locs[1].1 - 55.0 * 125.0 / 60.0).abs() < 1e-6);
    }

    #[test]
    fn deck_effects_open_as_a_dj_fx_with_an_on_lane() {
        // Unit 1 sent to deck 2, its echo on from 80 to 90 s.
        let fx = [
            r#"{"t":0,"snapshot":{"[EffectRack1_EffectUnit1],enabled":1,"[EffectRack1_EffectUnit1],group_[Channel2]_enable":1,"[EffectRack1_EffectUnit1_Effect1],loaded_effect":1,"[EffectRack1_EffectUnit1_Effect1],parameter2":0.4}}"#,
            r#"{"t":80,"c":"[EffectRack1_EffectUnit1_Effect1],enabled","v":1}"#,
            r#"{"t":90,"c":"[EffectRack1_EffectUnit1_Effect1],enabled","v":0}"#,
        ];
        let mut lines: Vec<String> = log().lines().map(String::from).collect();
        let end = lines.len() - 1;
        lines.splice(end..end, fx.iter().map(|l| l.to_string()));
        let t = SetTimeline::parse(&lines.join("\n")).expect("log reads");
        let o = from_timeline(&t, Path::new("/rec/set.wav"), true, 8);
        assert_eq!(o.tracks[0].devices.len(), 1, "deck 1 had no effects");
        let d2 = &o.tracks[1];
        assert_eq!(d2.devices.len(), 2);
        assert_eq!(d2.devices[1].name, "DJ FX 1");
        let Some(crate::devices::Settings::DjFx(s)) = &d2.devices[1].builtin else {
            panic!("a DJ FX");
        };
        assert_eq!(s.slots[0].effect, 1);
        assert!(!s.slots[0].on);
        assert!((s.slots[0].params[1] - 0.4).abs() < 1e-6);
        let on = d2
            .automation
            .iter()
            .find(|l| {
                l.target
                    == (Target::Device {
                        device: 1,
                        index: dj_fx::on(0),
                    })
            })
            .expect("an on lane");
        let at = |s: f64| on.points.iter().rev().find(|p| p.beat <= s * 125.0 / 60.0);
        assert_eq!(at(85.0).map(|p| p.value), Some(1.0));
        assert_eq!(at(95.0).map(|p| p.value), Some(0.0));
    }

    #[test]
    fn a_cue_sheet_opens_as_the_mix_with_locators() {
        let cue = [
            CueTrack {
                title: "One".into(),
                performer: "A".into(),
                start: 0.0,
            },
            CueTrack {
                title: "Two".into(),
                performer: "B".into(),
                start: 120.0,
            },
        ];
        let o = from_cue(&cue, Path::new("/rec/set.wav"), 300.0, 8);
        assert!(o.cue_only);
        assert_eq!(o.tracks.len(), 1);
        assert!(!o.tracks[0].muted);
        assert_eq!(o.timeline.locators[1].beat, 240.0);
    }

    #[test]
    fn fader_position_inverts_the_fader() {
        for pos in [0.2f32, 0.5, 0.909, 1.0] {
            let g = crate::control::fader_gain(pos) as f64;
            assert!((fader_position(g) - pos).abs() < 1e-3);
        }
        assert_eq!(fader_position(0.0), 0.0);
    }
}

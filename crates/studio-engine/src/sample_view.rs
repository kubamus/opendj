//! The sample editor, an audio clip's Clip View laid out as Live's, without
//! its window: the open clip, the view (zoom and scroll), dragging the loop
//! brace and the start marker, the boxes' steps, and a [`Frame`] of what to
//! draw. openDJ Studio and openDJ's Session deck each put the frame on
//! their own panel.

use std::fmt::Write as _;

use crate::clip::{AudioClip, AudioSet, Clip, MIN_AUDIO_LOOP};
use crate::control::Controls;
use crate::engine::SlotState;
use crate::peaks;

/// The rows over the waveform, as the panels have them: bar numbers, the
/// loop brace, the start marker's flag.
pub const RULER: f64 = 16.0;
pub const BRACE: f64 = 10.0;
pub const FLAG: f64 = 10.0;
/// Pixels per beat, at most zoomed out and in.
const MIN_PPB: f64 = 0.5;
const MAX_PPB: f64 = 2000.0;
/// How near the pointer has to be to an edge to take it, in pixels.
const GRAB: f64 = 5.0;
/// The grids a drag snaps to, coarsest first; the finest at least
/// [`SNAP_PX`] wide is used.
const GRIDS: [f64; 9] = [16.0, 8.0, 4.0, 2.0, 1.0, 0.5, 0.25, 0.125, 0.0625];
const SNAP_PX: f64 = 10.0;
/// A step of the gain box, in dB, and its range (as Live's clip gain).
const GAIN_STEP_DB: f32 = 0.5;
const MIN_GAIN_DB: f32 = -70.0;
const MAX_GAIN_DB: f32 = 24.0;

/// What the pointer does over the waveform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Moved,
    Pressed,
    Dragged,
    Released,
}

impl Pointer {
    /// As the panels send it: 0 moved, 1 pressed, 2 dragged, 3 let go.
    pub fn from_index(kind: i32) -> Pointer {
        match kind {
            1 => Pointer::Pressed,
            2 => Pointer::Dragged,
            3 => Pointer::Released,
            _ => Pointer::Moved,
        }
    }
}

/// What a drag moves.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Begin,
    LoopStart,
    LoopEnd,
    /// The whole brace, held this many beats from its start.
    Loop(f64),
}

/// A place or a length in the clip as Live writes it: bars, beats and
/// sixteenths.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Time {
    pub bars: String,
    pub beats: String,
    pub sixteenths: String,
}

/// What a panel draws: texts as shown, places in the view's pixels, and
/// lines and waveforms as SVG path commands over the view.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub track_name: String,
    /// The clip's colour, or its track's (0xRRGGBB).
    pub color: u32,
    pub clip_name: String,
    /// The file's name, and whether it couldn't be read.
    pub file: String,
    pub missing: bool,
    pub start: Time,
    pub end: Time,
    pub position: Time,
    pub length: Time,
    pub looped: bool,
    /// The file's tempo ("120.00"); empty for an unwarped clip.
    pub tempo: String,
    pub gain: String,
    pub semitones: String,
    pub cents: String,
    /// The waveform outside the loop, and inside it.
    pub wave: String,
    pub wave_loop: String,
    pub bar_lines: String,
    pub beat_lines: String,
    /// Bar numbers on the ruler: where, and the number.
    pub labels: Vec<(f64, String)>,
    pub file_x: f64,
    pub file_w: f64,
    pub loop_x: f64,
    pub loop_w: f64,
    pub begin_x: f64,
}

/// The open clip and how it is looked at.
#[derive(Default)]
pub struct View {
    open: Option<(usize, usize)>,
    w: f64,
    h: f64,
    /// Pixels per beat, and the clip beat at the view's left edge.
    ppb: f64,
    left: f64,
    /// The view still has to be fitted to the clip.
    fit: bool,
    drag: Option<Drag>,
    cursor: i32,
    /// Something changed that the next frame must draw.
    dirty: bool,
    /// The waveform overviews' version when last drawn.
    peaks_seen: u64,
}

/// The audio clip in a slot.
fn audio(c: &Controls, track: usize, scene: usize) -> Option<(Clip, AudioClip)> {
    let clip = c.clip(track, scene)?;
    let a = clip.audio.clone()?;
    Some((clip, a))
}

impl View {
    /// The slot whose clip is open.
    pub fn open(&self) -> Option<(usize, usize)> {
        self.open
    }

    /// Whether a slot holds an audio clip, which this editor opens.
    pub fn opens(c: &Controls, track: usize, scene: usize) -> bool {
        audio(c, track, scene).is_some()
    }

    /// Opens a slot's audio clip; false when it holds none.
    pub fn show(&mut self, c: &Controls, track: usize, scene: usize) -> bool {
        if !View::opens(c, track, scene) {
            return false;
        }
        c.select(track, Some(scene));
        if self.open != Some((track, scene)) {
            self.open = Some((track, scene));
            self.fit = true;
            self.drag = None;
        }
        self.dirty = true;
        true
    }

    pub fn close(&mut self) {
        self.open = None;
        self.drag = None;
    }

    /// The next frame draws everything again.
    pub fn redraw(&mut self) {
        self.dirty = true;
    }

    /// The waveform's size on the panel.
    pub fn resized(&mut self, w: f64, h: f64) {
        // The first size it gets is what the clip is fitted to.
        if self.w <= 0.0 {
            self.fit = true;
        }
        self.w = w;
        self.h = h;
        self.dirty = true;
    }

    /// Under the pointer: 0 nothing, 1 a loop end, 2 the loop, 3 the start
    /// marker.
    pub fn cursor(&self) -> i32 {
        self.cursor
    }

    fn x(&self, beat: f64) -> f64 {
        (beat - self.left) * self.ppb
    }

    fn beat(&self, x: f64) -> f64 {
        self.left + x / self.ppb.max(1e-9)
    }

    /// The grid drags snap to at this zoom.
    fn grid(&self) -> f64 {
        GRIDS
            .iter()
            .rev()
            .copied()
            .find(|g| g * self.ppb >= SNAP_PX)
            .unwrap_or(GRIDS[0])
    }

    fn snapped(&self, beat: f64, free: bool) -> f64 {
        if free {
            beat
        } else {
            let g = self.grid();
            (beat / g).round() * g
        }
    }

    /// Shows the file whole when the loop is a fair part of it, else the
    /// loop and the start marker with some room either side.
    fn fit(&mut self, clip: &Clip, a: &AudioClip) {
        let lo = a.begin().min(a.start);
        let hi = a.start + clip.beats;
        let (lo, hi) = match a.file_beats() {
            Some((f0, f1)) if f1 - f0 <= 8.0 * (hi - lo) => (f0.min(lo), f1.max(hi)),
            _ => (lo - (hi - lo) * 0.25, hi + (hi - lo) * 0.25),
        };
        let span = (hi - lo).max(MIN_AUDIO_LOOP);
        self.ppb = (self.w / (span * 1.04)).clamp(MIN_PPB, MAX_PPB);
        self.left = lo - span * 0.02;
    }

    /// What is under the pointer.
    fn hit(&self, clip: &Clip, a: &AudioClip, x: f64, y: f64) -> Option<Drag> {
        let (l0, l1) = (self.x(a.start), self.x(a.start + clip.beats));
        let bx = self.x(a.begin());
        if y >= RULER + BRACE {
            let on_flag = y < RULER + BRACE + FLAG && x >= bx - 2.0 && x <= bx + FLAG;
            return (on_flag || (x - bx).abs() <= GRAB).then_some(Drag::Begin);
        }
        if (x - l1).abs() <= GRAB {
            Some(Drag::LoopEnd)
        } else if (x - l0).abs() <= GRAB {
            Some(Drag::LoopStart)
        } else if x > l0 && x < l1 {
            Some(Drag::Loop(self.beat(x) - a.start))
        } else {
            None
        }
    }

    /// The frame to draw, when something changed since the last one (the
    /// set, the view, or a file's overview read); None otherwise. A clip
    /// that is gone closes the view: check [`View::open`] after.
    pub fn frame(&mut self, c: &Controls) -> Option<Frame> {
        let (t, s) = self.open?;
        let Some((clip, a)) = audio(c, t, s) else {
            self.close();
            return None;
        };
        let seen = peaks::version();
        if std::mem::replace(&mut self.peaks_seen, seen) != seen {
            self.dirty = true;
        }
        if self.w <= 0.0 || !std::mem::take(&mut self.dirty) {
            return None;
        }
        if std::mem::take(&mut self.fit) {
            self.fit(&clip, &a);
        }
        let info = c.tracks().get(t).cloned();
        let mut f = self.draw(&clip, &a, c.monitor.tempo());
        f.track_name = info.as_ref().map_or(String::new(), |i| i.name.clone());
        f.color = clip.color.or(info.map(|i| i.color)).unwrap_or(0);
        Some(f)
    }

    /// The playhead in the view's pixels; below 0 when the clip isn't
    /// playing or it is out of view.
    pub fn playhead(&self, c: &Controls) -> f64 {
        let Some((t, s)) = self.open else {
            return -1.0;
        };
        let Some((clip, a)) = audio(c, t, s) else {
            return -1.0;
        };
        let progress = c.monitor.progress(t) as f64;
        if c.monitor.slot(t, s) != SlotState::Playing || progress < 0.0 {
            return -1.0;
        }
        let x = self.x(a.start + progress * clip.beats);
        if x < 0.0 || x > self.w {
            -1.0
        } else {
            x
        }
    }

    /// The pointer over the waveform, at `x`, `y` in the view; `free`
    /// drags without snapping.
    pub fn pointer(&mut self, c: &Controls, kind: Pointer, x: f64, y: f64, free: bool) {
        let Some((t, s)) = self.open else { return };
        let Some((clip, a)) = audio(c, t, s) else {
            return;
        };
        match kind {
            Pointer::Pressed => self.drag = self.hit(&clip, &a, x, y),
            Pointer::Released => self.drag = None,
            Pointer::Dragged => {
                let Some(drag) = self.drag else { return };
                let end = a.start + clip.beats;
                let at = self.snapped(self.beat(x), free);
                let set = match drag {
                    Drag::Begin => AudioSet::Begin(at),
                    Drag::LoopStart => {
                        let start = at.min(end - MIN_AUDIO_LOOP);
                        AudioSet::Loop {
                            start,
                            beats: end - start,
                        }
                    }
                    Drag::LoopEnd => AudioSet::Loop {
                        start: a.start,
                        beats: at - a.start,
                    },
                    Drag::Loop(held) => AudioSet::Loop {
                        start: self.snapped(self.beat(x) - held, free),
                        beats: clip.beats,
                    },
                };
                if c.set_audio(t, s, set) {
                    self.dirty = true;
                }
                return;
            }
            Pointer::Moved => {}
        }
        self.cursor = match self.drag.or_else(|| self.hit(&clip, &a, x, y)) {
            Some(Drag::LoopStart | Drag::LoopEnd) => 1,
            Some(Drag::Loop(_)) => 2,
            Some(Drag::Begin) => 3,
            None => 0,
        };
    }

    /// A time box dragged by `steps` of its part (0 bars, 1 beats, 2
    /// sixteenths): "start", "end", "position" or "length".
    pub fn step(&mut self, c: &Controls, what: &str, part: i32, steps: i32) {
        let Some((t, s)) = self.open else { return };
        let Some((clip, a)) = audio(c, t, s) else {
            return;
        };
        let by = steps as f64
            * match part {
                0 => 4.0,
                1 => 1.0,
                _ => 0.25,
            };
        let set = match what {
            "start" => AudioSet::Begin(a.begin() + by),
            "position" => AudioSet::Loop {
                start: a.start + by,
                beats: clip.beats,
            },
            "end" | "length" => AudioSet::Loop {
                start: a.start,
                beats: clip.beats + by,
            },
            _ => return,
        };
        if c.set_audio(t, s, set) {
            self.dirty = true;
        }
    }

    /// One of the sample's boxes or buttons: "loop" (0 or 1), "gain",
    /// "pitch" and "cents" (steps), their "-reset", "tempo" (above 0
    /// doubles, else halves).
    pub fn set(&mut self, c: &Controls, what: &str, v: f32) {
        let Some((t, s)) = self.open else { return };
        let Some((_, a)) = audio(c, t, s) else {
            return;
        };
        let (semis, cents) = pitch_parts(a.pitch);
        let set = match what {
            "loop" => AudioSet::Looped(v > 0.5),
            "gain" => {
                let db = (gain_db(a.gain) + v * GAIN_STEP_DB).clamp(MIN_GAIN_DB, MAX_GAIN_DB);
                AudioSet::Gain(if db <= MIN_GAIN_DB {
                    0.0
                } else {
                    10f32.powf(db / 20.0)
                })
            }
            "gain-reset" => AudioSet::Gain(1.0),
            "pitch" => AudioSet::Pitch((semis + v as i32) as f32 + cents as f32 / 100.0),
            "pitch-reset" => AudioSet::Pitch(cents as f32 / 100.0),
            "cents" => {
                let cents = (cents + v as i32).clamp(-50, 50);
                AudioSet::Pitch(semis as f32 + cents as f32 / 100.0)
            }
            "cents-reset" => AudioSet::Pitch(semis as f32),
            "tempo" => AudioSet::Tempo(v > 0.0),
            _ => return,
        };
        if c.set_audio(t, s, set) {
            self.dirty = true;
        }
    }

    /// Scrolls sideways, or zooms around `at`.
    pub fn scroll(&mut self, dx: f64, dy: f64, zoom: bool, at: f64) {
        if self.ppb <= 0.0 {
            return;
        }
        if zoom {
            let under = self.beat(at);
            self.ppb = (self.ppb * (dy / 240.0).exp()).clamp(MIN_PPB, MAX_PPB);
            self.left = under - at / self.ppb;
        } else {
            let d = if dx != 0.0 { dx } else { dy };
            self.left -= d / self.ppb;
        }
        self.dirty = true;
    }

    /// The clip as the panel shows it.
    fn draw(&self, clip: &Clip, a: &AudioClip, tempo: f64) -> Frame {
        let missing = a.data.is_none() && a.stream.is_none();
        let end = a.start + clip.beats;
        let db = gain_db(a.gain);
        let (semis, cents) = pitch_parts(a.pitch);
        let signed = |v: i32, unit: &str| {
            if v == 0 {
                format!("0 {unit}")
            } else {
                format!("{v:+} {unit}")
            }
        };
        let mut f = Frame {
            clip_name: clip.name.clone(),
            file: a
                .path
                .file_name()
                .map_or(String::new(), |n| n.to_string_lossy().into_owned()),
            missing,
            start: place(a.begin()),
            end: place(end),
            position: place(a.start),
            length: span(clip.beats),
            looped: !a.once,
            tempo: a.file_tempo().map_or(String::new(), |t| format!("{t:.2}")),
            gain: if db <= MIN_GAIN_DB {
                "-inf dB".into()
            } else {
                format!("{db:+.1} dB")
            },
            semitones: signed(semis, "st"),
            cents: signed(cents, "ct"),
            ..Frame::default()
        };

        let w = self.w.max(0.0) as usize;
        let top = RULER + BRACE + FLAG;
        let (mid, half) = ((top + self.h) / 2.0, ((self.h - top) / 2.0 - 2.0).max(1.0));
        // How loud the file is under each pixel.
        let overview = (!missing).then(|| peaks::get(&a.path)).flatten();
        let length = a.file_seconds().unwrap_or(f64::INFINITY);
        let amps: Vec<f32> = match &overview {
            Some(pk) => (0..w)
                .map(|x| {
                    let (s0, _) = a.seconds(self.beat(x as f64), tempo);
                    let (s1, _) = a.seconds(self.beat(x as f64 + 1.0), tempo);
                    if s1 <= 0.0 || s0 >= length {
                        0.0
                    } else {
                        pk.max(s0.max(0.0), s1)
                    }
                })
                .collect(),
            None => Vec::new(),
        };
        let px = |beat: f64| self.x(beat).clamp(0.0, w as f64) as usize;
        let (l0, l1) = (px(a.start), px(end));
        outline(&mut f.wave, &amps, 0, l0, mid, half);
        outline(&mut f.wave_loop, &amps, l0, l1, mid, half);
        outline(&mut f.wave, &amps, l1, w, mid, half);

        // Bar lines and numbers, sparser when zoomed out; beats when there
        // is room for them.
        let mut every = 1.0;
        while every * 4.0 * self.ppb < 44.0 {
            every *= 2.0;
        }
        let (first, last) = (self.beat(0.0), self.beat(self.w));
        let mut bar = (first / 4.0 / every).ceil() * every;
        while bar * 4.0 <= last {
            let x = self.x(bar * 4.0);
            let _ = write!(f.bar_lines, "M {x:.1} 0 V {:.1} ", self.h);
            f.labels.push((x, place(bar * 4.0).bars));
            bar += every;
        }
        if self.ppb >= 8.0 {
            let mut beat = first.ceil();
            while beat <= last {
                if beat.rem_euclid(4.0) != 0.0 {
                    let _ = write!(f.beat_lines, "M {:.1} {top} V {:.1} ", self.x(beat), self.h);
                }
                beat += 1.0;
            }
        }

        let file = a.file_beats().unwrap_or((first, last));
        let (f0, f1) = (self.x(file.0).max(0.0), self.x(file.1).min(self.w));
        f.file_x = f0;
        f.file_w = (f1 - f0).max(0.0);
        f.loop_x = self.x(a.start);
        f.loop_w = clip.beats * self.ppb;
        f.begin_x = self.x(a.begin());
        f
    }
}

/// A gain in dB, [`MIN_GAIN_DB`] for silence.
fn gain_db(gain: f32) -> f32 {
    if gain <= 0.0 {
        MIN_GAIN_DB
    } else {
        (20.0 * gain.log10()).max(MIN_GAIN_DB)
    }
}

/// A pitch as whole semitones and the cents left over (-50..=50).
fn pitch_parts(pitch: f32) -> (i32, i32) {
    let semis = pitch.round() as i32;
    (semis, ((pitch - semis as f32) * 100.0).round() as i32)
}

/// A place in the clip as Live writes it: bar 1 starts on beat 0.
fn place(beat: f64) -> Time {
    let sixteenths = (beat * 4.0).round() as i64;
    let bar = sixteenths.div_euclid(16);
    let rest = sixteenths.rem_euclid(16);
    Time {
        // No bar 0: the bar before bar 1 is -1.
        bars: (if bar >= 0 { bar + 1 } else { bar }).to_string(),
        beats: (rest / 4 + 1).to_string(),
        sixteenths: (rest % 4 + 1).to_string(),
    }
}

/// A length as Live writes it: bars, beats and sixteenths from 0.
fn span(beats: f64) -> Time {
    let sixteenths = (beats * 4.0).round().max(0.0) as i64;
    Time {
        bars: (sixteenths / 16).to_string(),
        beats: (sixteenths % 16 / 4).to_string(),
        sixteenths: (sixteenths % 4).to_string(),
    }
}

/// The waveform from pixel `x0` to `x1` as a closed outline, mirrored
/// about `mid`.
fn outline(out: &mut String, amps: &[f32], x0: usize, x1: usize, mid: f64, half: f64) {
    let x1 = x1.min(amps.len());
    if x0 >= x1 {
        return;
    }
    let y = |a: f32| (a as f64 * half).max(0.5);
    let _ = write!(out, "M {x0} {:.1} ", mid - y(amps[x0]));
    for (x, a) in amps.iter().enumerate().take(x1).skip(x0 + 1) {
        let _ = write!(out, "L {x} {:.1} ", mid - y(*a));
    }
    for x in (x0..x1).rev() {
        let _ = write!(out, "L {x} {:.1} ", mid + y(amps[x]));
    }
    out.push_str("Z ");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{Sound, Track, SCENES};
    use crate::engine::Studio;
    use std::sync::Arc;

    fn text(t: &Time) -> String {
        format!("{}.{}.{}", t.bars, t.beats, t.sixteenths)
    }

    #[test]
    fn places_and_lengths_read_as_lives() {
        assert_eq!(text(&place(0.0)), "1.1.1");
        assert_eq!(text(&place(5.25)), "2.2.2");
        assert_eq!(text(&place(-4.0)), "-1.1.1");
        assert_eq!(text(&place(-0.25)), "-1.4.4");
        assert_eq!(text(&span(16.0)), "4.0.0");
        assert_eq!(text(&span(6.5)), "1.2.2");
    }

    #[test]
    fn pitch_splits_into_semitones_and_cents() {
        assert_eq!(pitch_parts(0.0), (0, 0));
        assert_eq!(pitch_parts(-2.25), (-2, -25));
        assert_eq!(pitch_parts(6.5), (7, -50));
    }

    #[test]
    fn drags_snap_to_a_grid_that_fits_the_zoom() {
        let mut v = View {
            ppb: 40.0,
            ..View::default()
        };
        assert_eq!(v.grid(), 0.25);
        assert_eq!(v.snapped(1.1, false), 1.0);
        assert_eq!(v.snapped(1.1, true), 1.1);
        v.ppb = 4.0;
        assert_eq!(v.grid(), 4.0);
    }

    /// An audio track with an 8-second file, two beats to the second, in
    /// its first slot: the loop on beats 4 to 12.
    fn controls() -> Arc<Controls> {
        let mut clip = Clip::new("Take", 8.0, Vec::new());
        clip.audio = Some(AudioClip {
            path: "take.wav".into(),
            stream: None,
            data: Some(Arc::new(opendj_engine::track::Audio::from_frames(
                48_000,
                vec![[0.0; 2]; 8 * 48_000],
            ))),
            warp: vec![(0.0, 0.0), (16.0, 8.0)],
            start: 4.0,
            gain: 1.0,
            vinyl: false,
            pitch: 0.0,
            begin: None,
            once: false,
        });
        let mut slots = vec![None; SCENES];
        slots[0] = Some(clip);
        let tracks = vec![Track::new("Audio", Sound::Audio, slots)];
        let (_studio, remote) = Studio::new(&tracks, 48_000.0, 120.0);
        Arc::new(Controls::new(
            &tracks,
            &[0],
            remote.commands,
            remote.monitor.clone(),
        ))
    }

    #[test]
    fn the_brace_and_the_marker_drag_and_the_boxes_step() {
        let c = controls();
        let mut v = View::default();
        assert!(v.show(&c, 0, 0));
        assert!(!v.show(&c, 0, 1), "an empty slot");
        v.resized(832.0, 200.0);
        let f = v.frame(&c).expect("a first frame");
        assert!(v.frame(&c).is_none(), "nothing changed since");
        // The whole file shows: 16 beats over 800 px, 16 px in.
        assert_eq!((f.loop_x.round(), f.loop_w.round()), (216.0, 400.0));
        assert_eq!(text(&f.position), "2.1.1");
        assert_eq!(text(&f.length), "2.0.0");
        assert_eq!(f.tempo, "120.00");
        // The loop's end, two beats to the left.
        v.pointer(&c, Pointer::Pressed, 616.0, RULER + 2.0, false);
        v.pointer(&c, Pointer::Dragged, 516.0, RULER + 2.0, false);
        v.pointer(&c, Pointer::Released, 516.0, RULER + 2.0, false);
        let clip = c.clip(0, 0).unwrap();
        assert_eq!(clip.beats, 6.0);
        // The start marker, from the loop's start to beat 2.
        v.pointer(&c, Pointer::Pressed, 218.0, RULER + BRACE + 3.0, false);
        v.pointer(&c, Pointer::Dragged, 116.0, RULER + BRACE + 3.0, false);
        v.pointer(&c, Pointer::Released, 116.0, RULER + BRACE + 3.0, false);
        assert_eq!(c.clip(0, 0).unwrap().audio.unwrap().begin, Some(2.0));
        // The boxes: Position a beat later, three semitones up, loop off.
        v.step(&c, "position", 1, 1);
        v.set(&c, "pitch", 3.0);
        v.set(&c, "loop", 0.0);
        let f = v.frame(&c).expect("a frame after the edits");
        assert_eq!(text(&f.position), "2.2.1");
        assert_eq!(text(&f.start), "1.3.1");
        assert_eq!((f.semitones.as_str(), f.looped), ("+3 st", false));
    }
}

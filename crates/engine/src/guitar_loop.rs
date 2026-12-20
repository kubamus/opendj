//! The guitar's looper: two loops, A and B, on the guitar's LOOP page
//! (`[InstrumentN],loop_*`). It records the guitar after its rig (what the
//! deck hears from it) and plays the loops under it.
//!
//! Each loop is a stack of layers: the first recording, then one per
//! overdub, up to [`MAX_LAYERS`] (later overdubs go onto the last one).
//! UNDO hides the top layer and REDO shows it again; a new overdub after an
//! undo takes the place of the layers undone. Layers are cleared lazily,
//! a block at a time as they are first written again (see `stamps`), so
//! starting one costs nothing on the audio thread.
//!
//! One transport works on the loop picked (`loop_pick`, 0 A or 1 B):
//! `loop_tap` goes empty → armed → recording → playing → overdubbing →
//! playing…, `loop_stop` stops it (tap plays it again from the start) and
//! `loop_clear` empties it. A loop records `loop_length` bars at the tempo
//! followed, or (0, Free) until tapped again; it starts at once, on the
//! next bar line (after a bar of clicks with `loop_count_in`), or on the
//! first note heard (`loop_start` 0, 1, 2). After recording it plays, or
//! overdubs at once with `loop_after`. The first free loop with nothing to
//! follow sets the looper's tempo, its bars counted from where it starts.
//!
//! Each loop plays at its own speed (`loop_a_speed`, ½, 1 or 2),
//! backwards (`loop_a_reverse`) or over its first half only
//! (`loop_a_half`), at its own volume.
//!
//! `loop_capture` makes the last `loop_capture_bars` bars heard, up to the
//! last bar line, into the picked loop when it is empty: a ring keeps the
//! guitar going in all the time. Copies run a chunk per buffer.
//!
//! The memory (a ring and the layers, about [`MAX_SECONDS`] each) is made
//! off the audio thread by the app's handle when the LOOP page first opens
//! (see [`LoopMemory`]).

use opendj_control::{Behavior, ControlHandle, ControlRegistry};

use crate::controls::Edge;
use crate::groove::{Clock, Source, Span};

/// Loops: A and B.
pub const LOOPS: usize = 2;
/// Layers each loop keeps apart for undo.
pub const MAX_LAYERS: usize = 8;
/// The longest loop, and the ring, in seconds: 16 bars at 80 BPM.
pub const MAX_SECONDS: f64 = 48.0;
/// Bar lengths a loop can be recorded or captured at; 0 is free.
pub const LENGTHS: [u32; 6] = [0, 1, 2, 4, 8, 16];
pub const CAPTURE_LENGTHS: [u32; 4] = [1, 2, 4, 8];
/// Beats in a bar.
const BAR: f64 = 4.0;
/// Layers are cleared in blocks this long as they are written again.
const BLOCK: usize = 1024;
/// Frames copied per buffer by a capture or a bounce.
pub const COPY_CHUNK: usize = 32_768;
/// Frames after a first recording that are blended into its start, so the
/// loop goes round without a click (about 5 ms).
const SEAM: usize = 256;
/// The first note: a sample above this level (dBFS) starts the recording.
const FIRST_NOTE_DB: f32 = -40.0;
/// The click's length, in seconds, and its level.
const CLICK_SECONDS: f64 = 0.03;
const CLICK_LEVEL: f32 = 0.3;

/// What `loop_a_state` shows.
pub const EMPTY: u8 = 0;
pub const ARMED: u8 = 1;
pub const RECORDING: u8 = 2;
pub const PLAYING: u8 = 3;
pub const OVERDUBBING: u8 = 4;
pub const STOPPED: u8 = 5;
/// Copying a capture in; plays when done.
pub const CAPTURING: u8 = 6;

/// `loop_start`: when a recording starts.
pub const START_NOW: u8 = 0;
pub const START_BAR: u8 = 1;
pub const START_NOTE: u8 = 2;

fn db(v: f32) -> f32 {
    10f32.powf(v / 20.0)
}

/// The looper's buffers, made off the audio thread: zeroed by the system
/// as first touched, so short loops use little memory.
pub struct LoopMemory {
    ring: Vec<f32>,
    layers: [[Vec<f32>; MAX_LAYERS]; LOOPS],
    /// The generation each block of each layer was last written in: a
    /// block from an older one reads as silence.
    stamps: [[Vec<u32>; MAX_LAYERS]; LOOPS],
}

impl LoopMemory {
    pub fn new(rate: f64) -> Box<Self> {
        let n = (MAX_SECONDS * rate) as usize;
        let blocks = n.div_ceil(BLOCK);
        Box::new(Self {
            ring: vec![0.0; n],
            layers: std::array::from_fn(|_| std::array::from_fn(|_| vec![0.0; n])),
            stamps: std::array::from_fn(|_| std::array::from_fn(|_| vec![0; blocks])),
        })
    }

    fn capacity(&self) -> usize {
        self.ring.len()
    }
}

pub struct LoopControls {
    pub ready: ControlHandle,
    pub pick: ControlHandle,
    tap: ControlHandle,
    tap_edge: Edge,
    stop: ControlHandle,
    stop_edge: Edge,
    clear: ControlHandle,
    clear_edge: Edge,
    undo: ControlHandle,
    undo_edge: Edge,
    redo: ControlHandle,
    redo_edge: Edge,
    capture: ControlHandle,
    capture_edge: Edge,
    pub capture_bars: ControlHandle,
    pub length: ControlHandle,
    pub start: ControlHandle,
    pub after: ControlHandle,
    pub click: ControlHandle,
    pub count_in: ControlHandle,
    /// The looper's own tempo, used while nothing leads; shows the tempo
    /// followed otherwise.
    pub bpm: ControlHandle,
    pub following: ControlHandle,
    /// Where the bar is, 0 to 4 beats.
    pub beat: ControlHandle,
    /// Lit for a moment when a recording or capture didn't fit.
    pub refused: ControlHandle,
    /// Peaks of what goes in and of the loops, 0 to 1.
    pub input_vu: ControlHandle,
    pub loop_vu: ControlHandle,
    pub loops: [OneLoop; LOOPS],
}

/// One loop's controls: `loop_a_*` and `loop_b_*`.
pub struct OneLoop {
    pub state: ControlHandle,
    /// Layers heard, and layers undone that REDO brings back.
    pub layers: ControlHandle,
    pub undone: ControlHandle,
    /// Where it is, 0 to 1 of what plays.
    pub position: ControlHandle,
    /// Its length in bars at the tempo it was made at (0 while empty).
    pub bars: ControlHandle,
    pub speed: ControlHandle,
    pub reverse: ControlHandle,
    pub half: ControlHandle,
    pub volume: ControlHandle,
    clear: ControlHandle,
    clear_edge: Edge,
}

impl LoopControls {
    pub fn new(reg: &ControlRegistry, g: &str) -> Self {
        Self {
            ready: reg.indicator(g, "loop_ready", 1.0),
            pick: reg.create(g, "loop_pick", 0.0, 0.0, 1.0, Behavior::Free),
            tap: reg.push(g, "loop_tap"),
            tap_edge: Edge::default(),
            stop: reg.push(g, "loop_stop"),
            stop_edge: Edge::default(),
            clear: reg.push(g, "loop_clear"),
            clear_edge: Edge::default(),
            undo: reg.push(g, "loop_undo"),
            undo_edge: Edge::default(),
            redo: reg.push(g, "loop_redo"),
            redo_edge: Edge::default(),
            capture: reg.push(g, "loop_capture"),
            capture_edge: Edge::default(),
            capture_bars: reg.create(g, "loop_capture_bars", 4.0, 1.0, 8.0, Behavior::Free),
            length: reg.create(g, "loop_length", 0.0, 0.0, 16.0, Behavior::Free),
            start: reg.create(g, "loop_start", 1.0, 0.0, 2.0, Behavior::Free),
            after: reg.toggle(g, "loop_after"),
            click: reg.toggle(g, "loop_click"),
            count_in: reg.toggle(g, "loop_count_in"),
            bpm: reg.create(g, "loop_bpm", 120.0, 40.0, 240.0, Behavior::Free),
            following: reg.indicator(g, "loop_following", 1.0),
            beat: reg.indicator(g, "loop_beat", BAR),
            refused: reg.indicator(g, "loop_refused", 1.0),
            input_vu: reg.indicator(g, "loop_input_vu", 1.0),
            loop_vu: reg.indicator(g, "loop_vu", 1.0),
            loops: std::array::from_fn(|i| {
                let p = format!("loop_{}_", ["a", "b"][i]);
                let k = |s: &str| format!("{p}{s}");
                OneLoop {
                    state: reg.indicator(g, &k("state"), f64::from(CAPTURING)),
                    layers: reg.indicator(g, &k("layers"), MAX_LAYERS as f64),
                    undone: reg.indicator(g, &k("undone"), MAX_LAYERS as f64),
                    position: reg.indicator(g, &k("position"), 1.0),
                    bars: reg.indicator(g, &k("bars"), 64.0),
                    speed: reg.create(g, &k("speed"), 1.0, 0.5, 2.0, Behavior::Free),
                    reverse: reg.toggle(g, &k("reverse")),
                    half: reg.toggle(g, &k("half")),
                    volume: reg.create(g, &k("volume"), 1.0, 0.0, 1.0, Behavior::Linear),
                    clear: reg.push(g, &k("clear")),
                    clear_edge: Edge::default(),
                }
            }),
        }
    }
}

/// When an armed loop starts recording.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Arm {
    /// At this beat of the looper's clock.
    Beat(f64),
    /// On the first note heard.
    Note,
}

/// A copy running a chunk per buffer: from the ring into layer 0 (a
/// capture) or out of the layers (a bounce).
#[derive(Clone, Copy, Debug)]
struct Copy {
    /// Where in the ring (a capture) the loop's first frame is, and how far
    /// the copy has got.
    from: u64,
    done: usize,
    /// The ring time the capture ends at: the loop plays from there on.
    end: u64,
}

#[derive(Clone, Debug, Default)]
struct Loop {
    state: u8,
    /// Its length in frames (growing while a free loop records).
    len: usize,
    /// Frames to record (0: free, until tapped).
    target: usize,
    /// Its length in beats at the tempo it was made at (0 unknown).
    beats: f64,
    /// Where it plays, in frames from its start.
    pos: f64,
    /// Layers heard, and layers made (the ones above `count` undone).
    count: usize,
    made: usize,
    /// The layer being written, while recording or overdubbing.
    writing: Option<usize>,
    /// The frame last overdubbed, so a slow loop adds each frame once.
    last_write: Option<usize>,
    /// Each layer's generation (see `LoopMemory::stamps`).
    gens: [u32; MAX_LAYERS],
    arm: Option<Arm>,
    /// Frames still to blend into the start after the first recording.
    seam: usize,
    copy: Option<Copy>,
}

impl Loop {
    /// Keeps the layer overdubbed: it is heard from now on.
    fn commit(&mut self) {
        if let Some(w) = self.writing.take() {
            self.count = self.count.max(w + 1);
        }
    }

    fn is_empty(&self) -> bool {
        self.state == EMPTY || self.state == ARMED
    }
}

pub struct GuitarLooper {
    pub c: LoopControls,
    rate: f64,
    mem: Option<Box<LoopMemory>>,
    loops: [Loop; LOOPS],
    clock: Clock,
    span: Span,
    /// Frames into the ring since it started, and the ring time of the
    /// last bar line.
    t: u64,
    last_bar: Option<u64>,
    /// Frames of the click still to sound, its phase step.
    click_left: usize,
    click_step: f32,
    click_phase: f32,
    refused_for: usize,
    input_peak: f32,
    loop_peak: f32,
    /// Frames into this buffer.
    at: usize,
}

impl GuitarLooper {
    pub fn new(reg: &ControlRegistry, g: &str, rate: f64) -> Self {
        Self {
            c: LoopControls::new(reg, g),
            rate,
            mem: None,
            loops: Default::default(),
            clock: Clock::default(),
            span: Span {
                beat: 0.0,
                per_frame: 0.0,
                jump: None,
            },
            t: 0,
            last_bar: None,
            click_left: 0,
            click_step: 0.0,
            click_phase: 0.0,
            refused_for: 0,
            input_peak: 0.0,
            loop_peak: 0.0,
            at: 0,
        }
    }

    /// Takes the memory the app made (see `Guitar::enable_looper`).
    pub fn supply(&mut self, mem: Box<LoopMemory>) -> Option<Box<LoopMemory>> {
        self.c.ready.set_bool(true);
        self.mem.replace(mem)
    }

    pub fn ready(&self) -> bool {
        self.mem.is_some()
    }

    fn frames_for(&self, beats: f64, bpm: f64) -> usize {
        (beats * 60.0 / bpm.max(1.0) * self.rate).round() as usize
    }

    fn capacity(&self) -> usize {
        self.mem.as_ref().map_or(0, |m| m.capacity())
    }

    fn refuse(&mut self) {
        self.refused_for = (self.rate as usize).max(1);
        self.c.refused.set_bool(true);
    }

    fn picked(&self) -> usize {
        (self.c.pick.get().round().max(0.0) as usize).min(LOOPS - 1)
    }

    fn bars_setting(&self) -> u32 {
        let v = self.c.length.get();
        *LENGTHS
            .iter()
            .min_by(|a, b| {
                (f64::from(**a) - v)
                    .abs()
                    .total_cmp(&(f64::from(**b) - v).abs())
            })
            .unwrap_or(&0)
    }

    /// Starts a buffer of `frames`: reads the controls and moves the clock.
    /// Then [`GuitarLooper::run`] goes over the buffer's frames in order.
    pub fn begin(&mut self, frames: usize, source: Source) {
        self.at = 0;
        if self.mem.is_none() {
            return;
        }
        self.c.following.set_bool(source.beat.is_some());
        if source.beat.is_some() {
            self.c.bpm.set(source.bpm);
        }
        if !self.clock.running {
            self.clock.start(source);
        }
        let bpm = source.bpm;
        let picked = self.picked();
        if self.c.tap_edge.pressed(&self.c.tap) {
            self.tap(picked, bpm);
        }
        if self.c.stop_edge.pressed(&self.c.stop) {
            self.stop(picked);
        }
        if self.c.clear_edge.pressed(&self.c.clear) {
            self.loops[picked] = Loop::default();
        }
        for i in 0..LOOPS {
            let l = &mut self.c.loops[i];
            if l.clear_edge.pressed(&l.clear) {
                self.loops[i] = Loop::default();
            }
        }
        if self.c.undo_edge.pressed(&self.c.undo) {
            self.undo(picked);
        }
        if self.c.redo_edge.pressed(&self.c.redo) {
            let l = &mut self.loops[picked];
            if l.writing.is_none() && l.count < l.made {
                l.count += 1;
            }
        }
        if self.c.capture_edge.pressed(&self.c.capture) {
            self.capture(picked, bpm);
        }
        if self.refused_for > 0 {
            self.refused_for = self.refused_for.saturating_sub(frames);
            if self.refused_for == 0 {
                self.c.refused.set_bool(false);
            }
        }
        self.span = self.clock.advance(frames, self.rate, source);
        self.c.beat.set(self.span.beat.rem_euclid(BAR));
        self.copy_chunks();
    }

    fn tap(&mut self, k: usize, bpm: f64) {
        let after = self.c.after.get_bool();
        let start = self.c.start.get().round() as u8;
        let count_in = self.c.count_in.get_bool();
        let bars = self.bars_setting();
        let cap = self.capacity();
        let fits = bars == 0 || self.frames_for(f64::from(bars) * BAR, bpm) + SEAM < cap;
        let next_bar = (self.clock.beat / BAR).ceil() * BAR;
        let l = &mut self.loops[k];
        match l.state {
            EMPTY => {
                if !fits {
                    self.refuse();
                    return;
                }
                *l = Loop::default();
                l.state = ARMED;
                l.arm = Some(match start {
                    START_NOTE => Arm::Note,
                    START_BAR => Arm::Beat(next_bar + if count_in { BAR } else { 0.0 }),
                    _ if count_in => Arm::Beat(next_bar + BAR),
                    _ => Arm::Beat(f64::NEG_INFINITY),
                });
                if bars > 0 {
                    l.target =
                        (f64::from(bars) * BAR * 60.0 / bpm.max(1.0) * self.rate).round() as usize;
                    l.beats = f64::from(bars) * BAR;
                }
            }
            ARMED => *l = Loop::default(),
            RECORDING => self.finish(k, bpm, after),
            PLAYING => self.overdub(k),
            OVERDUBBING => {
                l.commit();
                l.state = PLAYING;
            }
            STOPPED => {
                l.state = PLAYING;
                l.pos = 0.0;
            }
            _ => {}
        }
    }

    fn stop(&mut self, k: usize) {
        let bpm = self.c.bpm.get();
        let l = &mut self.loops[k];
        match l.state {
            ARMED => *l = Loop::default(),
            RECORDING => {
                self.finish(k, bpm, false);
                self.loops[k].state = STOPPED;
            }
            PLAYING | OVERDUBBING => {
                l.commit();
                l.state = STOPPED;
                l.pos = 0.0;
            }
            _ => {}
        }
    }

    fn undo(&mut self, k: usize) {
        let l = &mut self.loops[k];
        if l.state == OVERDUBBING {
            // Throws away the layer being overdubbed (when it is a new
            // one); the loop plays on.
            if let Some(w) = l.writing.take() {
                if w == l.count {
                    l.gens[w] = l.gens[w].wrapping_add(1);
                }
            }
            l.state = PLAYING;
        } else if l.count > 1 && l.writing.is_none() {
            l.count -= 1;
        }
    }

    /// Ends a recording: the loop plays (or overdubs, `after`) from its
    /// start.
    fn finish(&mut self, k: usize, bpm: f64, after: bool) {
        let following = self.c.following.get_bool();
        let others_empty = self
            .loops
            .iter()
            .enumerate()
            .all(|(i, l)| i == k || l.is_empty());
        let rate = self.rate;
        let l = &mut self.loops[k];
        l.writing = None;
        l.count = 1;
        l.made = 1;
        l.pos = 0.0;
        l.seam = SEAM.min(l.len / 2);
        if l.len == 0 {
            *l = Loop::default();
            return;
        }
        if l.beats == 0.0 {
            let seconds = l.len as f64 / rate;
            if !following && others_empty {
                // The first free loop sets the tempo: the bar count that
                // puts it nearest 120 BPM, its first bar from now.
                let bars = [1.0, 2.0, 4.0, 8.0, 16.0]
                    .into_iter()
                    .min_by(|a, b| {
                        let at = |n: f64| ((n * BAR * 60.0 / seconds) - 120.0).abs();
                        at(*a).total_cmp(&at(*b))
                    })
                    .unwrap_or(1.0);
                let tempo = (bars * BAR * 60.0 / seconds).clamp(40.0, 240.0);
                l.beats = bars * BAR;
                self.c.bpm.set(tempo);
                self.clock.start(Source {
                    bpm: tempo,
                    beat: None,
                });
            } else {
                l.beats = seconds * bpm / 60.0;
            }
        }
        let l = &mut self.loops[k];
        l.state = PLAYING;
        if after {
            self.overdub(k);
        }
    }

    fn overdub(&mut self, k: usize) {
        let l = &mut self.loops[k];
        if l.count == 0 {
            return;
        }
        let w = if l.count < MAX_LAYERS {
            // A new layer, over any undone.
            let w = l.count;
            l.gens[w] = l.gens[w].wrapping_add(1);
            l.made = w + 1;
            w
        } else {
            MAX_LAYERS - 1
        };
        l.writing = Some(w);
        l.last_write = None;
        l.state = OVERDUBBING;
    }

    /// Makes the last bars heard into loop `k`, when it is empty.
    fn capture(&mut self, k: usize, bpm: f64) {
        let bars = self.c.capture_bars.get();
        let bars = *CAPTURE_LENGTHS
            .iter()
            .min_by(|a, b| {
                (f64::from(**a) - bars)
                    .abs()
                    .total_cmp(&(f64::from(**b) - bars).abs())
            })
            .unwrap_or(&4);
        let len = self.frames_for(f64::from(bars) * BAR, bpm);
        // Up to the last bar line, when it was less than a bar ago.
        let end = self
            .last_bar
            .filter(|&b| self.t - b < self.frames_for(BAR, bpm) as u64)
            .unwrap_or(self.t);
        let cap = self.capacity() as u64;
        if !self.loops[k].is_empty()
            || len == 0
            || len as u64 + COPY_CHUNK as u64 * 2 >= cap
            || (end as usize) < len
        {
            self.refuse();
            return;
        }
        let l = &mut self.loops[k];
        *l = Loop::default();
        l.len = len;
        l.beats = f64::from(bars) * BAR;
        l.gens[0] = l.gens[0].wrapping_add(1);
        l.state = CAPTURING;
        l.copy = Some(Copy {
            from: end - len as u64,
            done: 0,
            end,
        });
    }

    /// Moves running copies on by a chunk.
    fn copy_chunks(&mut self) {
        let Some(mem) = self.mem.as_mut() else {
            return;
        };
        let cap = mem.ring.len() as u64;
        for (k, l) in self.loops.iter_mut().enumerate() {
            let Some(mut c) = l.copy else { continue };
            let n = COPY_CHUNK.min(l.len - c.done);
            let gen = l.gens[0];
            for i in c.done..c.done + n {
                let v = mem.ring[((c.from + i as u64) % cap) as usize];
                put(
                    &mut mem.layers[k][0],
                    &mut mem.stamps[k][0],
                    gen,
                    i,
                    v,
                    false,
                );
            }
            c.done += n;
            if c.done >= l.len {
                l.copy = None;
                l.count = 1;
                l.made = 1;
                l.state = PLAYING;
                l.pos = ((self.t - c.end) % l.len as u64) as f64;
            } else {
                l.copy = Some(c);
            }
        }
    }

    /// Goes over the next frames of the buffer: `dry` is the guitar after
    /// its rig, recorded and kept in the ring; the loops (and the click)
    /// are added to `out`.
    pub fn run(&mut self, dry: &[f32], out: &mut [f32]) {
        // Out while the frames run, so a recording can finish mid-way.
        let Some(mut boxed) = self.mem.take() else {
            return;
        };
        let mem: &mut LoopMemory = &mut boxed;
        let cap = mem.ring.len();
        let rate = self.rate;
        let first_note = db(FIRST_NOTE_DB);
        let click_on = self.c.click.get_bool();
        let volumes: [f32; LOOPS] =
            std::array::from_fn(|i| self.c.loops[i].volume.get().clamp(0.0, 1.0) as f32);
        let plays: [(f64, bool, bool); LOOPS] = std::array::from_fn(|i| {
            let o = &self.c.loops[i];
            let s = o.speed.get();
            let s = if s < 0.75 {
                0.5
            } else if s > 1.5 {
                2.0
            } else {
                1.0
            };
            (s, o.reverse.get_bool(), o.half.get_bool())
        });
        let n = dry.len();
        for f in 0..n {
            let x = dry[f];
            self.input_peak = self.input_peak.max(x.abs());
            mem.ring[(self.t % cap as u64) as usize] = x;
            // The bar lines and beats, for the click and the armed loops.
            let b0 = self.span.beat_at(self.at + f);
            let b1 = self.span.beat_at(self.at + f + 1);
            let crossed = b1.floor() > b0.floor();
            if (b1 / BAR).floor() > (b0 / BAR).floor() {
                self.last_bar = Some(self.t + 1);
            }
            let counting = self
                .loops
                .iter()
                .any(|l| matches!(l.arm, Some(Arm::Beat(_))));
            if crossed && (click_on || counting) {
                let down = (b1 / BAR).floor() > (b0 / BAR).floor();
                self.click_left = (CLICK_SECONDS * rate) as usize;
                self.click_step =
                    std::f32::consts::TAU * if down { 1500.0 } else { 1000.0 } / rate as f32;
                self.click_phase = 0.0;
            }
            let mut sum = 0.0f32;
            for (k, l) in self.loops.iter_mut().enumerate() {
                // Armed: waits for its beat or its first note.
                if l.state == ARMED {
                    let go = match l.arm {
                        Some(Arm::Beat(at)) => b1 > at - 1e-9,
                        Some(Arm::Note) => x.abs() >= first_note,
                        None => true,
                    };
                    if go {
                        l.arm = None;
                        l.state = RECORDING;
                        l.gens[0] = l.gens[0].wrapping_add(1);
                        l.writing = Some(0);
                        l.len = 0;
                    }
                }
                match l.state {
                    RECORDING => {
                        let gen = l.gens[0];
                        put(
                            &mut mem.layers[k][0],
                            &mut mem.stamps[k][0],
                            gen,
                            l.len,
                            x,
                            false,
                        );
                        l.len += 1;
                        let full = l.len + SEAM >= cap;
                        if (l.target > 0 && l.len >= l.target) || full {
                            // Finishing needs `self`: done after the frame.
                            l.state = u8::MAX;
                        }
                    }
                    PLAYING | OVERDUBBING if l.len > 0 => {
                        let (speed, reverse, half) = plays[k];
                        let end = if half { (l.len / 2).max(1) } else { l.len };
                        if l.pos >= end as f64 {
                            l.pos = l.pos.rem_euclid(end as f64);
                        }
                        let i0 = l.pos as usize;
                        let frac = (l.pos - i0 as f64) as f32;
                        let i1 = if i0 + 1 >= end { 0 } else { i0 + 1 };
                        let a = read(mem, k, l, i0);
                        let b = read(mem, k, l, i1);
                        let v = a + (b - a) * frac;
                        sum += v * volumes[k];
                        if let Some(w) = l.writing {
                            if l.last_write != Some(i0) {
                                let gen = l.gens[w];
                                put(
                                    &mut mem.layers[k][w],
                                    &mut mem.stamps[k][w],
                                    gen,
                                    i0,
                                    x,
                                    true,
                                );
                                l.last_write = Some(i0);
                            }
                        }
                        // The seam: the first frames after a first
                        // recording blend into its start.
                        if l.seam > 0 && l.count == 1 {
                            let s = SEAM - l.seam;
                            let w = s as f32 / SEAM as f32;
                            let gen = l.gens[0];
                            let old = read_layer(mem, k, 0, gen, s);
                            put(
                                &mut mem.layers[k][0],
                                &mut mem.stamps[k][0],
                                gen,
                                s,
                                old * w + x * (1.0 - w),
                                false,
                            );
                            l.seam -= 1;
                        }
                        let step = speed * if reverse { -1.0 } else { 1.0 };
                        l.pos = (l.pos + step).rem_euclid(end as f64);
                    }
                    _ => {}
                }
            }
            if self.click_left > 0 {
                let v = CLICK_LEVEL
                    * self.click_phase.sin()
                    * (self.click_left as f32 / (CLICK_SECONDS * rate) as f32);
                self.click_phase += self.click_step;
                self.click_left -= 1;
                sum += v;
            }
            self.loop_peak = self.loop_peak.max(sum.abs());
            out[f] += sum;
            self.t += 1;
            // Recordings that just filled up.
            for k in 0..LOOPS {
                if self.loops[k].state == u8::MAX {
                    self.loops[k].state = RECORDING;
                    let (bpm, after) = (self.c.bpm.get(), self.c.after.get_bool());
                    self.finish(k, bpm, after);
                }
            }
        }
        self.at += n;
        self.mem = Some(boxed);
    }

    /// Ends a buffer: shows where the loops are.
    pub fn end(&mut self) {
        if self.mem.is_none() {
            return;
        }
        self.c.input_vu.set(f64::from(self.input_peak.min(1.0)));
        self.c.loop_vu.set(f64::from(self.loop_peak.min(1.0)));
        self.input_peak *= 0.7;
        self.loop_peak *= 0.7;
        let bpm = self.c.bpm.get();
        for (l, c) in self.loops.iter().zip(&self.c.loops) {
            c.state.set(f64::from(l.state));
            c.layers
                .set((l.count + usize::from(l.writing.is_some_and(|w| w == l.count))) as f64);
            c.undone.set((l.made.saturating_sub(l.count)) as f64);
            let bars = if l.beats > 0.0 {
                l.beats / BAR
            } else {
                l.len as f64 / self.rate * bpm / 60.0 / BAR
            };
            c.bars.set(if l.state == EMPTY { 0.0 } else { bars });
            let end = if c.half.get_bool() { l.len / 2 } else { l.len }.max(1);
            c.position.set(match l.state {
                PLAYING | OVERDUBBING => (l.pos / end as f64).clamp(0.0, 1.0),
                RECORDING => 1.0,
                _ => 0.0,
            });
        }
    }

    /// Loop `k`'s frame `i` as heard (its layers summed).
    pub fn frame(&self, k: usize, i: usize) -> f32 {
        match (self.mem.as_ref(), self.loops.get(k)) {
            (Some(mem), Some(l)) if l.count > 0 && i < l.len => read(mem, k, l, i),
            _ => 0.0,
        }
    }

    /// The loop `k` as heard (its layers summed), or None while it has
    /// none.
    #[cfg(test)]
    pub fn bounce(&self, k: usize) -> Option<Vec<f32>> {
        let mem = self.mem.as_ref()?;
        let l = self.loops.get(k)?;
        if l.count == 0 || l.len == 0 {
            return None;
        }
        Some((0..l.len).map(|i| read(mem, k, l, i)).collect())
    }

    /// Loop `k`'s length in frames and in beats (for a bounce's file name).
    pub fn length_of(&self, k: usize) -> (usize, f64) {
        self.loops
            .get(k)
            .filter(|l| l.count > 0)
            .map_or((0, 0.0), |l| (l.len, l.beats))
    }
}

/// Writes (or adds) `v` at frame `i` of a layer, clearing its block first
/// when it was last written in an older generation.
fn put(layer: &mut [f32], stamps: &mut [u32], gen: u32, i: usize, v: f32, add: bool) {
    if i >= layer.len() {
        return;
    }
    let b = i / BLOCK;
    if stamps[b] != gen {
        let end = ((b + 1) * BLOCK).min(layer.len());
        layer[b * BLOCK..end].fill(0.0);
        stamps[b] = gen;
    }
    if add {
        layer[i] += v;
    } else {
        layer[i] = v;
    }
}

fn read_layer(mem: &LoopMemory, k: usize, w: usize, gen: u32, i: usize) -> f32 {
    let layer = &mem.layers[k][w];
    if i < layer.len() && mem.stamps[k][w][i / BLOCK] == gen {
        layer[i]
    } else {
        0.0
    }
}

/// Loop `l`'s layers heard, summed at frame `i` (the one being written
/// included, so an overdub's earlier passes play).
fn read(mem: &LoopMemory, k: usize, l: &Loop, i: usize) -> f32 {
    let top = l.writing.map_or(l.count, |w| l.count.max(w + 1));
    (0..top).map(|w| read_layer(mem, k, w, l.gens[w], i)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    const RATE: f64 = 8_000.0;
    const G: &str = "[Instrument1]";

    fn looper() -> (Arc<ControlRegistry>, GuitarLooper) {
        let reg = Arc::new(ControlRegistry::default());
        let mut l = GuitarLooper::new(&reg, G, RATE);
        l.supply(LoopMemory::new(RATE));
        (reg, l)
    }

    fn own(bpm: f64) -> Source {
        Source { bpm, beat: None }
    }

    /// Runs `frames` of `input` (a function of the frame) through the
    /// looper; returns what it added.
    fn play(
        l: &mut GuitarLooper,
        source: Source,
        frames: usize,
        input: impl Fn(usize) -> f32,
    ) -> Vec<f32> {
        let mut out = Vec::new();
        let mut done = 0;
        while done < frames {
            let n = 256.min(frames - done);
            l.begin(n, source);
            let dry: Vec<f32> = (done..done + n).map(&input).collect();
            let mut o = vec![0.0; n];
            l.run(&dry, &mut o);
            l.end();
            out.extend(o);
            done += n;
        }
        out
    }

    fn press(reg: &ControlRegistry, key: &str) {
        let c = reg.get(G, key).unwrap();
        c.set(1.0);
        c.set(0.0);
    }

    fn get(reg: &ControlRegistry, key: &str) -> f64 {
        reg.get(G, key).unwrap().get()
    }

    #[test]
    fn a_free_loop_records_until_tapped_then_plays_it_back() {
        let (reg, mut l) = looper();
        reg.get(G, "loop_start").unwrap().set(f64::from(START_NOW));
        press(&reg, "loop_tap");
        play(&mut l, own(120.0), 4000, |i| i as f32 / 10_000.0);
        assert_eq!(get(&reg, "loop_a_state"), f64::from(RECORDING));
        press(&reg, "loop_tap");
        let out = play(&mut l, own(120.0), 4000, |_| 0.0);
        assert_eq!(get(&reg, "loop_a_state"), f64::from(PLAYING));
        assert_eq!(get(&reg, "loop_a_layers"), 1.0);
        // Played back: the ramp comes round again.
        let k = 1000;
        assert!((out[k] - k as f32 / 10_000.0).abs() < 1e-3, "{}", out[k]);
        // Nothing led, so the loop set the tempo: half a second is one
        // bar at 480 BPM, held to the fastest, 240.
        assert_eq!(get(&reg, "loop_bpm"), 240.0);
    }

    #[test]
    fn a_bar_loop_starts_on_the_next_bar_and_records_its_length() {
        let (reg, mut l) = looper();
        reg.get(G, "loop_length").unwrap().set(1.0);
        // 120 BPM: a beat is 4000 frames at 8 kHz, a bar 16 000.
        play(&mut l, own(120.0), 2000, |_| 0.0);
        press(&reg, "loop_tap");
        play(&mut l, own(120.0), 10_000, |_| 0.5);
        assert_eq!(get(&reg, "loop_a_state"), f64::from(ARMED));
        play(&mut l, own(120.0), 4000 + 16_000, |_| 0.5);
        assert_eq!(get(&reg, "loop_a_state"), f64::from(PLAYING));
        assert!((get(&reg, "loop_a_bars") - 1.0).abs() < 1e-9);
        assert_eq!(l.length_of(0).0, 16_000);
    }

    #[test]
    fn overdubs_stack_and_undo_and_redo_take_them_off_and_back() {
        let (reg, mut l) = looper();
        reg.get(G, "loop_start").unwrap().set(f64::from(START_NOW));
        reg.get(G, "loop_length").unwrap().set(1.0);
        press(&reg, "loop_tap");
        play(&mut l, own(120.0), 16_000, |_| 0.25);
        assert_eq!(get(&reg, "loop_a_state"), f64::from(PLAYING));
        // Overdub one full pass of 0.25 more.
        press(&reg, "loop_tap");
        play(&mut l, own(120.0), 16_000, |_| 0.25);
        press(&reg, "loop_tap");
        let out = play(&mut l, own(120.0), 16_000, |_| 0.0);
        assert_eq!(get(&reg, "loop_a_layers"), 2.0);
        assert!((out[8000] - 0.5).abs() < 1e-3, "{}", out[8000]);
        press(&reg, "loop_undo");
        let out = play(&mut l, own(120.0), 16_000, |_| 0.0);
        assert_eq!(get(&reg, "loop_a_layers"), 1.0);
        assert_eq!(get(&reg, "loop_a_undone"), 1.0);
        assert!((out[8000] - 0.25).abs() < 1e-3);
        press(&reg, "loop_redo");
        let out = play(&mut l, own(120.0), 16_000, |_| 0.0);
        assert!((out[8000] - 0.5).abs() < 1e-3);
        // An overdub after an undo replaces the layer undone.
        press(&reg, "loop_undo");
        play(&mut l, own(120.0), 16_000, |_| 0.0);
        press(&reg, "loop_tap");
        play(&mut l, own(120.0), 16_000, |_| 0.1);
        press(&reg, "loop_tap");
        let out = play(&mut l, own(120.0), 16_000, |_| 0.0);
        assert!((out[8000] - 0.35).abs() < 1e-3, "{}", out[8000]);
        assert_eq!(get(&reg, "loop_a_undone"), 0.0);
    }

    #[test]
    fn speed_reverse_and_half_change_how_the_loop_plays() {
        let (reg, mut l) = looper();
        reg.get(G, "loop_start").unwrap().set(f64::from(START_NOW));
        reg.get(G, "loop_length").unwrap().set(1.0);
        press(&reg, "loop_tap");
        // A ramp over the bar.
        play(&mut l, own(120.0), 16_000, |i| {
            (i % 16_000) as f32 / 16_000.0
        });
        // The loop now plays from its start: at double speed, a quarter
        // bar in it is halfway.
        reg.get(G, "loop_a_speed").unwrap().set(2.0);
        let out = play(&mut l, own(120.0), 4000, |_| 0.0);
        assert!((out[3999] - 0.5).abs() < 0.01, "{}", out[3999]);
        reg.get(G, "loop_a_speed").unwrap().set(1.0);
        reg.get(G, "loop_a_reverse").unwrap().set(1.0);
        let out = play(&mut l, own(120.0), 2000, |_| 0.0);
        assert!(out[1999] < out[0], "{} {}", out[0], out[1999]);
        reg.get(G, "loop_a_reverse").unwrap().set(0.0);
        reg.get(G, "loop_a_half").unwrap().set(1.0);
        let out = play(&mut l, own(120.0), 16_000, |_| 0.0);
        assert!(out.iter().all(|&v| v < 0.51));
    }

    #[test]
    fn b_records_on_its_own_and_both_play() {
        let (reg, mut l) = looper();
        reg.get(G, "loop_start").unwrap().set(f64::from(START_NOW));
        reg.get(G, "loop_length").unwrap().set(1.0);
        press(&reg, "loop_tap");
        play(&mut l, own(120.0), 16_000, |_| 0.25);
        reg.get(G, "loop_pick").unwrap().set(1.0);
        press(&reg, "loop_tap");
        play(&mut l, own(120.0), 16_000, |_| 0.125);
        let out = play(&mut l, own(120.0), 16_000, |_| 0.0);
        assert_eq!(get(&reg, "loop_b_state"), f64::from(PLAYING));
        assert!((out[8000] - 0.375).abs() < 1e-3, "{}", out[8000]);
        // Stop B: A plays on.
        press(&reg, "loop_stop");
        let out = play(&mut l, own(120.0), 16_000, |_| 0.0);
        assert!((out[8000] - 0.25).abs() < 1e-3);
        assert_eq!(get(&reg, "loop_b_state"), f64::from(STOPPED));
    }

    #[test]
    fn the_first_note_starts_the_recording() {
        let (reg, mut l) = looper();
        reg.get(G, "loop_start").unwrap().set(f64::from(START_NOTE));
        reg.get(G, "loop_length").unwrap().set(1.0);
        press(&reg, "loop_tap");
        play(&mut l, own(120.0), 5000, |_| 0.001);
        assert_eq!(get(&reg, "loop_a_state"), f64::from(ARMED));
        play(&mut l, own(120.0), 100, |_| 0.2);
        assert_eq!(get(&reg, "loop_a_state"), f64::from(RECORDING));
    }

    #[test]
    fn capture_makes_the_last_bars_a_loop() {
        let (reg, mut l) = looper();
        reg.get(G, "loop_capture_bars").unwrap().set(1.0);
        play(&mut l, own(120.0), 40_000, |i| {
            if i < 32_000 {
                0.0
            } else {
                0.3
            }
        });
        press(&reg, "loop_capture");
        play(&mut l, own(120.0), 256, |_| 0.0);
        assert_eq!(get(&reg, "loop_a_state"), f64::from(PLAYING));
        assert_eq!(l.length_of(0).0, 16_000);
        // The bar from 16 000 to 32 000 was silent; the last bar line was
        // at 32 000, so the capture is that silent bar.
        let b = l.bounce(0).unwrap();
        assert!(b.iter().all(|v| v.abs() < 1e-6));
        // A second capture into a full loop is refused.
        press(&reg, "loop_capture");
        play(&mut l, own(120.0), 256, |_| 0.0);
        assert_eq!(get(&reg, "loop_refused"), 1.0);
    }

    #[test]
    fn a_count_in_clicks_a_bar_before_recording() {
        let (reg, mut l) = looper();
        reg.get(G, "loop_count_in").unwrap().set(1.0);
        reg.get(G, "loop_length").unwrap().set(1.0);
        play(&mut l, own(120.0), 100, |_| 0.0);
        press(&reg, "loop_tap");
        // Next bar at 16 000 frames, then a bar of count-in.
        let out = play(&mut l, own(120.0), 30_000, |_| 0.0);
        assert_eq!(get(&reg, "loop_a_state"), f64::from(ARMED));
        assert!(out[16_010].abs() > 0.0);
        play(&mut l, own(120.0), 3000, |_| 0.0);
        assert_eq!(get(&reg, "loop_a_state"), f64::from(RECORDING));
    }
}

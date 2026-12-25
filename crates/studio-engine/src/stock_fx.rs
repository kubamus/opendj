//! More of Live's stock effects. Chorus-Ensemble, Phaser-Flanger and
//! Redux run openDJ's own deck effects (Chorus, Phaser, Flanger,
//! Bitcrusher, see [`SoloEffect`]); Auto Pan and Beat Repeat are the
//! studio's own, following the song's tempo and beat.

use opendj_engine::{
    parameter_defaults, parameter_names, SoloEffect, AVAILABLE_EFFECTS, MAX_PARAMETERS,
};

use crate::devices::{Param, Unit};
use crate::fx;

/// Which openDJ effect a wrapped device runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Wrap {
    /// Chorus-Ensemble: openDJ's Chorus.
    Chorus,
    /// Phaser-Flanger: openDJ's Phaser, or its Flanger.
    PhaserFlanger,
    /// Redux: openDJ's Bitcrusher.
    Redux,
}

const MODES: &[&str] = &["Phaser", "Flanger"];

/// The `loaded_effect` number of openDJ's effect called `name`.
fn loaded(name: &str) -> usize {
    AVAILABLE_EFFECTS
        .iter()
        .position(|n| *n == name)
        .map_or(0, |i| i + 1)
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WrapSettings {
    pub kind: Wrap,
    /// Phaser-Flanger: the Flanger rather than the Phaser.
    #[serde(default)]
    pub flanger: bool,
    /// The effect's knobs as openDJ holds them, 0..1.
    pub params: [f32; MAX_PARAMETERS],
    /// 0..1.
    pub dry_wet: f32,
}

impl WrapSettings {
    pub fn new(kind: Wrap) -> WrapSettings {
        let mut s = WrapSettings {
            kind,
            flanger: false,
            params: [0.0; MAX_PARAMETERS],
            dry_wet: 1.0,
        };
        s.defaults();
        s
    }

    /// openDJ's effect number it runs.
    pub fn effect(&self) -> usize {
        loaded(match self.kind {
            Wrap::Chorus => "Chorus",
            Wrap::PhaserFlanger if self.flanger => "Flanger",
            Wrap::PhaserFlanger => "Phaser",
            Wrap::Redux => "Bitcrusher",
        })
    }

    /// The effect's knobs as they start.
    fn defaults(&mut self) {
        let d = parameter_defaults(self.effect() as f64);
        for (k, p) in self.params.iter_mut().enumerate() {
            *p = d.get(k).copied().unwrap_or(0.0) as f32;
        }
    }

    /// Settings before the effect's knobs (Phaser-Flanger's Mode).
    fn lead(&self) -> usize {
        (self.kind == Wrap::PhaserFlanger) as usize
    }

    fn knobs(&self) -> usize {
        parameter_names(self.effect() as f64).len()
    }

    pub fn summary(&self) -> String {
        let what = match self.kind {
            Wrap::PhaserFlanger => MODES[self.flanger as usize],
            Wrap::Chorus => "Chorus",
            Wrap::Redux => "Bit crush",
        };
        format!("{what} · {:.0} % wet", self.dry_wet * 100.0)
    }

    pub fn params(&self) -> Vec<Param> {
        let mut out = Vec::with_capacity(2 + MAX_PARAMETERS);
        if self.kind == Wrap::PhaserFlanger {
            out.push(Param::choice("Mode", self.flanger as usize, MODES));
        }
        let names = parameter_names(self.effect() as f64);
        for (name, v) in names.iter().zip(self.params) {
            out.push(Param::knob(*name, v, 0.0, 1.0, Unit::Percent));
        }
        out.push(Param::knob(
            "Dry/Wet",
            self.dry_wet,
            0.0,
            1.0,
            Unit::Percent,
        ));
        out
    }

    /// Never allocates, so the audio thread runs it too.
    pub fn set(&mut self, i: usize, v: f32) {
        let lead = self.lead();
        if lead == 1 && i == 0 {
            let flanger = v >= 0.5;
            if flanger != self.flanger {
                self.flanger = flanger;
                self.defaults();
            }
        } else if i >= lead && i - lead < self.knobs() {
            self.params[i - lead] = v.clamp(0.0, 1.0);
        } else if i == lead + self.knobs() {
            self.dry_wet = v.clamp(0.0, 1.0);
        }
    }
}

/// A wrapped device as the audio thread runs it.
pub struct Wrapped {
    s: WrapSettings,
    fx: SoloEffect,
}

impl Wrapped {
    pub fn new(s: &WrapSettings, rate: f64) -> Wrapped {
        Wrapped {
            s: s.clone(),
            fx: SoloEffect::new(rate),
        }
    }

    pub fn set(&mut self, i: usize, v: f32) {
        self.s.set(i, v);
    }

    pub fn process(&mut self, buf: &mut [[f32; 2]], tempo: f64) {
        self.fx
            .prepare(self.s.effect(), true, &self.s.params, 60.0 / tempo.max(1.0));
        let wet = self.s.dry_wet;
        for f in buf.iter_mut() {
            let y = self.fx.process(*f);
            for c in 0..2 {
                f[c] += (y[c] - f[c]) * wet;
            }
        }
    }
}

/// Where the song is, sample by sample, from the beat the engine gives
/// each block. Stopped, it stays put.
#[derive(Default)]
struct Clock {
    beat: f64,
    /// The last block's starting beat: no change means stopped.
    last: Option<f64>,
    moving: bool,
}

impl Clock {
    fn at(&mut self, beat: f64) {
        self.moving = self.last.is_some_and(|l| (beat - l).abs() > 1e-9);
        self.last = Some(beat);
        self.beat = beat;
    }

    /// Beats one frame lasts.
    fn step(&self, tempo: f64, rate: f64) -> f64 {
        if self.moving {
            tempo.max(1.0) / 60.0 / rate
        } else {
            0.0
        }
    }
}

const SHAPES: &[&str] = &["Sine", "Triangle", "Square"];

/// Live's Auto Pan: an LFO turns each side down in turn (or both
/// together, a tremolo, at 0° phase).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AutoPanSettings {
    /// 0..1.
    pub amount: f32,
    pub sync: bool,
    pub rate_hz: f32,
    /// Synced: one cycle in beats.
    pub beats: f64,
    /// The right side's lead over the left, degrees.
    pub phase: f32,
    /// Where in the cycle it starts, degrees.
    pub offset: f32,
    /// 0 sine, 1 triangle, 2 square.
    pub shape: u8,
}

impl Default for AutoPanSettings {
    fn default() -> Self {
        AutoPanSettings {
            amount: 0.5,
            sync: false,
            rate_hz: 1.0,
            beats: 1.0,
            phase: 180.0,
            offset: 0.0,
            shape: 0,
        }
    }
}

impl AutoPanSettings {
    pub fn summary(&self) -> String {
        let rate = if self.sync {
            fx::NOTE_NAMES[fx::nearest_note(self.beats)].to_string()
        } else {
            format!("{:.2} Hz", self.rate_hz)
        };
        format!("{:.0} % · {rate}", self.amount * 100.0)
    }

    pub fn params(&self) -> Vec<Param> {
        vec![
            Param::knob("Amount", self.amount, 0.0, 1.0, Unit::Percent),
            Param::toggle("Sync", self.sync),
            Param::knob("Rate", self.rate_hz, 0.01, 40.0, Unit::Hz).log(),
            Param::notes("Beats", self.beats),
            Param::knob("Phase", self.phase, 0.0, 360.0, Unit::Count),
            Param::knob("Offset", self.offset, 0.0, 360.0, Unit::Count),
            Param::choice("Shape", self.shape as usize, SHAPES),
        ]
    }

    pub fn set(&mut self, i: usize, v: f32) {
        match i {
            0 => self.amount = v.clamp(0.0, 1.0),
            1 => self.sync = v >= 0.5,
            2 => self.rate_hz = v.clamp(0.01, 40.0),
            3 => self.beats = fx::NOTES[(v.round().max(0.0) as usize).min(fx::NOTES.len() - 1)],
            4 => self.phase = v.clamp(0.0, 360.0),
            5 => self.offset = v.clamp(0.0, 360.0),
            6 => self.shape = v.round().clamp(0.0, 2.0) as u8,
            _ => {}
        }
    }
}

/// The LFO at `pos` cycles, 0..1 (1 is the turn-down's deepest).
fn lfo(shape: u8, pos: f64) -> f32 {
    let p = pos.rem_euclid(1.0) as f32;
    match shape {
        1 => 1.0 - (2.0 * p - 1.0).abs(),
        2 => (p >= 0.5) as u8 as f32,
        _ => 0.5 - 0.5 * (p * std::f32::consts::TAU).cos(),
    }
}

pub struct AutoPan {
    s: AutoPanSettings,
    rate: f64,
    clock: Clock,
    /// Free-running: where in the cycle, 0..1.
    free: f64,
    /// The amount, gliding.
    amount: f32,
}

impl AutoPan {
    pub fn new(s: &AutoPanSettings, rate: f64) -> AutoPan {
        AutoPan {
            s: s.clone(),
            rate,
            clock: Clock::default(),
            free: 0.0,
            amount: s.amount,
        }
    }

    pub fn set(&mut self, i: usize, v: f32) {
        self.s.set(i, v);
    }

    pub fn at_beat(&mut self, beat: f64) {
        self.clock.at(beat);
    }

    pub fn process(&mut self, buf: &mut [[f32; 2]], tempo: f64) {
        let step = self.clock.step(tempo, self.rate);
        let free_step = self.s.rate_hz as f64 / self.rate;
        let (offset, phase) = (self.s.offset as f64 / 360.0, self.s.phase as f64 / 360.0);
        for f in buf.iter_mut() {
            self.amount += (self.s.amount - self.amount) * 0.002;
            let pos = if self.s.sync {
                self.clock.beat / self.s.beats.max(1e-3)
            } else {
                self.free
            } + offset;
            let l = 1.0 - self.amount * lfo(self.s.shape, pos);
            let r = 1.0 - self.amount * lfo(self.s.shape, pos + phase);
            *f = [f[0] * l, f[1] * r];
            self.clock.beat += step;
            self.free = (self.free + free_step).fract();
        }
    }
}

/// Beat Repeat's Interval: how often it may catch the sound, in beats.
pub const INTERVALS: [f64; 8] = [0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];
const INTERVAL_NAMES: &[&str] = &[
    "1/32", "1/16", "1/8", "1/4", "1/2", "1 bar", "2 bars", "4 bars",
];
/// Its Grid: the length of the slice it repeats, in beats.
pub const GRIDS: [f64; 9] = [
    1.0,
    2.0 / 3.0,
    0.5,
    1.0 / 3.0,
    0.25,
    1.0 / 6.0,
    0.125,
    1.0 / 12.0,
    0.0625,
];
const GRID_NAMES: &[&str] = &[
    "1/4", "1/6", "1/8", "1/12", "1/16", "1/24", "1/32", "1/48", "1/64",
];
const REPEAT_MODES: &[&str] = &["Mix", "Insert", "Gate"];
/// The longest slice it holds: a beat at this tempo.
const SLOWEST_BPM: f64 = 40.0;

/// Live's Beat Repeat: every Interval (moved by Offset), by Chance, it
/// catches a Grid's worth of sound and repeats it for Gate sixteenths,
/// each repeat Decay quieter.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BeatRepeatSettings {
    /// An index of [`INTERVALS`].
    pub interval: u8,
    /// Sixteenths, 0..16.
    pub offset: u8,
    /// An index of [`GRIDS`].
    pub grid: u8,
    /// 0..1.
    pub chance: f32,
    /// Sixteenths the repeats last, 1..64.
    pub gate: u8,
    /// 0 mix (the sound goes on under the repeats), 1 insert (the repeats
    /// replace it), 2 gate (only the repeats sound).
    pub mode: u8,
    /// The repeats' level, 0..1.
    pub volume: f32,
    /// How much quieter each repeat gets, 0..1.
    pub decay: f32,
}

impl Default for BeatRepeatSettings {
    fn default() -> Self {
        BeatRepeatSettings {
            interval: 5,
            offset: 8,
            grid: 4,
            chance: 1.0,
            gate: 8,
            mode: 1,
            volume: 1.0,
            decay: 0.0,
        }
    }
}

impl BeatRepeatSettings {
    pub fn summary(&self) -> String {
        format!(
            "every {} · {} · {:.0} %",
            INTERVAL_NAMES[self.interval as usize % INTERVALS.len()],
            GRID_NAMES[self.grid as usize % GRIDS.len()],
            self.chance * 100.0
        )
    }

    pub fn params(&self) -> Vec<Param> {
        vec![
            Param::choice("Interval", self.interval as usize, INTERVAL_NAMES),
            Param::knob("Offset", self.offset as f32, 0.0, 15.0, Unit::Count),
            Param::choice("Grid", self.grid as usize, GRID_NAMES),
            Param::knob("Chance", self.chance, 0.0, 1.0, Unit::Percent),
            Param::knob("Gate", self.gate as f32, 1.0, 64.0, Unit::Count),
            Param::choice("Mode", self.mode as usize, REPEAT_MODES),
            Param::knob("Volume", self.volume, 0.0, 1.0, Unit::Percent),
            Param::knob("Decay", self.decay, 0.0, 1.0, Unit::Percent),
        ]
    }

    pub fn set(&mut self, i: usize, v: f32) {
        let whole = |hi: f32| v.round().clamp(0.0, hi) as u8;
        match i {
            0 => self.interval = whole(INTERVALS.len() as f32 - 1.0),
            1 => self.offset = whole(15.0),
            2 => self.grid = whole(GRIDS.len() as f32 - 1.0),
            3 => self.chance = v.clamp(0.0, 1.0),
            4 => self.gate = whole(64.0).max(1),
            5 => self.mode = whole(2.0),
            6 => self.volume = v.clamp(0.0, 1.0),
            7 => self.decay = v.clamp(0.0, 1.0),
            _ => {}
        }
    }
}

pub struct BeatRepeat {
    s: BeatRepeatSettings,
    rate: f64,
    clock: Clock,
    /// The caught slice.
    slice: Vec<[f32; 2]>,
    /// Frames caught so far, then the slice's length.
    caught: usize,
    /// While repeating: where in the slice, and beats left.
    at: usize,
    left: f64,
    /// The current repeat's level.
    level: f32,
    seed: u32,
}

impl BeatRepeat {
    pub fn new(s: &BeatRepeatSettings, rate: f64) -> BeatRepeat {
        BeatRepeat {
            s: s.clone(),
            rate,
            clock: Clock::default(),
            slice: vec![[0.0; 2]; (rate * 60.0 / SLOWEST_BPM) as usize + 1],
            caught: 0,
            at: 0,
            left: 0.0,
            level: 0.0,
            seed: 0x9E37_79B9,
        }
    }

    pub fn set(&mut self, i: usize, v: f32) {
        self.s.set(i, v);
    }

    pub fn at_beat(&mut self, beat: f64) {
        self.clock.at(beat);
    }

    fn chance(&mut self) -> bool {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed as f32 / u32::MAX as f32) < self.s.chance
    }

    pub fn process(&mut self, buf: &mut [[f32; 2]], tempo: f64) {
        let step = self.clock.step(tempo, self.rate);
        let interval = INTERVALS[self.s.interval as usize % INTERVALS.len()];
        let offset = self.s.offset as f64 / 4.0;
        let grid = GRIDS[self.s.grid as usize % GRIDS.len()];
        let slice_len =
            ((grid * 60.0 / tempo.max(1.0) * self.rate) as usize).clamp(1, self.slice.len());
        for f in buf.iter_mut() {
            let before = ((self.clock.beat - offset) / interval).floor();
            self.clock.beat += step;
            let after = ((self.clock.beat - offset) / interval).floor();
            if step > 0.0 && after > before && self.chance() {
                // A new catch.
                self.caught = 0;
                self.at = 0;
                self.left = self.s.gate as f64 / 4.0;
                self.level = 1.0;
            }
            let repeating = self.left > 0.0;
            let mut wet = [0.0; 2];
            let mut passing = false;
            if repeating {
                self.left -= step;
                if self.caught < slice_len {
                    // The first time through, it plays as it comes in.
                    self.slice[self.caught] = *f;
                    self.caught += 1;
                    passing = true;
                } else {
                    let s = self.slice[self.at];
                    wet = [s[0] * self.level, s[1] * self.level];
                    self.at += 1;
                    if self.at >= slice_len {
                        self.at = 0;
                        self.level *= 1.0 - self.s.decay;
                    }
                }
            }
            let vol = self.s.volume;
            *f = match (self.s.mode, repeating) {
                // While catching, the slice is the sound itself.
                _ if passing => *f,
                (0, true) => [f[0] + wet[0] * vol, f[1] + wet[1] * vol],
                (_, true) => [wet[0] * vol, wet[1] * vol],
                (2, false) => [0.0; 2],
                (_, false) => *f,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(n: usize) -> Vec<[f32; 2]> {
        (0..n).map(|i| [(i % 1000) as f32 / 1000.0; 2]).collect()
    }

    #[test]
    fn phaser_flanger_switches_its_effect_and_knobs() {
        let mut s = WrapSettings::new(Wrap::PhaserFlanger);
        let phaser = s.effect();
        assert_eq!(s.params()[0].text(), "Phaser");
        s.set(0, 1.0);
        assert!(s.flanger);
        assert_ne!(s.effect(), phaser);
        let p = s.params();
        assert_eq!(p.last().unwrap().name, "Dry/Wet");
        s.set(p.len() - 1, 0.25);
        assert_eq!(s.dry_wet, 0.25);
    }

    #[test]
    fn redux_crushes_the_sound() {
        let mut s = WrapSettings::new(Wrap::Redux);
        s.params[0] = 0.05;
        s.params[1] = 0.3;
        let dry: Vec<[f32; 2]> = (0..9_600)
            .map(|i| [(i as f32 * 0.05).sin() * 0.5; 2])
            .collect();
        let mut buf = dry.clone();
        let mut d = Wrapped::new(&s, 48_000.0);
        for c in buf.chunks_mut(256) {
            d.process(c, 120.0);
        }
        let diff: f32 = buf[4_800..]
            .iter()
            .zip(&dry[4_800..])
            .map(|(a, b)| (a[0] - b[0]).abs())
            .sum();
        assert!(diff > 10.0, "{diff}");
    }

    #[test]
    fn auto_pan_turns_each_side_down_in_turn() {
        let s = AutoPanSettings {
            amount: 1.0,
            rate_hz: 1.0,
            ..Default::default()
        };
        let mut d = AutoPan::new(&s, 1_000.0);
        let mut buf = vec![[1.0f32; 2]; 1_000];
        d.at_beat(0.0);
        d.process(&mut buf, 120.0);
        // Half a cycle in: the left is down, the right up.
        assert!(buf[500][0] < 0.01 && buf[500][1] > 0.99, "{:?}", buf[500]);
        assert!(buf[0][0] > 0.99 && buf[0][1] < 0.01, "{:?}", buf[0]);
    }

    #[test]
    fn synced_auto_pan_follows_the_beat() {
        let s = AutoPanSettings {
            amount: 1.0,
            sync: true,
            beats: 1.0,
            phase: 0.0,
            ..Default::default()
        };
        let mut d = AutoPan::new(&s, 1_000.0);
        // At 60 BPM a beat is 1000 frames; start half a beat in.
        let mut buf = vec![[1.0f32; 2]; 10];
        d.at_beat(0.0);
        d.process(&mut buf, 60.0);
        let mut buf = vec![[1.0f32; 2]; 10];
        d.at_beat(0.5);
        d.process(&mut buf, 60.0);
        assert!(buf[0][0] < 0.01, "{:?}", buf[0]);
    }

    #[test]
    fn beat_repeat_repeats_the_caught_slice() {
        // 60 BPM at 1 kHz: a beat is 1000 frames, a sixteenth 250.
        let s = BeatRepeatSettings {
            interval: 5, // every bar
            offset: 0,
            grid: 4, // a sixteenth
            gate: 4, // a beat
            ..Default::default()
        };
        let mut d = BeatRepeat::new(&s, 1_000.0);
        let input = ramp(4_000);
        let mut out = input.clone();
        // Blocks of 100 frames, the song moving from just before beat 0.
        let mut beat = -0.0505;
        d.at_beat(beat - 0.1);
        for c in out.chunks_mut(100) {
            d.at_beat(beat);
            d.process(c, 60.0);
            beat += 0.1;
        }
        // The catch starts at frame 50 (beat 0): its first 250 frames
        // play through, then repeat for the rest of the beat.
        let start = 50;
        for k in 0..250 {
            assert_eq!(out[start + 250 + k], input[start + k], "frame {k}");
            assert_eq!(out[start + 500 + k], input[start + k], "frame {k}");
        }
        // After the gate, the sound goes on.
        assert_eq!(out[start + 1_100], input[start + 1_100]);
    }

    #[test]
    fn stopped_it_does_not_catch() {
        let mut d = BeatRepeat::new(&BeatRepeatSettings::default(), 1_000.0);
        let input = ramp(2_000);
        let mut out = input.clone();
        for c in out.chunks_mut(100) {
            d.at_beat(3.99);
            d.process(c, 60.0);
        }
        assert_eq!(out, input);
    }
}

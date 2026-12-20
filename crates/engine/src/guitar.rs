//! A guitar the instrument deck plays instead of a plugin or a hardware
//! synth: its sound comes in on the `Instrument` input route (see
//! [`crate::output::InputRole`]), as a hardware synth's does, and goes
//! through a small rig before the deck's scope, effects and channel:
//!
//! 1. mono: the input's two sides averaged (a mono input arrives on both);
//! 2. the tuner hears it here, dry (see [`Tuner`]);
//! 3. a noise gate, so hum and hiss fall away between phrases;
//! 4. drive, the level into the amp;
//! 5. the Amp block: a neural amp capture (a `.nam` file) run in-process
//!    with `nam-rs`, at the rate it was captured at (see [`Amp`]);
//! 6. the Cab block: a cabinet impulse response (see [`Cab`]);
//! 7. the output level, then the same sound on both sides.
//!
//! Captures and impulse responses are read, built and warmed up off the
//! audio thread by [`Guitar`], the app's handle, and handed over through
//! [`Exchange`]: the audio thread only swaps boxes, and leaves the one it
//! let go for the app to drop, so nothing is allocated or freed on it.
//!
//! Controls, all in `[Instrument1]`:
//! - `guitar`: 1 while the deck plays the guitar (the app sets it, and
//!   unloads the plugin and the hardware synth);
//! - `guitar_drive` (dB into the amp, while `guitar_drive_on`),
//!   `guitar_level` (dB out);
//! - `guitar_gate` (on) and `guitar_gate_threshold` (dBFS);
//! - `guitar_eq` (on) with `guitar_bass`, `guitar_middle` and
//!   `guitar_treble` (0 to 10, 5 flat) after the amp, then
//!   `guitar_low_cut` (Hz, off at 20) and `guitar_high_cut` (Hz, off at
//!   20 000) after the cab;
//! - `guitar_oct` (on), `guitar_oct_shift` (-1 or +1 octave) and
//!   `guitar_oct_mix` (0 dry to 1 octave only), before the drive;
//! - `guitar_amp`, `guitar_cab` (each block on), and the indicators
//!   `guitar_amp_loaded`, `guitar_cab_loaded` and `guitar_amp_has_cab`;
//! - `guitar_latency`: about how long the guitar takes from the input to
//!   the outputs, in ms;
//! - `tuner` (on), `tuner_mute` (silent while tuning, on), `tuner_ref` (A,
//!   Hz), and the indicators `tuner_hz` (0 while no pitch is heard),
//!   `tuner_note` (MIDI note) and `tuner_cents`;
//! - `loop_*`: the looper after the rig (see [`crate::guitar_loop`]).

use std::path::Path;
use std::sync::{Arc, Mutex};

use opendj_control::{Behavior, ControlHandle, ControlRegistry};
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::dsp::Biquad;
use crate::groove::Source;
use crate::guitar_loop::{GuitarLooper, LoopMemory};

/// The engine frames the rig works on at a time; longer buffers go in
/// pieces, so its scratch memory is sized once.
pub const CHUNK: usize = 512;

/// The level a capture is brought to when it says how loud it is: NAM's
/// own reference, -18 dBFS RMS.
const TARGET_LOUDNESS_DB: f32 = -18.0;

/// The longest impulse response kept, in seconds.
pub const MAX_IR_SECONDS: f64 = 0.2;

/// Where an impulse response's tail is cut once it stays below this much
/// under its peak.
const IR_TAIL_DB: f32 = -70.0;

/// The Cab block's partition: its latency, in frames.
pub const CAB_BLOCK: usize = 64;

/// What the resamplers add, in frames at the engine's rate: two for each
/// cubic, and the queue between them.
const RESAMPLER_FRAMES: usize = 8;

/// The lowest pitch the tuner looks for, in Hz: below a five-string bass's
/// low B (31 Hz) only for drop tunings far down, so 40 Hz covers bass E.
const TUNER_MIN_HZ: f32 = 40.0;
/// The tuner's rate after decimation, about.
const TUNER_RATE: f64 = 12_000.0;
/// The tuner's window and how often it looks, in decimated samples.
const TUNER_WINDOW: usize = 1024;
const TUNER_HOP: usize = 256;
/// YIN's threshold on the normalised difference.
const YIN_THRESHOLD: f32 = 0.12;
/// Below this RMS (dBFS) the tuner hears no pitch.
const TUNER_FLOOR_DB: f32 = -55.0;

fn db(v: f32) -> f32 {
    10f32.powf(v / 20.0)
}

/// A one-sample-at-a-time cubic (Catmull-Rom) resampler for a stream:
/// `step` input samples per output sample. Two samples late. With no
/// low-pass of its own it suits close rates (44.1 and 48 kHz) and the
/// guitar's band, where little lies near the top.
#[derive(Clone, Debug)]
struct Cubic {
    h: [f32; 4],
    pos: f64,
    step: f64,
}

impl Cubic {
    fn new(from: f64, to: f64) -> Self {
        Self {
            h: [0.0; 4],
            pos: 0.0,
            step: from / to,
        }
    }

    /// Resamples `input` into `out`, as much as fits; returns how many it
    /// wrote. `out` must hold `input.len() / step + 2`.
    fn process(&mut self, input: &[f32], out: &mut [f32]) -> usize {
        let mut n = 0;
        for &x in input {
            self.h = [self.h[1], self.h[2], self.h[3], x];
            while self.pos < 1.0 {
                if n < out.len() {
                    out[n] = catmull(self.h, self.pos as f32);
                    n += 1;
                }
                self.pos += self.step;
            }
            self.pos -= 1.0;
        }
        n
    }
}

/// The point `t` (0 to 1) between `h[1]` and `h[2]`.
fn catmull(h: [f32; 4], t: f32) -> f32 {
    let c1 = 0.5 * (h[2] - h[0]);
    let c2 = h[0] - 2.5 * h[1] + 2.0 * h[2] - 0.5 * h[3];
    let c3 = 0.5 * (h[3] - h[0]) + 1.5 * (h[1] - h[2]);
    ((c3 * t + c2) * t + c1) * t + h[1]
}

/// A fixed queue of samples.
#[derive(Debug)]
struct Fifo {
    buf: Vec<f32>,
    read: usize,
    len: usize,
}

impl Fifo {
    fn new(capacity: usize, prefill: usize) -> Self {
        Self {
            buf: vec![0.0; capacity],
            read: 0,
            len: prefill.min(capacity),
        }
    }

    fn push(&mut self, v: &[f32]) {
        let cap = self.buf.len();
        for &x in v {
            if self.len == cap {
                // Full: the oldest goes (it never fills while the rates
                // hold).
                self.read = (self.read + 1) % cap;
                self.len -= 1;
            }
            self.buf[(self.read + self.len) % cap] = x;
            self.len += 1;
        }
    }

    /// Fills `out`, with silence past what it holds.
    fn pop(&mut self, out: &mut [f32]) {
        let cap = self.buf.len();
        for o in out {
            if self.len == 0 {
                *o = 0.0;
                continue;
            }
            *o = self.buf[self.read];
            self.read = (self.read + 1) % cap;
            self.len -= 1;
        }
    }
}

/// A loaded amp capture, ready for the audio thread.
pub struct Amp {
    model: nam_rs::Model,
    /// Its gain to [`TARGET_LOUDNESS_DB`], 1 when it doesn't say.
    norm: f32,
    /// To and from the capture's rate, when it isn't the engine's.
    resample: Option<Resample>,
    /// A DC blocker after it (as NAM's own player has).
    dc: (f32, f32),
    dc_coef: f32,
}

struct Resample {
    up: Cubic,
    down: Cubic,
    /// The capture's audio for one chunk.
    scratch: Vec<f32>,
    /// What came back down, waiting for the engine's frames.
    back: Vec<f32>,
    fifo: Fifo,
}

impl std::fmt::Debug for Amp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Amp").field("norm", &self.norm).finish()
    }
}

/// What a capture says about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AmpInfo {
    /// Its author's name for it, else the file's.
    pub name: String,
    /// The rate it was captured at, Hz.
    pub sample_rate: f64,
    /// It already holds a cabinet (`Some(true)`), says it doesn't, or
    /// doesn't say.
    pub includes_cab: Option<bool>,
}

impl Amp {
    /// Builds and warms up a capture for an engine at `rate`.
    pub fn from_json(json: &str, rate: f64) -> Result<(Self, AmpInfo), String> {
        let file = nam_rs::NamModel::from_json_str(json).map_err(|e| e.to_string())?;
        let mut model = nam_rs::Model::from_nam(&file).map_err(|e| e.to_string())?;
        let mut warm = vec![0.0f32; model.receptive_field()];
        model.process_buffer(&mut warm);
        let meta = file.metadata_typed();
        let capture_rate = model.expected_sample_rate();
        let norm = model
            .loudness()
            .filter(|l| l.is_finite())
            .map_or(1.0, |l| db(TARGET_LOUDNESS_DB - l));
        let resample = ((capture_rate - rate).abs() > 0.5).then(|| {
            let ratio = capture_rate / rate;
            let most = (CHUNK as f64 * ratio).ceil() as usize + 4;
            Resample {
                up: Cubic::new(rate, capture_rate),
                down: Cubic::new(capture_rate, rate),
                scratch: vec![0.0; most],
                back: vec![0.0; CHUNK + 8],
                fifo: Fifo::new(CHUNK * 4, 4),
            }
        });
        let info = AmpInfo {
            name: meta.name.clone().unwrap_or_default(),
            sample_rate: capture_rate,
            includes_cab: meta.includes_cab(),
        };
        Ok((
            Self {
                model,
                norm,
                resample,
                dc: (0.0, 0.0),
                dc_coef: (-2.0 * std::f64::consts::PI * 10.0 / rate).exp() as f32,
            },
            info,
        ))
    }

    /// Runs `io` (at most [`CHUNK`] samples) through the capture in place.
    pub fn process(&mut self, io: &mut [f32]) {
        match &mut self.resample {
            None => self.model.process_buffer(io),
            Some(r) => {
                let n = r.up.process(io, &mut r.scratch);
                self.model.process_buffer(&mut r.scratch[..n]);
                let m = r.down.process(&r.scratch[..n], &mut r.back);
                r.fifo.push(&r.back[..m]);
                r.fifo.pop(io);
            }
        }
        for x in io.iter_mut() {
            let y = *x * self.norm;
            // y[n] = x[n] - x[n-1] + a y[n-1]
            let out = y - self.dc.0 + self.dc_coef * self.dc.1;
            self.dc = (y, out);
            *x = out;
        }
    }
}

/// A loaded cabinet impulse response, run by uniformly partitioned
/// overlap-save FFT convolution in blocks of [`CAB_BLOCK`] frames, so it is
/// that many frames late.
pub struct Cab {
    fft: Arc<dyn Fft<f32>>,
    ifft: Arc<dyn Fft<f32>>,
    scratch: Vec<Complex32>,
    /// Each partition of the response, in frequency.
    parts: Vec<Vec<Complex32>>,
    /// The input's last blocks, in frequency, newest at `head`.
    history: Vec<Vec<Complex32>>,
    head: usize,
    /// The last two blocks of input, in time.
    window: Vec<f32>,
    work: Vec<Complex32>,
    acc: Vec<Complex32>,
    /// The last block's output.
    out: Vec<f32>,
    at: usize,
}

impl std::fmt::Debug for Cab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cab")
            .field("parts", &self.parts.len())
            .finish()
    }
}

/// What a loaded impulse response turned out as.
#[derive(Clone, Debug, PartialEq)]
pub struct CabInfo {
    pub name: String,
    /// Its length once cut, ms.
    pub length_ms: f64,
}

impl Cab {
    /// A cab from `ir` (mono, at `ir_rate`) for an engine at `rate`:
    /// resampled, cut to [`MAX_IR_SECONDS`] and its quiet tail, and brought
    /// to unit energy so switching it on keeps about the same level.
    pub fn new(ir: &[f32], ir_rate: f64, rate: f64) -> Result<Self, String> {
        let mut h = resample_offline(ir, ir_rate, rate);
        h.truncate((MAX_IR_SECONDS * rate) as usize);
        let peak = h.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        if peak <= 0.0 || !peak.is_finite() {
            return Err("The impulse response is silent".into());
        }
        let floor = peak * db(IR_TAIL_DB);
        let end = h.iter().rposition(|x| x.abs() > floor).map_or(1, |i| i + 1);
        h.truncate(end);
        let energy = h.iter().map(|x| x * x).sum::<f32>().sqrt();
        for x in &mut h {
            *x /= energy;
        }
        let n = 2 * CAB_BLOCK;
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(n);
        let ifft = planner.plan_fft_inverse(n);
        let scratch_len = fft
            .get_inplace_scratch_len()
            .max(ifft.get_inplace_scratch_len());
        let mut scratch = vec![Complex32::default(); scratch_len];
        let parts: Vec<Vec<Complex32>> = h
            .chunks(CAB_BLOCK)
            .map(|chunk| {
                let mut p = vec![Complex32::default(); n];
                for (k, &x) in chunk.iter().enumerate() {
                    p[k] = Complex32::new(x, 0.0);
                }
                fft.process_with_scratch(&mut p, &mut scratch);
                p
            })
            .collect();
        let count = parts.len();
        Ok(Self {
            fft,
            ifft,
            scratch,
            parts,
            history: vec![vec![Complex32::default(); n]; count],
            head: 0,
            window: vec![0.0; n],
            work: vec![Complex32::default(); n],
            acc: vec![Complex32::default(); n],
            out: vec![0.0; CAB_BLOCK],
            at: 0,
        })
    }

    /// Runs `io` through the cabinet in place, [`CAB_BLOCK`] frames late.
    pub fn process(&mut self, io: &mut [f32]) {
        for x in io {
            self.window[CAB_BLOCK + self.at] = *x;
            *x = self.out[self.at];
            self.at += 1;
            if self.at == CAB_BLOCK {
                self.at = 0;
                self.block();
            }
        }
    }

    fn block(&mut self) {
        let n = 2 * CAB_BLOCK;
        let count = self.parts.len();
        self.head = (self.head + 1) % count;
        let slot = &mut self.history[self.head];
        for (s, &x) in slot.iter_mut().zip(&self.window) {
            *s = Complex32::new(x, 0.0);
        }
        self.fft.process_with_scratch(slot, &mut self.scratch);
        self.acc.fill(Complex32::default());
        for (k, part) in self.parts.iter().enumerate() {
            let x = &self.history[(self.head + count - k) % count];
            for ((a, &p), &x) in self.acc.iter_mut().zip(part).zip(x) {
                *a += p * x;
            }
        }
        self.work.copy_from_slice(&self.acc);
        self.ifft
            .process_with_scratch(&mut self.work, &mut self.scratch);
        let scale = 1.0 / n as f32;
        for (o, w) in self.out.iter_mut().zip(&self.work[CAB_BLOCK..]) {
            *o = w.re * scale;
        }
        self.window.copy_within(CAB_BLOCK.., 0);
    }
}

/// `x` from `from` Hz to `to` Hz with a Hann-windowed sinc, off the audio
/// thread.
fn resample_offline(x: &[f32], from: f64, to: f64) -> Vec<f32> {
    if (from - to).abs() < 0.5 || x.is_empty() {
        return x.to_vec();
    }
    const HALF: isize = 16;
    let ratio = to / from;
    // Below the lower Nyquist when going down.
    let cutoff = ratio.min(1.0);
    let len = ((x.len() as f64) * ratio).ceil() as usize;
    (0..len)
        .map(|i| {
            let t = i as f64 / ratio;
            let c = t.floor() as isize;
            let mut sum = 0.0;
            for k in (c - HALF + 1)..=(c + HALF) {
                let Some(&v) = usize::try_from(k).ok().and_then(|k| x.get(k)) else {
                    continue;
                };
                let d = t - k as f64;
                let arg = std::f64::consts::PI * d * cutoff;
                let sinc = if arg.abs() < 1e-9 {
                    1.0
                } else {
                    arg.sin() / arg
                };
                let w = 0.5 + 0.5 * (std::f64::consts::PI * d / HALF as f64).cos();
                if d.abs() < HALF as f64 {
                    sum += f64::from(v) * sinc * w * cutoff;
                }
            }
            sum as f32
        })
        .collect()
}

/// A noise gate: opens when the input's peak passes the threshold, closes
/// 6 dB under it, fades in over 1 ms and out over 80 ms.
#[derive(Debug)]
struct Gate {
    env: f32,
    gain: f32,
    open: bool,
    env_fall: f32,
    attack: f32,
    release: f32,
}

impl Gate {
    fn new(rate: f64) -> Self {
        let coef = |s: f64| (-1.0 / (s * rate)).exp() as f32;
        Self {
            env: 0.0,
            gain: 0.0,
            open: false,
            env_fall: coef(0.05),
            attack: coef(0.001),
            release: coef(0.08),
        }
    }

    fn process(&mut self, io: &mut [f32], threshold: f32) {
        let close = threshold * 0.5;
        for x in io {
            self.env = x.abs().max(self.env * self.env_fall);
            if self.env > threshold {
                self.open = true;
            } else if self.env < close {
                self.open = false;
            }
            let (target, coef) = if self.open {
                (1.0, self.attack)
            } else {
                (0.0, self.release)
            };
            self.gain = target + (self.gain - target) * coef;
            *x *= self.gain;
        }
    }
}

/// A biquad low-pass (Butterworth), for the tuner's decimation.
#[derive(Clone, Copy, Debug, Default)]
struct LowPass {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl LowPass {
    fn new(rate: f64, cutoff: f64) -> Self {
        let w = 2.0 * std::f64::consts::PI * cutoff / rate;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let b1 = (1.0 - c) / a0;
        Self {
            b: [(b1 / 2.0) as f32, b1 as f32, (b1 / 2.0) as f32],
            a: [(-2.0 * c / a0) as f32, ((1.0 - alpha) / a0) as f32],
            z: [0.0; 2],
        }
    }

    fn process(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// A pitch reading: Hz, or none.
pub type Pitch = Option<f32>;

/// The tuner: the dry input low-passed and decimated to about
/// [`TUNER_RATE`], then YIN on the last [`TUNER_WINDOW`] samples every
/// [`TUNER_HOP`].
#[derive(Debug)]
pub struct Tuner {
    lp: [LowPass; 2],
    factor: usize,
    phase: usize,
    rate: f32,
    ring: Vec<f32>,
    write: usize,
    fresh: usize,
    frame: Vec<f32>,
    diff: Vec<f32>,
    max_tau: usize,
}

impl Tuner {
    pub fn new(rate: f64) -> Self {
        let factor = ((rate / TUNER_RATE).round() as usize).max(1);
        let drate = rate / factor as f64;
        let cutoff = drate * 0.4;
        let max_tau = ((drate / f64::from(TUNER_MIN_HZ)).ceil() as usize).min(TUNER_WINDOW / 2);
        Self {
            lp: [LowPass::new(rate, cutoff); 2],
            factor,
            phase: 0,
            rate: drate as f32,
            ring: vec![0.0; TUNER_WINDOW],
            write: 0,
            fresh: 0,
            frame: vec![0.0; TUNER_WINDOW],
            diff: vec![0.0; max_tau + 2],
            max_tau,
        }
    }

    /// Hears `input`; returns a new reading when one is due.
    pub fn hear(&mut self, input: &[f32]) -> Option<Pitch> {
        let mut reading = None;
        for &x in input {
            let low = self.lp[0].process(x);
            let y = self.lp[1].process(low);
            self.phase += 1;
            if self.phase < self.factor {
                continue;
            }
            self.phase = 0;
            self.ring[self.write] = y;
            self.write = (self.write + 1) % TUNER_WINDOW;
            self.fresh += 1;
            if self.fresh >= TUNER_HOP {
                self.fresh = 0;
                reading = Some(self.estimate());
            }
        }
        reading
    }

    fn estimate(&mut self) -> Pitch {
        let (a, b) = self.ring.split_at(self.write);
        self.frame[..b.len()].copy_from_slice(b);
        self.frame[b.len()..].copy_from_slice(a);
        let x = &self.frame;
        let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        if rms < db(TUNER_FLOOR_DB) {
            return None;
        }
        let span = TUNER_WINDOW - self.max_tau;
        let d = &mut self.diff;
        d[0] = 1.0;
        let mut running = 0.0;
        for tau in 1..=self.max_tau {
            let mut sum = 0.0;
            for j in 0..span {
                let e = x[j] - x[j + tau];
                sum += e * e;
            }
            running += sum;
            d[tau] = if running > 0.0 {
                sum * tau as f32 / running
            } else {
                1.0
            };
        }
        // The first dip under the threshold, followed to its bottom.
        let mut tau = 2;
        while tau < self.max_tau {
            if d[tau] < YIN_THRESHOLD {
                while tau + 1 < self.max_tau && d[tau + 1] < d[tau] {
                    tau += 1;
                }
                break;
            }
            tau += 1;
        }
        if tau >= self.max_tau {
            return None;
        }
        let (l, c, r) = (d[tau - 1], d[tau], d[tau + 1]);
        let den = l - 2.0 * c + r;
        let shift = if den.abs() > 1e-12 {
            (0.5 * (l - r) / den).clamp(-0.5, 0.5)
        } else {
            0.0
        };
        let hz = self.rate / (tau as f32 + shift);
        (hz >= TUNER_MIN_HZ * 0.9).then_some(hz)
    }
}

/// A pitch as a MIDI note and cents from it, with A at `reference` Hz.
pub fn note_and_cents(hz: f32, reference: f32) -> (i32, f32) {
    let n = 69.0 + 12.0 * (hz / reference).log2();
    let note = n.round();
    (note as i32, (n - note) * 100.0)
}

/// The cuts' settings that mean "off".
const LOW_CUT_OFF: f64 = 20.0;
const HIGH_CUT_OFF: f64 = 20_000.0;
/// The tone stack: bass shelf, middle peak and treble shelf, each up to
/// this many dB either way (2 dB a step on a 0 to 10 knob).
const TONE_DB: f64 = 10.0;
const BASS_HZ: f64 = 150.0;
const MIDDLE_HZ: f64 = 425.0;
const TREBLE_HZ: f64 = 1800.0;

/// One pitch shifter: a short delay line read through two taps that slide
/// at the pitch ratio, each faded in and out over a window, half a window
/// apart. Works on chords too, with some warble.
struct Shifter {
    line: Vec<f32>,
    write: usize,
    /// How far behind the write the first tap reads, in samples.
    phase: f32,
    window: f32,
}

impl Shifter {
    const LINE: usize = 8192;

    fn new(rate: f64) -> Self {
        Self {
            line: vec![0.0; Self::LINE],
            write: 0,
            phase: 0.0,
            window: (rate * 0.05).clamp(256.0, (Self::LINE / 2) as f64) as f32,
        }
    }

    fn read(&self, delay: f32) -> f32 {
        let at = self.write as f32 - 1.0 - delay + Self::LINE as f32;
        let i = at.floor();
        let t = at - i;
        let i = i as usize;
        let a = self.line[i % Self::LINE];
        let b = self.line[(i + 1) % Self::LINE];
        a + (b - a) * t
    }

    /// Shifts `x` by `ratio` (0.5 an octave down, 2 up), in place.
    fn process(&mut self, x: &mut [f32], ratio: f32) {
        let w = self.window;
        for v in x.iter_mut() {
            self.line[self.write] = *v;
            self.write = (self.write + 1) % Self::LINE;
            self.phase = (self.phase + 1.0 - ratio).rem_euclid(w);
            let d2 = (self.phase + 0.5 * w) % w;
            let g1 = (std::f32::consts::PI * self.phase / w).sin().powi(2);
            *v = g1 * self.read(self.phase) + (1.0 - g1) * self.read(d2);
        }
    }
}

/// The octave pedal: an octave up or down, mixed with the dry sound.
/// (Two octaves down through this shifter smears into the window's
/// sidebands, so it isn't offered.)
struct Octaver {
    shifter: Shifter,
    wet: Vec<f32>,
}

impl Octaver {
    fn new(rate: f64) -> Self {
        Self {
            shifter: Shifter::new(rate),
            wet: vec![0.0; CHUNK],
        }
    }

    /// Shifts `mono` by `octaves` (-1 or +1) and mixes `mix` of it in.
    fn process(&mut self, mono: &mut [f32], octaves: i32, mix: f32) {
        if mix <= 0.0 {
            return;
        }
        for part in mono.chunks_mut(CHUNK) {
            let wet = &mut self.wet[..part.len()];
            wet.copy_from_slice(part);
            self.shifter
                .process(wet, if octaves > 0 { 2.0 } else { 0.5 });
            for (d, w) in part.iter_mut().zip(wet.iter()) {
                *d = *d * (1.0 - mix) + w * mix;
            }
        }
    }
}

/// Captures and impulse responses waiting for the audio thread, and those
/// it let go, waiting for the app to drop.
#[derive(Default)]
struct Exchange {
    /// `Some(None)` takes the current one off.
    amp: Mutex<Option<Option<Box<Amp>>>>,
    cab: Mutex<Option<Option<Box<Cab>>>>,
    old_amp: Mutex<Option<Box<Amp>>>,
    old_cab: Mutex<Option<Box<Cab>>>,
    /// The looper's memory, made once by the app.
    looper: Mutex<Option<Box<LoopMemory>>>,
    /// A loop asked for (which, and room for it), and the loop filled in
    /// with its length in beats.
    bounce_in: Mutex<Option<(usize, Vec<f32>)>>,
    bounce_out: Mutex<Option<(Vec<f32>, f64)>>,
}

struct Controls {
    on: ControlHandle,
    /// A plugin (`instrument`) or a hardware synth (`hardware`) loaded
    /// since takes the instrument slot from the guitar.
    plugin: ControlHandle,
    hardware: ControlHandle,
    drive: ControlHandle,
    drive_on: ControlHandle,
    level: ControlHandle,
    eq: ControlHandle,
    bass: ControlHandle,
    middle: ControlHandle,
    treble: ControlHandle,
    low_cut: ControlHandle,
    high_cut: ControlHandle,
    oct: ControlHandle,
    oct_shift: ControlHandle,
    oct_mix: ControlHandle,
    gate: ControlHandle,
    threshold: ControlHandle,
    amp: ControlHandle,
    cab: ControlHandle,
    amp_loaded: ControlHandle,
    cab_loaded: ControlHandle,
    amp_has_cab: ControlHandle,
    latency: ControlHandle,
    tuner: ControlHandle,
    tuner_mute: ControlHandle,
    tuner_ref: ControlHandle,
    tuner_hz: ControlHandle,
    tuner_note: ControlHandle,
    tuner_cents: ControlHandle,
}

impl Controls {
    fn create(reg: &ControlRegistry, g: &str) -> Self {
        let toggle_on = |k: &str| reg.create(g, k, 1.0, 0.0, 1.0, Behavior::Toggle);
        Self {
            on: reg.toggle(g, "guitar"),
            plugin: reg.create(
                g,
                "instrument",
                0.0,
                0.0,
                crate::effects::MAX_PLUGINS as f64,
                Behavior::Linear,
            ),
            hardware: reg.indicator(g, "hardware", 1.0),
            drive: reg.create(g, "guitar_drive", 0.0, -24.0, 24.0, Behavior::Linear),
            drive_on: toggle_on("guitar_drive_on"),
            eq: toggle_on("guitar_eq"),
            bass: reg.create(g, "guitar_bass", 5.0, 0.0, 10.0, Behavior::Linear),
            middle: reg.create(g, "guitar_middle", 5.0, 0.0, 10.0, Behavior::Linear),
            treble: reg.create(g, "guitar_treble", 5.0, 0.0, 10.0, Behavior::Linear),
            low_cut: reg.create(
                g,
                "guitar_low_cut",
                LOW_CUT_OFF,
                LOW_CUT_OFF,
                400.0,
                Behavior::Linear,
            ),
            high_cut: reg.create(
                g,
                "guitar_high_cut",
                HIGH_CUT_OFF,
                2000.0,
                HIGH_CUT_OFF,
                Behavior::Linear,
            ),
            oct: reg.toggle(g, "guitar_oct"),
            oct_shift: reg.create(g, "guitar_oct_shift", -1.0, -1.0, 1.0, Behavior::Linear),
            oct_mix: reg.create(g, "guitar_oct_mix", 0.5, 0.0, 1.0, Behavior::Linear),
            level: reg.create(g, "guitar_level", 0.0, -24.0, 12.0, Behavior::Linear),
            gate: toggle_on("guitar_gate"),
            threshold: reg.create(
                g,
                "guitar_gate_threshold",
                -60.0,
                -96.0,
                -20.0,
                Behavior::Linear,
            ),
            amp: toggle_on("guitar_amp"),
            cab: toggle_on("guitar_cab"),
            amp_loaded: reg.indicator(g, "guitar_amp_loaded", 1.0),
            cab_loaded: reg.indicator(g, "guitar_cab_loaded", 1.0),
            amp_has_cab: reg.indicator(g, "guitar_amp_has_cab", 1.0),
            latency: reg.indicator(g, "guitar_latency", 1000.0),
            tuner: reg.toggle(g, "tuner"),
            tuner_mute: toggle_on("tuner_mute"),
            tuner_ref: reg.create(g, "tuner_ref", 440.0, 415.0, 466.0, Behavior::Linear),
            tuner_hz: reg.indicator(g, "tuner_hz", 5000.0),
            tuner_note: reg.indicator(g, "tuner_note", 127.0),
            tuner_cents: reg.create(g, "tuner_cents", 0.0, -50.0, 50.0, Behavior::Indicator),
        }
    }
}

/// The app's handle: loads and unloads the guitar's capture and cabinet.
#[derive(Clone)]
pub struct Guitar {
    exchange: Arc<Exchange>,
    rate: f64,
    loop_ready: ControlHandle,
    cab_on: ControlHandle,
    amp_loaded: ControlHandle,
    cab_loaded: ControlHandle,
    amp_has_cab: ControlHandle,
}

impl Guitar {
    /// Loads the `.nam` capture at `path`; the deck plays through it from
    /// its next buffer. A capture that says it holds a cabinet turns the
    /// Cab block off.
    pub fn load_amp(&self, path: &Path) -> Result<AmpInfo, String> {
        let json = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let (amp, mut info) = Amp::from_json(&json, self.rate)?;
        if info.name.is_empty() {
            info.name = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        self.put_amp(Some(Box::new(amp)));
        self.amp_has_cab.set_bool(info.includes_cab == Some(true));
        if info.includes_cab == Some(true) {
            self.cab_on.set_bool(false);
        }
        Ok(info)
    }

    /// Takes the capture off: the guitar plays dry into the Cab block.
    pub fn clear_amp(&self) {
        self.put_amp(None);
        self.amp_has_cab.set_bool(false);
    }

    /// Loads the impulse response at `path` (any file the decoder reads;
    /// the two sides of a stereo file are averaged).
    pub fn load_cab(&self, path: &Path) -> Result<CabInfo, String> {
        let audio = crate::decode::decode(path)?;
        let ir: Vec<f32> = audio
            .decoded_chunks()
            .flat_map(|c| c.iter().map(|f| 0.5 * (f[0] + f[1])))
            .collect();
        let cab = Cab::new(&ir, f64::from(audio.sample_rate), self.rate)?;
        let info = CabInfo {
            name: path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            length_ms: (cab.parts.len() * CAB_BLOCK) as f64 / self.rate * 1000.0,
        };
        self.put_cab(Some(Box::new(cab)));
        Ok(info)
    }

    pub fn clear_cab(&self) {
        self.put_cab(None);
    }

    /// Gives the looper its memory, the first time (it stays).
    pub fn enable_looper(&self) {
        if self.loop_ready.get_bool() {
            return;
        }
        if let Ok(mut slot) = self.exchange.looper.lock() {
            if slot.is_none() {
                *slot = Some(LoopMemory::new(self.rate));
            }
        }
    }

    /// Loop `which` (0 A, 1 B) as heard, mono, and its length in beats;
    /// None when it is empty or the audio doesn't answer within a few
    /// seconds.
    pub fn loop_audio(&self, which: usize) -> Option<(Vec<f32>, f64)> {
        let room = (crate::guitar_loop::MAX_SECONDS * self.rate) as usize + 1;
        drop(self.exchange.bounce_out.lock().ok()?.take());
        *self.exchange.bounce_in.lock().ok()? = Some((which, Vec::with_capacity(room)));
        for _ in 0..300 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            if let Some(done) = self.exchange.bounce_out.lock().ok()?.take() {
                return (!done.0.is_empty()).then_some(done);
            }
        }
        None
    }

    /// Writes loop `which` to `path` as a 24-bit stereo WAV; returns its
    /// length in beats.
    pub fn save_loop(&self, which: usize, path: &Path) -> Result<f64, String> {
        let (audio, beats) = self.loop_audio(which).ok_or("the loop is empty")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let err = |e: std::io::Error| format!("{}: {e}", path.display());
        let mut sink =
            crate::recorder::audio_sink(path, crate::recorder::RecordFormat::Wav, 24, self.rate)
                .map_err(err)?;
        let stereo: Vec<f32> = audio.iter().flat_map(|&v| [v, v]).collect();
        sink.write(&stereo).map_err(err)?;
        sink.finish().map_err(err)?;
        Ok(beats)
    }

    fn put_amp(&self, amp: Option<Box<Amp>>) {
        drop(self.exchange.old_amp.lock().ok().and_then(|mut o| o.take()));
        self.amp_loaded.set_bool(amp.is_some());
        if let Ok(mut slot) = self.exchange.amp.lock() {
            *slot = Some(amp);
        }
    }

    fn put_cab(&self, cab: Option<Box<Cab>>) {
        drop(self.exchange.old_cab.lock().ok().and_then(|mut o| o.take()));
        self.cab_loaded.set_bool(cab.is_some());
        if let Ok(mut slot) = self.exchange.cab.lock() {
            *slot = Some(cab);
        }
    }
}

/// The audio thread's half: the rig itself.
pub(crate) struct GuitarRig {
    c: Controls,
    exchange: Arc<Exchange>,
    rate: f64,
    amp: Option<Box<Amp>>,
    cab: Option<Box<Cab>>,
    gate: Gate,
    tuner: Tuner,
    mono: Vec<f32>,
    drive: f32,
    level: f32,
    octaver: Octaver,
    tone: [Biquad; 3],
    cuts: [Biquad; 2],
    /// The settings `tone` and `cuts` were made for.
    made_for: [f64; 5],
    looper: GuitarLooper,
    /// The mix's tempo this buffer, for the looper.
    tempo: Source,
    /// A loop being copied out for the app: which, into what, how far.
    bounce: Option<(usize, Vec<f32>)>,
    looped: Vec<f32>,
}

impl GuitarRig {
    /// The rig for the instrument input of group `g` (`[InstrumentN]`).
    pub(crate) fn new(reg: &ControlRegistry, g: &str, rate: f64) -> Self {
        Self {
            c: Controls::create(reg, g),
            exchange: Arc::default(),
            rate,
            amp: None,
            cab: None,
            gate: Gate::new(rate),
            tuner: Tuner::new(rate),
            mono: vec![0.0; CHUNK],
            drive: 1.0,
            level: 1.0,
            octaver: Octaver::new(rate),
            tone: Default::default(),
            cuts: Default::default(),
            made_for: [f64::NAN; 5],
            looper: GuitarLooper::new(reg, g, rate),
            tempo: Source {
                bpm: 120.0,
                beat: None,
            },
            bounce: None,
            looped: vec![0.0; CHUNK],
        }
    }

    /// The tempo the looper follows this buffer.
    pub(crate) fn set_tempo(&mut self, tempo: Source) {
        self.tempo = tempo;
    }

    /// Whether the looper wants the mix's tempo.
    pub(crate) fn looping(&self) -> bool {
        self.looper.ready()
    }

    /// The looper's own tempo, while nothing leads.
    pub(crate) fn loop_bpm(&self) -> f64 {
        self.looper.c.bpm.get()
    }

    /// Remakes the tone stack and the cuts when their knobs moved.
    fn update_filters(&mut self) {
        let now = [
            self.c.bass.get(),
            self.c.middle.get(),
            self.c.treble.get(),
            self.c.low_cut.get(),
            self.c.high_cut.get(),
        ];
        if now == self.made_for {
            return;
        }
        let r = self.rate;
        let gain = |k: f64| (k.clamp(0.0, 10.0) - 5.0) / 5.0 * TONE_DB;
        self.tone[0].set_low_shelf(r, BASS_HZ, 0.707, gain(now[0]));
        self.tone[1].set_peaking(r, MIDDLE_HZ, 0.7, gain(now[1]));
        self.tone[2].set_high_shelf(r, TREBLE_HZ, 0.707, gain(now[2]));
        self.cuts[0].set_highpass(r, now[3].clamp(LOW_CUT_OFF, 400.0), 0.707);
        self.cuts[1].set_lowpass(r, now[4].clamp(2000.0, HIGH_CUT_OFF.min(r * 0.45)), 0.707);
        self.made_for = now;
    }

    /// The app's handle to load captures and cabinets with.
    pub(crate) fn handle(&self) -> Guitar {
        Guitar {
            exchange: self.exchange.clone(),
            rate: self.rate,
            loop_ready: self.looper.c.ready.clone(),
            cab_on: self.c.cab.clone(),
            amp_loaded: self.c.amp_loaded.clone(),
            cab_loaded: self.c.cab_loaded.clone(),
            amp_has_cab: self.c.amp_has_cab.clone(),
        }
    }

    /// The deck plays the guitar. A plugin or a hardware synth chosen
    /// since turns it off, as choosing a plugin unloads a hardware synth.
    pub(crate) fn active(&self) -> bool {
        let on = self.c.on.get_bool();
        if on && (self.c.plugin.get() > 0.5 || self.c.hardware.get() > 0.5) {
            self.c.on.set_bool(false);
            return false;
        }
        on
    }

    /// Takes what the app loaded, if the lock is free and the last one let
    /// go has been collected.
    fn take_changes(&mut self) {
        let x = &*self.exchange;
        if let (Ok(mut slot), Ok(mut old)) = (x.amp.try_lock(), x.old_amp.try_lock()) {
            if old.is_none() {
                if let Some(next) = slot.take() {
                    *old = std::mem::replace(&mut self.amp, next);
                }
            }
        }
        if let (Ok(mut slot), Ok(mut old)) = (x.cab.try_lock(), x.old_cab.try_lock()) {
            if old.is_none() {
                if let Some(next) = slot.take() {
                    *old = std::mem::replace(&mut self.cab, next);
                }
            }
        }
        if !self.looper.ready() {
            if let Some(mem) = x.looper.try_lock().ok().and_then(|mut m| m.take()) {
                // Never had memory before: nothing comes back to free.
                let _none = self.looper.supply(mem);
            }
        }
        if self.bounce.is_none() {
            if let Some(ask) = x.bounce_in.try_lock().ok().and_then(|mut b| b.take()) {
                self.bounce = Some(ask);
            }
        }
    }

    /// Copies the next chunk of a loop asked for; hands it over when done.
    fn copy_bounce(&mut self) {
        let Some((which, out)) = &mut self.bounce else {
            return;
        };
        let (len, beats) = self.looper.length_of(*which);
        let len = len.min(out.capacity());
        let from = out.len();
        let n = crate::guitar_loop::COPY_CHUNK.min(len - from.min(len));
        for i in from..from + n {
            out.push(self.looper.frame(*which, i));
        }
        if out.len() >= len {
            if let Ok(mut slot) = self.exchange.bounce_out.try_lock() {
                if let Some((_, done)) = self.bounce.take() {
                    *slot = Some((done, beats));
                }
            }
        }
    }

    /// Plays `buf` (what came in on the input) through the rig, in place.
    pub(crate) fn process(&mut self, buf: &mut [[f32; 2]]) {
        self.take_changes();
        let frames = buf.len();
        let latency = 3 * frames
            + if self.cab.is_some() && self.c.cab.get_bool() {
                CAB_BLOCK
            } else {
                0
            }
            + if self.amp.as_ref().is_some_and(|a| a.resample.is_some()) {
                RESAMPLER_FRAMES
            } else {
                0
            };
        self.c.latency.set(latency as f64 / self.rate * 1000.0);
        let tuning = self.c.tuner.get_bool();
        let muted = tuning && self.c.tuner_mute.get_bool();
        let gate = self
            .c
            .gate
            .get_bool()
            .then(|| db(self.c.threshold.get() as f32));
        let drive_db = if self.c.drive_on.get_bool() {
            self.c.drive.get() as f32
        } else {
            0.0
        };
        let drive = (self.drive, db(drive_db));
        let level = (self.level, db(self.c.level.get() as f32));
        self.drive = drive.1;
        self.level = level.1;
        let amp_on = self.c.amp.get_bool();
        let cab_on = self.c.cab.get_bool();
        let eq_on = self.c.eq.get_bool();
        self.update_filters();
        let low_cut = self.c.low_cut.get() > LOW_CUT_OFF + 0.5;
        let high_cut = self.c.high_cut.get() < HIGH_CUT_OFF - 1.0;
        let oct = self.c.oct.get_bool().then(|| {
            let shift = if self.c.oct_shift.get() > 0.0 { 1 } else { -1 };
            (shift, self.c.oct_mix.get().clamp(0.0, 1.0) as f32)
        });
        self.copy_bounce();
        self.looper.begin(frames, self.tempo);
        let mut done = 0;
        for chunk in buf.chunks_mut(CHUNK) {
            let n = chunk.len();
            let mono = &mut self.mono[..n];
            for (m, f) in mono.iter_mut().zip(chunk.iter()) {
                *m = 0.5 * (f[0] + f[1]);
            }
            if tuning {
                if let Some(reading) = self.tuner.hear(mono) {
                    show(&self.c, reading);
                }
            }
            if let Some(threshold) = gate {
                self.gate.process(mono, threshold);
            }
            if let Some((octaves, mix)) = oct {
                self.octaver.process(mono, octaves, mix);
            }
            for (k, m) in mono.iter_mut().enumerate() {
                let r = (done + k + 1) as f32 / frames as f32;
                *m *= drive.0 + (drive.1 - drive.0) * r;
            }
            if amp_on {
                if let Some(amp) = &mut self.amp {
                    amp.process(mono);
                }
            }
            if eq_on {
                for f in &mut self.tone {
                    for m in mono.iter_mut() {
                        *m = f.process([*m, *m])[0];
                    }
                }
            }
            if cab_on {
                if let Some(cab) = &mut self.cab {
                    cab.process(mono);
                }
            }
            for (f, on) in self.cuts.iter_mut().zip([low_cut, high_cut]) {
                if on {
                    for m in mono.iter_mut() {
                        *m = f.process([*m, *m])[0];
                    }
                }
            }
            for (k, m) in mono.iter_mut().enumerate() {
                let r = (done + k + 1) as f32 / frames as f32;
                *m *= level.0 + (level.1 - level.0) * r;
            }
            // The looper records the guitar as the deck hears it and
            // plays its loops under it (the tuner's mute silences only the
            // guitar).
            let looped = &mut self.looped[..n];
            looped.fill(0.0);
            self.looper.run(mono, looped);
            for ((f, m), l) in chunk.iter_mut().zip(mono.iter()).zip(looped.iter()) {
                let v = if muted { 0.0 } else { *m } + l;
                *f = [v, v];
            }
            done += n;
        }
        self.looper.end();
        if !tuning {
            self.c.tuner_hz.set(0.0);
        }
    }
}

/// Shows a tuner reading on the controls.
fn show(c: &Controls, reading: Pitch) {
    match reading {
        Some(hz) => {
            let (note, cents) = note_and_cents(hz, c.tuner_ref.get() as f32);
            c.tuner_hz.set(f64::from(hz));
            c.tuner_note.set(f64::from(note.clamp(0, 127)));
            c.tuner_cents.set(f64::from(cents));
        }
        None => c.tuner_hz.set(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware_synth::GROUP;

    const RATE: f64 = 48_000.0;

    fn sine(hz: f64, rate: f64, frames: usize, amp: f32) -> Vec<f32> {
        (0..frames)
            .map(|i| amp * (2.0 * std::f64::consts::PI * hz * i as f64 / rate).sin() as f32)
            .collect()
    }

    /// A one-cell LSTM whose output is its head bias, `bias`, whatever it
    /// hears: enough to follow audio through the Amp block.
    fn constant_capture(rate: f64, bias: f32, gear: &str) -> String {
        let mut w = vec![0.0f32; 16];
        w[15] = bias;
        format!(
            r#"{{"version":"0.5.4","architecture":"LSTM",
            "config":{{"input_size":1,"hidden_size":1,"num_layers":1}},
            "weights":{w:?},"sample_rate":{rate},
            "metadata":{{"name":"Test amp","gear_type":"{gear}"}}}}"#
        )
    }

    fn rig() -> (Arc<ControlRegistry>, GuitarRig) {
        let reg = Arc::new(ControlRegistry::default());
        let rig = GuitarRig::new(&reg, GROUP, RATE);
        (reg, rig)
    }

    #[test]
    fn the_cubic_follows_a_sine_across_rates() {
        for (from, to) in [(44_100.0, 48_000.0), (48_000.0, 44_100.0)] {
            let x = sine(1000.0, from, 4410, 0.5);
            let mut up = Cubic::new(from, to);
            let mut out = vec![0.0; 6000];
            let n = up.process(&x, &mut out);
            let want = (x.len() as f64 * to / from).round() as i64;
            assert!((n as i64 - want).abs() <= 2, "{n} vs {want}");
            // Two input samples late: compare against the sine delayed by
            // them.
            let delay = 2.0 / from;
            let mut worst = 0.0f32;
            for (i, &y) in out[..n].iter().enumerate().skip(8) {
                let t = i as f64 / to - delay;
                let v = 0.5 * (2.0 * std::f64::consts::PI * 1000.0 * t).sin() as f32;
                worst = worst.max((y - v).abs());
            }
            assert!(worst < 0.01, "{from}->{to}: {worst}");
        }
    }

    #[test]
    fn a_capture_at_another_rate_comes_back_at_the_engines() {
        let json = constant_capture(48_000.0, 0.25, "amp");
        let (mut amp, info) = Amp::from_json(&json, 44_100.0).unwrap();
        assert_eq!(info.sample_rate, 48_000.0);
        assert_eq!(info.name, "Test amp");
        assert!(amp.resample.is_some());
        // The DC blocker takes a constant away over time (10 Hz); before
        // that the bias comes through, a few samples late, length for
        // length.
        let mut io = vec![0.1f32; 441];
        amp.process(&mut io);
        assert!(io[..4].iter().all(|v| *v == 0.0), "{:?}", &io[..8]);
        assert!(
            io[8..30].iter().all(|v| (*v - 0.25).abs() < 0.02),
            "{:?}",
            &io[..30]
        );
        for _ in 0..50 {
            let mut io = vec![0.0f32; 441];
            amp.process(&mut io);
        }
        let mut io = vec![0.0f32; 441];
        amp.process(&mut io);
        assert!(io.iter().all(|v| v.abs() < 0.01), "the DC blocker settles");
    }

    #[test]
    fn a_capture_at_the_engines_rate_runs_as_is() {
        let json = constant_capture(RATE, 0.5, "amp_cab");
        let (amp, info) = Amp::from_json(&json, RATE).unwrap();
        assert!(amp.resample.is_none());
        assert_eq!(info.includes_cab, Some(true));
    }

    #[test]
    fn the_cab_convolves_one_block_late() {
        // An impulse response of a click at 0 and half of one at 10.
        let mut ir = vec![0.0f32; 200];
        ir[0] = 1.0;
        ir[10] = 0.5;
        let mut cab = Cab::new(&ir, RATE, RATE).unwrap();
        let mut io = vec![0.0f32; 300];
        io[0] = 1.0;
        // Fed in uneven pieces, as buffers arrive.
        let (a, b) = io.split_at_mut(37);
        cab.process(a);
        cab.process(b);
        let norm = (1.0f32 + 0.25).sqrt();
        assert!(
            (io[CAB_BLOCK] - 1.0 / norm).abs() < 1e-4,
            "{}",
            io[CAB_BLOCK]
        );
        assert!((io[CAB_BLOCK + 10] - 0.5 / norm).abs() < 1e-4);
        let rest: f32 = io
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != CAB_BLOCK && *i != CAB_BLOCK + 10)
            .map(|(_, v)| v.abs())
            .sum();
        assert!(rest < 1e-3, "{rest}");
    }

    #[test]
    fn a_long_impulse_response_is_cut_and_a_silent_one_refused() {
        let ir = vec![0.01f32; (RATE * 1.0) as usize];
        let cab = Cab::new(&ir, RATE, RATE).unwrap();
        let kept = cab.parts.len() * CAB_BLOCK;
        assert!(kept as f64 <= MAX_IR_SECONDS * RATE + CAB_BLOCK as f64);
        assert!(Cab::new(&[0.0; 100], RATE, RATE).is_err());
    }

    #[test]
    fn an_impulse_response_at_another_rate_keeps_its_length_in_time() {
        let mut ir = vec![0.0f32; 4410];
        ir[0] = 1.0;
        ir[4409] = 0.5;
        let h = resample_offline(&ir, 44_100.0, 48_000.0);
        assert_eq!(h.len(), 4800);
        let peak = h.iter().cloned().fold(0.0f32, f32::max);
        assert!(peak > 0.8, "{peak}");
    }

    #[test]
    fn the_gate_closes_on_hum_and_opens_on_a_strum() {
        let mut gate = Gate::new(RATE);
        let threshold = db(-40.0);
        let mut hum = sine(60.0, RATE, 24_000, db(-60.0));
        gate.process(&mut hum, threshold);
        assert!(hum[20_000..].iter().all(|v| v.abs() < 1e-5));
        let mut strum = sine(196.0, RATE, 4_800, 0.3);
        gate.process(&mut strum, threshold);
        let tail = strum[2_400..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(tail > 0.29, "{tail}");
    }

    #[test]
    fn the_tuner_reads_a_flat_low_e() {
        // Low E (82.41 Hz) 10 cents flat, with an octave above it as a
        // string has.
        let hz = 82.4069 * 2f64.powf(-10.0 / 1200.0);
        let a = sine(hz, RATE, 48_000, 0.3);
        let b = sine(hz * 2.0, RATE, 48_000, 0.15);
        let x: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a + b).collect();
        let mut tuner = Tuner::new(RATE);
        let mut last = None;
        for block in x.chunks(256) {
            if let Some(r) = tuner.hear(block) {
                last = r;
            }
        }
        let got = last.expect("a pitch");
        let (note, cents) = note_and_cents(got, 440.0);
        assert_eq!(note, 40, "E2");
        assert!((cents + 10.0).abs() < 2.0, "{cents}");
    }

    #[test]
    fn the_tuner_hears_nothing_in_silence_and_reads_a_bass_e() {
        let mut tuner = Tuner::new(44_100.0);
        let mut last = Some(Some(1.0));
        for _ in 0..40 {
            if let Some(r) = tuner.hear(&[0.0; 512]) {
                last = Some(r);
            }
        }
        assert_eq!(last, Some(None));
        let x = sine(41.2034, 44_100.0, 44_100, 0.4);
        let mut got = None;
        for block in x.chunks(512) {
            if let Some(r) = tuner.hear(block) {
                got = r;
            }
        }
        let (note, cents) = note_and_cents(got.expect("a pitch"), 440.0);
        assert_eq!(note, 28, "E1");
        assert!(cents.abs() < 3.0, "{cents}");
    }

    #[test]
    fn the_rig_plays_mono_on_both_sides_and_mutes_while_tuning() {
        let (reg, mut rig) = rig();
        reg.get(GROUP, "guitar_gate").unwrap().set_bool(false);
        let mut buf: Vec<[f32; 2]> = (0..1024).map(|_| [0.5, 0.1]).collect();
        rig.process(&mut buf);
        assert!(buf
            .iter()
            .all(|f| f[0] == f[1] && (f[0] - 0.3).abs() < 1e-6));
        reg.get(GROUP, "tuner").unwrap().set_bool(true);
        let mut buf: Vec<[f32; 2]> = (0..1024).map(|_| [0.5, 0.5]).collect();
        rig.process(&mut buf);
        assert!(buf.iter().all(|f| f == &[0.0, 0.0]));
    }

    #[test]
    fn loading_a_capture_with_a_cab_turns_the_cab_off_and_swaps_on_the_next_buffer() {
        let (reg, mut rig) = rig();
        let guitar = rig.handle();
        let dir = std::env::temp_dir().join(format!("opendj-guitar-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("amp.nam");
        std::fs::write(&path, constant_capture(RATE, 0.25, "amp_cab")).unwrap();
        let info = guitar.load_amp(&path).unwrap();
        assert_eq!(info.includes_cab, Some(true));
        let get = |k: &str| reg.get(GROUP, k).unwrap().get();
        assert_eq!(get("guitar_cab"), 0.0);
        assert_eq!(get("guitar_amp_loaded"), 1.0);
        assert_eq!(get("guitar_amp_has_cab"), 1.0);
        assert!(rig.amp.is_none());
        let mut buf = vec![[0.0f32; 2]; 256];
        rig.process(&mut buf);
        assert!(rig.amp.is_some());
        // A second load leaves the first for the app to drop, then swaps.
        guitar.load_amp(&path).unwrap();
        rig.process(&mut buf);
        assert!(rig.exchange.old_amp.lock().unwrap().is_some());
        guitar.clear_amp();
        assert!(rig.exchange.old_amp.lock().unwrap().is_none());
        rig.process(&mut buf);
        assert!(rig.amp.is_none());
        assert_eq!(get("guitar_amp_loaded"), 0.0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_plugin_or_a_hardware_synth_chosen_since_takes_the_slot() {
        let (reg, rig) = rig();
        let on = reg.get(GROUP, "guitar").unwrap();
        on.set_bool(true);
        assert!(rig.active());
        reg.get(GROUP, "instrument").unwrap().set(2.0);
        assert!(!rig.active() && !on.get_bool());
        reg.get(GROUP, "instrument").unwrap().set(0.0);
        on.set_bool(true);
        reg.get(GROUP, "hardware").unwrap().set(1.0);
        assert!(!rig.active());
    }

    #[test]
    fn the_latency_readout_follows_the_buffer() {
        let (reg, mut rig) = rig();
        let mut buf = vec![[0.0f32; 2]; 512];
        rig.process(&mut buf);
        let big = reg.get(GROUP, "guitar_latency").unwrap().get();
        let mut buf = vec![[0.0f32; 2]; 128];
        rig.process(&mut buf);
        let small = reg.get(GROUP, "guitar_latency").unwrap().get();
        assert!((big - 32.0).abs() < 0.1, "{big}");
        assert!((small - 8.0).abs() < 0.1, "{small}");
    }

    /// The pitch the tuner hears last in `x`.
    fn heard(x: &[f32]) -> f32 {
        let mut t = Tuner::new(RATE);
        let mut last = None;
        for c in x.chunks(512) {
            if let Some(Some(hz)) = t.hear(c) {
                last = Some(hz);
            }
        }
        last.unwrap_or(0.0)
    }

    #[test]
    fn the_looper_plays_under_the_guitar_and_hands_a_loop_out() {
        let (reg, mut rig) = rig();
        reg.get(GROUP, "guitar").unwrap().set_bool(true);
        reg.get(GROUP, "guitar_gate").unwrap().set_bool(false);
        let handle = rig.handle();
        handle.enable_looper();
        let mut buf = vec![[0.25f32; 2]; 256];
        rig.process(&mut buf);
        assert!(rig.looping());
        let set = |k: &str, v: f64| reg.get(GROUP, k).unwrap().set(v);
        set("loop_start", 0.0);
        set("loop_length", 1.0);
        set("loop_tap", 1.0);
        set("loop_tap", 0.0);
        // A bar at 120 BPM: 96 000 frames.
        for _ in 0..375 {
            let mut buf = vec![[0.25f32; 2]; 256];
            rig.process(&mut buf);
        }
        assert_eq!(reg.get(GROUP, "loop_a_state").unwrap().get(), 3.0);
        // Silence in: the loop plays on its own.
        let mut buf = vec![[0.0f32; 2]; 256];
        rig.process(&mut buf);
        assert!(buf[128][0] > 0.1, "{}", buf[128][0]);
        // The app asks for it.
        *rig.exchange.bounce_in.lock().unwrap() = Some((0, Vec::with_capacity(96_000)));
        for _ in 0..4 {
            rig.process(&mut vec![[0.0f32; 2]; 256]);
        }
        let (audio, beats) = rig.exchange.bounce_out.lock().unwrap().take().unwrap();
        assert_eq!((audio.len(), beats), (96_000, 4.0));
    }

    #[test]
    fn the_octave_pedal_halves_and_doubles_the_pitch() {
        let input = sine(220.0, RATE, 48_000, 0.5);
        for (octaves, want) in [(-1, 110.0f32), (1, 440.0)] {
            let mut o = Octaver::new(RATE);
            let mut x = input.clone();
            o.process(&mut x, octaves, 1.0);
            let got = heard(&x);
            assert!(
                (got / want - 1.0).abs() < 0.03,
                "{octaves} octaves: heard {got} Hz, wanted {want}"
            );
        }
        // Dry at mix 0.
        let mut o = Octaver::new(RATE);
        let mut x = input.clone();
        o.process(&mut x, -1, 0.0);
        assert_eq!(x, input);
    }

    #[test]
    fn the_tone_stack_is_flat_at_five_and_the_bass_lifts_the_lows() {
        let reg = ControlRegistry::new();
        let mut rig = GuitarRig::new(&reg, GROUP, RATE);
        rig.update_filters();
        for f in [80.0, 425.0, 3000.0] {
            let total: f64 = rig.tone.iter().map(|b| b.magnitude_db(RATE, f)).sum();
            assert!(total.abs() < 0.01, "{f} Hz: {total} dB");
        }
        reg.get(GROUP, "guitar_bass").unwrap().set(10.0);
        rig.update_filters();
        assert!(rig.tone[0].magnitude_db(RATE, 60.0) > 8.0);
        assert!(rig.tone[0].magnitude_db(RATE, 5000.0).abs() < 0.5);
    }
}

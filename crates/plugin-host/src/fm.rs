//! openDJ FM: a built-in DX7-style synth with eight macros instead of an
//! operator editor (openspec/changes/add-fm-synth).
//!
//! The voice is Plaits 1.2's 6-operator voice from `mi-plaits-dsp` (MIT):
//! DX7 algorithms, envelopes, keyboard and velocity scaling, LFO and .syx
//! unpacking. Its three banks of 32 DX7-format patches are the factory
//! presets. This file adds what a deck needs on top: polyphony, MIDI, the
//! macros, a little post-processing, and presets and state.

use std::sync::{Arc, Mutex, OnceLock};

use mi_plaits_dsp::engine2::six_op_engine::FmVoice;
use mi_plaits_dsp::fm::algorithms::Algorithms;
use mi_plaits_dsp::fm::patch::{Patch, SYX_SIZE};
use mi_plaits_dsp::resources::sysex::{SYX_BANK_0, SYX_BANK_1, SYX_BANK_2};

use crate::client::Transport;
use crate::effects::{Effect, Info, Loaded, MainThread, Param};
use crate::shm::{Midi, CHANNELS};

/// The id openDJ FM goes by in the plugin list.
pub const ID: &str = "opendj-fm";
pub const NAME: &str = "openDJ FM";

/// Voices that can sound at once.
const VOICES: usize = 8;
/// Frames rendered at a time: notes start on these boundaries and the
/// envelopes step once per block (about 0.7 ms at 48 kHz).
const BLOCK: usize = 32;
/// Each voice's share of the output: a four-note chord peaks near full
/// scale before the soft clip.
const VOICE_GAIN: f32 = 0.12;
/// Pitch bend range, in semitones.
const BEND: f32 = 2.0;

/// The macros, in knob order, with their defaults.
pub const MACROS: [(&str, f32); 8] = [
    ("Brightness", 0.5),
    ("Envelope", 0.5),
    ("Attack", 0.0),
    ("Release", 0.0),
    ("Vibrato", 0.0),
    ("Spread", 0.3),
    ("Tone", 1.0),
    ("Velocity", 0.7),
];

/// The factory banks, as Plaits orders them: basses and synths, keys and
/// percussion, organs, pads, strings and brass.
const BANKS: [&[u8; 4096]; 3] = [&SYX_BANK_0, &SYX_BANK_1, &SYX_BANK_2];

/// What the synth reports after each block (see [`Effect::readout`]): the
/// algorithm playing (1 to 32), then how bright each operator glows now,
/// operator 1 first, 0 to 1.
pub const READOUT: usize = 7;

/// The 32 DX7 algorithms as Plaits encodes them (MIT, Emilie Gillet), one
/// byte per operator, operator 6 first: bits 0-1 the buffer it writes (0 is
/// the output), bit 2 adds to it rather than replacing it, bits 4-5 the
/// buffer it reads its modulation from (0 none, 3 feedback), bit 6 the
/// feedback's source.
const OPCODES: [[u8; 6]; 32] = [
    [0x71, 0x11, 0x11, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x11, 0x14, 0x71, 0x14],
    [0x71, 0x11, 0x14, 0x01, 0x11, 0x14],
    [0x31, 0x11, 0x54, 0x01, 0x11, 0x14],
    [0x71, 0x14, 0x01, 0x14, 0x01, 0x14],
    [0x31, 0x54, 0x01, 0x14, 0x01, 0x14],
    [0x71, 0x11, 0x05, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x75, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x05, 0x14, 0x71, 0x14],
    [0x01, 0x05, 0x14, 0x71, 0x11, 0x14],
    [0x71, 0x05, 0x14, 0x01, 0x11, 0x14],
    [0x01, 0x05, 0x05, 0x14, 0x71, 0x14],
    [0x71, 0x05, 0x05, 0x14, 0x01, 0x14],
    [0x71, 0x05, 0x11, 0x14, 0x01, 0x14],
    [0x01, 0x05, 0x11, 0x14, 0x71, 0x14],
    [0x71, 0x11, 0x02, 0x25, 0x05, 0x14],
    [0x01, 0x11, 0x02, 0x25, 0x75, 0x14],
    [0x01, 0x11, 0x11, 0x75, 0x05, 0x14],
    [0x71, 0x14, 0x14, 0x01, 0x11, 0x14],
    [0x01, 0x05, 0x14, 0x71, 0x14, 0x14],
    [0x01, 0x14, 0x14, 0x71, 0x14, 0x14],
    [0x71, 0x14, 0x14, 0x14, 0x01, 0x14],
    [0x71, 0x14, 0x14, 0x01, 0x14, 0x04],
    [0x71, 0x14, 0x14, 0x14, 0x04, 0x04],
    [0x71, 0x14, 0x14, 0x04, 0x04, 0x04],
    [0x71, 0x05, 0x14, 0x01, 0x14, 0x04],
    [0x01, 0x05, 0x14, 0x71, 0x14, 0x04],
    [0x04, 0x71, 0x11, 0x14, 0x01, 0x14],
    [0x71, 0x14, 0x01, 0x14, 0x04, 0x04],
    [0x04, 0x71, 0x11, 0x14, 0x04, 0x04],
    [0x71, 0x14, 0x04, 0x04, 0x04, 0x04],
    [0x74, 0x04, 0x04, 0x04, 0x04, 0x04],
];

/// How an algorithm wires the six operators, numbered 1 to 6 as on a DX7.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wiring {
    /// The operators heard (the carriers), lowest first.
    pub carriers: Vec<u8>,
    /// `(from, to)`: operator `from` modulates operator `to`.
    pub links: Vec<(u8, u8)>,
    /// `(from, to)`: the feedback loop, from `from` back into `to` (the
    /// same operator for a loop on itself).
    pub feedback: (u8, u8),
}

/// The wiring of algorithm `n` (1 to 32; others give algorithm 1's).
pub fn wiring(n: usize) -> Wiring {
    let ops = OPCODES[n.clamp(1, 32) - 1];
    let mut buffers: [Vec<u8>; 4] = Default::default();
    let mut w = Wiring::default();
    for (i, code) in ops.iter().enumerate() {
        let op = 6 - i as u8;
        if code & 0x40 != 0 {
            w.feedback.0 = op;
        }
        match (code >> 4) & 3 {
            0 => {}
            3 => w.feedback.1 = op,
            from => w
                .links
                .extend(buffers[from as usize].iter().map(|&m| (m, op))),
        }
        let to = (code & 3) as usize;
        if to == 0 {
            w.carriers.push(op);
        } else if code & 4 != 0 {
            buffers[to].push(op);
        } else {
            buffers[to] = vec![op];
        }
    }
    w.carriers.sort_unstable();
    w
}

/// A packed DX7 voice (the 128 bytes a cartridge holds per voice).
pub type Voice = [u8; SYX_SIZE];

/// A patch's name, from its packed voice.
pub fn voice_name(v: &Voice) -> String {
    String::from_utf8_lossy(&v[118..128])
        .trim_end()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Factory voice `n` (0..96).
pub fn factory_voice(n: usize) -> Option<Voice> {
    let bank = BANKS.get(n / 32)?;
    let at = (n % 32) * SYX_SIZE;
    bank[at..at + SYX_SIZE].try_into().ok()
}

/// The factory presets as (name, reference), the reference being what
/// [`MainThread::load_preset`] takes: `factory:<n>`.
pub fn presets() -> Vec<(String, String)> {
    (0..BANKS.len() * 32)
        .filter_map(|n| Some((voice_name(&factory_voice(n)?), format!("factory:{n}"))))
        .collect()
}

/// Each factory preset's sound type, as the preset browser's type tags
/// name them (mallets and bells count as Pluck, organs as Keys).
const FACTORY_TYPES: [&str; 96] = [
    // Bass and Synth.
    "Bass", "Bass", "Bass", "Bass", "Bass", "Bass", "Bass", "Bass", "Bass", "Bass", "Bass", "Pluck",
    "Lead", "Lead", "Lead", "Lead", "Brass", "FX", "FX", "Lead", "FX", "FX", "FX", "Pad", "Pad",
    "Pad", "Pad", "Pad", "Pad", "Pad", "Arp", "Pluck", // Keys and Mallets.
    "Keys", "Keys", "Keys", "Keys", "Keys", "Keys", "Keys", "Keys", "Keys", "Keys", "Keys",
    "Pluck", "Pluck", "Pluck", "Keys", "Keys", "Pluck", "Pluck", "Pluck", "Pluck", "Pluck",
    "Pluck", "Pluck", "FX", "Drums", "Drums", "Drums", "Drums", "Drums", "Drums", "Drums", "Drums",
    // Organ, Pad and Orchestra.
    "Keys", "Keys", "Keys", "Keys", "Keys", "Keys", "Keys", "Keys", "Pad", "Pad", "Pad", "Pad",
    "Pad", "Pad", "Pad", "Pad", "Pad", "Pad", "Pad", "Pad", "Pad", "Pad", "Pad", "Strings",
    "Strings", "Strings", "Strings", "Strings", "Strings", "Brass", "Brass", "Brass",
];

/// The sound type of the factory preset `reference` names ("factory:32"
/// is Keys), for the preset browser's type tags.
pub fn preset_type(reference: &str) -> Option<&'static str> {
    let n: usize = reference.strip_prefix("factory:")?.parse().ok()?;
    FACTORY_TYPES.get(n).copied()
}

/// The voices in a .syx file: a 32-voice cartridge (4104 bytes with its
/// SysEx frame, or 4096 bare) or a single voice in the DX7's unpacked
/// 155-byte form (163 with its frame).
pub fn read_syx(bytes: &[u8]) -> Result<Vec<Voice>, String> {
    let body = match bytes {
        // F0 43 0n 09 20 00 <4096> checksum F7
        [0xF0, 0x43, _, 0x09, 0x20, 0x00, rest @ ..] if rest.len() >= 4096 => &rest[..4096],
        [0xF0, 0x43, _, 0x00, 0x01, 0x1B, rest @ ..] if rest.len() >= 155 => {
            return Ok(vec![pack_single(&rest[..155])]);
        }
        b if b.len() == 4096 => b,
        _ => return Err("not a DX7 cartridge or voice".into()),
    };
    Ok(body.as_chunks::<SYX_SIZE>().0.to_vec())
}

/// Packs a single voice from the DX7's 155-byte unpacked form into the
/// 128-byte cartridge form [`Patch::unpack`] reads.
fn pack_single(u: &[u8]) -> Voice {
    let mut p = [0u8; SYX_SIZE];
    // Operators are stored 6 first, 21 bytes each unpacked, 17 packed.
    for op in 0..6 {
        let s = &u[op * 21..op * 21 + 21];
        let d = &mut p[op * 17..op * 17 + 17];
        d[..11].copy_from_slice(&s[..11]);
        d[11] = (s[11] & 3) | ((s[12] & 3) << 2);
        d[12] = (s[13] & 7) | ((s[20] & 15) << 3);
        d[13] = (s[14] & 3) | ((s[15] & 7) << 2);
        d[14] = s[16];
        d[15] = (s[17] & 1) | ((s[18] & 31) << 1);
        d[16] = s[19];
    }
    let g = &u[126..155];
    p[102..110].copy_from_slice(&g[..8]);
    p[110] = g[8] & 31;
    p[111] = (g[9] & 7) | ((g[10] & 1) << 3);
    p[112..116].copy_from_slice(&g[11..15]);
    p[116] = (g[15] & 1) | ((g[16] & 7) << 1) | ((g[17] & 7) << 4);
    p[117] = g[18];
    p[118..128].copy_from_slice(&g[19..29]);
    p
}

fn algorithms() -> &'static Algorithms<6, 32> {
    static A: OnceLock<Algorithms<6, 32>> = OnceLock::new();
    A.get_or_init(|| {
        let mut a = Algorithms::new();
        a.init();
        a
    })
}

fn patch(v: &Voice) -> Patch {
    let mut p = Patch::new();
    p.unpack(v);
    p
}

/// A voice handed from the main thread to the audio thread.
#[derive(Default)]
struct Shared {
    next: Option<Voice>,
}

/// One sounding note.
struct Slot {
    fm: FmVoice<'static>,
    /// The key it plays, while it plays one.
    key: Option<u8>,
    /// Held by the key (or the sustain pedal).
    gate: bool,
    held_by_pedal: bool,
    velocity: f32,
    /// When it started, for stealing the oldest.
    age: u64,
    /// The outer envelope: level now, and whether it is fading out after
    /// the key let go (Release above 0).
    level: f32,
    fading: bool,
    /// Attack: rises from 0 to 1 over the Attack time from the note's start.
    ramp: f32,
    /// Blocks it has been quiet after its gate closed.
    quiet: u32,
}

/// The audio half.
pub struct Synth {
    shared: Arc<Mutex<Shared>>,
    patch: Patch,
    slots: Vec<Slot>,
    clock: u64,
    sample_rate: f32,
    pedal: bool,
    bend: f32,
    wheel: f32,
    vib_phase: f32,
    mono: [f32; BLOCK],
    /// Spread's chorus: a short stereo-modulated delay line.
    line: Vec<f32>,
    write: usize,
    chorus_phase: f32,
    /// Tone's one-pole low-pass state.
    lp: [f32; 2],
    /// How loud it played lately, for the operators' glow.
    loud: f32,
    readout: [f32; READOUT],
}

impl Synth {
    fn new(sample_rate: f32, voice: &Voice, shared: Arc<Mutex<Shared>>) -> Self {
        let patch = patch(voice);
        let slots = (0..VOICES)
            .map(|_| {
                let mut fm = FmVoice::new(BLOCK);
                fm.init(algorithms(), sample_rate);
                fm.load_patch(Some(patch.clone()));
                Slot {
                    fm,
                    key: None,
                    gate: false,
                    held_by_pedal: false,
                    velocity: 0.0,
                    age: 0,
                    level: 0.0,
                    fading: false,
                    ramp: 1.0,
                    quiet: u32::MAX,
                }
            })
            .collect();
        Self {
            shared,
            patch,
            slots,
            clock: 0,
            sample_rate,
            pedal: false,
            bend: 0.0,
            wheel: 0.0,
            vib_phase: 0.0,
            mono: [0.0; BLOCK],
            line: vec![0.0; (sample_rate * 0.05) as usize + 2],
            write: 0,
            chorus_phase: 0.0,
            lp: [0.0; 2],
            loud: 0.0,
            readout: [0.0; READOUT],
        }
    }

    fn note_on(&mut self, key: u8, velocity: f32) {
        self.clock += 1;
        // The same key again, else a free voice, else the oldest.
        let i = self
            .slots
            .iter()
            .position(|s| s.key == Some(key))
            .or_else(|| self.slots.iter().position(|s| s.key.is_none()))
            .unwrap_or_else(|| {
                (0..VOICES)
                    .min_by_key(|&i| (self.slots[i].gate as u8, self.slots[i].age))
                    .unwrap_or(0)
            });
        let s = &mut self.slots[i];
        // A voice still sounding goes on from its level (the envelopes
        // restart from where they are), so a stolen or repeated note
        // doesn't click.
        let sounding = s.key.is_some();
        s.key = Some(key);
        // A retrigger: the gate closes for a block first so the envelopes
        // start again.
        if s.gate {
            s.gate = false;
            s.fm.mutable_parameters().gate = false;
        }
        s.gate = true;
        s.held_by_pedal = false;
        s.velocity = velocity;
        s.age = self.clock;
        s.ramp = if sounding { s.level.min(s.ramp) } else { 0.0 };
        s.level = 1.0;
        s.fading = false;
        s.quiet = 0;
        s.fm.load_patch(Some(self.patch.clone()));
        s.fm.mutable_lfo().reset();
    }

    fn note_off(&mut self, key: u8) {
        let pedal = self.pedal;
        for s in self
            .slots
            .iter_mut()
            .filter(|s| s.key == Some(key) && s.gate)
        {
            if pedal {
                s.held_by_pedal = true;
            } else {
                s.gate = false;
            }
        }
    }

    fn take_event(&mut self, e: &Midi) {
        if let Some((_, key, v)) = e.as_note_on() {
            self.note_on(key, v);
        } else if let Some((_, key)) = e.as_note_off() {
            self.note_off(key);
        } else {
            match (e.data[0] & 0xf0, e.data[1]) {
                (0xE0, lsb) => {
                    let v = ((e.data[2] as i32) << 7 | lsb as i32) - 8192;
                    self.bend = v as f32 / 8192.0 * BEND;
                }
                (0xB0, 1) => self.wheel = e.data[2] as f32 / 127.0,
                (0xB0, 64) => {
                    self.pedal = e.data[2] >= 64;
                    if !self.pedal {
                        for s in self.slots.iter_mut().filter(|s| s.held_by_pedal) {
                            s.held_by_pedal = false;
                            s.gate = false;
                        }
                    }
                }
                // All notes off, all sound off.
                (0xB0, 120 | 123) => {
                    for s in &mut self.slots {
                        s.gate = false;
                        s.held_by_pedal = false;
                        if e.data[1] == 120 {
                            s.key = None;
                            s.level = 0.0;
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Renders `n` (up to [`BLOCK`]) frames into `l` and `r`, adding.
    fn render(&mut self, m: &[f32; 8], l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let dt = n as f32 / self.sample_rate;
        // Vibrato: 5.5 Hz, up to half a semitone, the mod wheel adding more.
        self.vib_phase = (self.vib_phase + 5.5 * dt).fract();
        let depth = (m[4] + self.wheel).min(1.0) * 0.5 / 12.0;
        let vibrato = (self.vib_phase * std::f32::consts::TAU).sin() * depth;
        let attack = 0.002 + 2.0 * m[2] * m[2];
        let release = 4.0 * m[3] * m[3];
        let mono = &mut self.mono[..n];
        mono.fill(0.0);
        let mut tmp = [0.0f32; BLOCK];
        for s in &mut self.slots {
            if s.key.is_none() {
                continue;
            }
            // Release above 0: the key's gate stays open while the outer
            // level fades, so the tail is the sustained sound fading out.
            let gate = if release > 0.0 && !s.gate && s.level > 0.0 {
                s.fading = true;
                s.level -= dt / release;
                if s.level <= 0.0 {
                    s.level = 0.0;
                    false
                } else {
                    true
                }
            } else {
                s.gate
            };
            let p = s.fm.mutable_parameters();
            p.gate = gate;
            p.sustain = false;
            p.note = s.key.unwrap_or(60) as f32 + self.bend;
            // Velocity: how much it matters.
            p.velocity = 0.8 + (s.velocity - 0.8) * m[7];
            p.brightness = m[0];
            p.envelope_control = m[1];
            s.fm.mutable_lfo().step(n as f32);
            let (pm, am) = (s.fm.lfo().pitch_mod(), s.fm.lfo().amp_mod());
            s.fm.set_modulations(pm + vibrato, am);
            let out = &mut tmp[..n];
            out.fill(0.0);
            s.fm.render(out);
            s.ramp = (s.ramp + dt / attack).min(1.0);
            let g = s.level.min(s.ramp) * VOICE_GAIN;
            let mut peak = 0.0f32;
            for (y, x) in mono.iter_mut().zip(out.iter()) {
                *y += x * g;
                peak = peak.max(x.abs());
            }
            if !gate {
                if peak < 1e-4 {
                    s.quiet = s.quiet.saturating_add(1);
                }
                // About 50 ms of silence after the gate: the voice is free.
                if s.quiet > (0.05 * self.sample_rate / BLOCK as f32) as u32 {
                    s.key = None;
                    s.fading = false;
                }
            }
        }
        // Spread: a chorus, its two taps drifting in opposite directions.
        let len = self.line.len();
        let rate = 0.6 / self.sample_rate;
        // Tone: one-pole low-pass from 400 Hz up to fully open.
        let hz = 400.0 * (50.0f32).powf(m[6]);
        let k = 1.0 - (-std::f32::consts::TAU * hz / self.sample_rate).exp();
        for i in 0..n {
            let x = soft_clip(mono[i]);
            self.line[self.write] = x;
            self.chorus_phase = (self.chorus_phase + rate).fract();
            let sweep = (self.chorus_phase * std::f32::consts::TAU).sin();
            let base = 0.012 * self.sample_rate;
            let swing = 0.004 * self.sample_rate;
            let tap = |d: f32| {
                let pos = (self.write as f32 - d).rem_euclid(len as f32);
                let i0 = pos as usize;
                let fr = pos - i0 as f32;
                self.line[i0] * (1.0 - fr) + self.line[(i0 + 1) % len] * fr
            };
            let wl = tap(base + swing * sweep);
            let wr = tap(base - swing * sweep);
            self.write = (self.write + 1) % len;
            let wet = m[5] * 0.7;
            let y = [
                x * (1.0 - 0.5 * wet) + wl * wet,
                x * (1.0 - 0.5 * wet) + wr * wet,
            ];
            for (lp, y) in self.lp.iter_mut().zip(y) {
                *lp += k * (y - *lp);
            }
            l[i] += if m[6] >= 0.999 { y[0] } else { self.lp[0] };
            r[i] += if m[6] >= 0.999 { y[1] } else { self.lp[1] };
        }
    }
}

fn soft_clip(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

impl Effect for Synth {
    fn process(
        &mut self,
        _input: [&[f32]; CHANNELS],
        output: [&mut [f32]; CHANNELS],
        params: &[f32],
        _transport: &Transport,
        events: &[Midi],
    ) {
        if let Ok(mut s) = self.shared.try_lock() {
            if let Some(v) = s.next.take() {
                self.patch = patch(&v);
            }
        }
        let m: [f32; 8] = std::array::from_fn(|i| params.get(i).copied().unwrap_or(MACROS[i].1));
        let [l, r] = output;
        self.play(events, &m, l, r);
    }

    fn readout(&self) -> &[f32] {
        &self.readout
    }
}

impl Synth {
    /// openDJ FM run in the calling process rather than a helper: the
    /// studio's own FM instrument, playing `voice`.
    pub fn standalone(sample_rate: f32, voice: &Voice) -> Synth {
        Synth::new(sample_rate, voice, Arc::new(Mutex::new(Shared::default())))
    }

    /// Plays `voice` from the next note.
    pub fn set_voice(&mut self, voice: &Voice) {
        self.patch = patch(voice);
    }

    /// Plays `events` (frames from the block's start) into `l` and `r`,
    /// replacing what they held, with the macros `m` (0..1, in
    /// [`MACROS`] order).
    pub fn play(&mut self, events: &[Midi], m: &[f32; 8], l: &mut [f32], r: &mut [f32]) {
        let m: [f32; 8] = std::array::from_fn(|i| m[i].clamp(0.0, 1.0));
        l.fill(0.0);
        r.fill(0.0);
        let mut next = events.iter().peekable();
        let mut at = 0;
        while at < l.len() {
            while let Some(e) = next.next_if(|e| (e.frame as usize) <= at) {
                self.take_event(e);
            }
            let end = (at + BLOCK).min(l.len());
            // Stop the block at the next event, so a note starts on time.
            let end = next
                .peek()
                .map_or(end, |e| (e.frame as usize).clamp(at + 1, end));
            let (bl, br) = (&mut l[at..end], &mut r[at..end]);
            self.render(&m, bl, br);
            at = end;
        }
        for e in next {
            self.take_event(e);
        }
        self.report(&m, l, r);
    }
}

impl Synth {
    /// The algorithm and each operator's glow: its output level in the
    /// patch, scaled by how loud the synth plays now (it rises at once and
    /// falls over about a third of a second). Brightness turns the
    /// modulators up or down, as it does in the sound.
    fn report(&mut self, m: &[f32; 8], l: &[f32], r: &[f32]) {
        let peak = l.iter().chain(r).fold(0.0f32, |p, x| p.max(x.abs()));
        let fall = (-(l.len() as f32) / (0.3 * self.sample_rate)).exp();
        self.loud = peak.max(self.loud * fall);
        let loud = (self.loud / 0.4).min(1.0);
        let algorithm = (self.patch.algorithm as usize).min(31);
        self.readout[0] = (algorithm + 1) as f32;
        for (i, op) in self.patch.op.iter().enumerate() {
            // A carrier writes to the output (buffer 0).
            let tilt = if OPCODES[algorithm][i] & 3 == 0 {
                1.0
            } else {
                0.5 + m[0]
            };
            self.readout[6 - i] = (loud * op.level as f32 / 99.0 * tilt).min(1.0);
        }
    }
}

/// The main-thread half: the voice playing now, for presets and state.
pub struct Main {
    shared: Arc<Mutex<Shared>>,
    voice: Voice,
}

impl Main {
    fn set(&mut self, v: Voice) {
        self.voice = v;
        if let Ok(mut s) = self.shared.lock() {
            s.next = Some(v);
        }
    }
}

impl MainThread for Main {
    fn idle(&mut self) {}

    /// The state is the packed voice: 128 bytes, as in a cartridge.
    fn save_state(&mut self) -> Result<Vec<u8>, String> {
        Ok(self.voice.to_vec())
    }

    fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        let v: Voice = data
            .get(..SYX_SIZE)
            .and_then(|d| d.try_into().ok())
            .ok_or("not an openDJ FM sound")?;
        self.set(v);
        Ok(())
    }

    fn load_preset(&mut self, reference: &str) -> Result<(), String> {
        let n: usize = reference
            .strip_prefix("factory:")
            .and_then(|n| n.parse().ok())
            .ok_or("not an openDJ FM preset")?;
        self.set(factory_voice(n).ok_or("no such preset")?);
        Ok(())
    }
}

/// The parameters: the eight macros, 0..1.
fn params() -> Vec<Param> {
    MACROS
        .iter()
        .enumerate()
        .map(|(i, (name, default))| Param {
            id: i as u32,
            name: (*name).into(),
            min: 0.0,
            max: 1.0,
            default: *default as f64,
            value: *default as f64,
        })
        .collect()
}

/// Loads openDJ FM, playing factory voice 32 (E.PIANO 1) until a preset or
/// state says otherwise.
pub fn load(sample_rate: u32) -> Loaded {
    let shared = Arc::new(Mutex::new(Shared::default()));
    let voice = factory_voice(32).unwrap_or([0; SYX_SIZE]);
    let params = params();
    Loaded {
        effect: Box::new(Synth::new(sample_rate as f32, &voice, shared.clone())),
        main: Some(Box::new(Main { shared, voice })),
        info: Info {
            name: NAME.into(),
            all: params.iter().map(|p| (p.id, p.name.clone())).collect(),
            params,
            pages: vec!["Macros".into()],
            latency: 0,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(synth: &mut Synth, frames: usize, events: &[Midi], m: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let mut l = vec![0.0; frames];
        let mut r = vec![0.0; frames];
        let input = vec![0.0; frames];
        synth.process(
            [&input, &input],
            [&mut l, &mut r],
            m,
            &Transport::default(),
            events,
        );
        (l, r)
    }

    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
    }

    fn defaults() -> Vec<f32> {
        MACROS.iter().map(|m| m.1).collect()
    }

    fn synth() -> Synth {
        let v = factory_voice(32).unwrap();
        Synth::new(48_000.0, &v, Arc::default())
    }

    #[test]
    fn factory_presets_have_names() {
        let p = presets();
        assert_eq!(p.len(), 96);
        assert!(p.iter().any(|(n, r)| n == "E.PIANO 1" && r == "factory:32"));
        assert!(p.iter().all(|(n, _)| !n.is_empty()));
        assert_eq!(preset_type("factory:0"), Some("Bass"));
        assert_eq!(preset_type("factory:32"), Some("Keys"));
        assert_eq!(preset_type("factory:95"), Some("Brass"));
    }

    #[test]
    fn a_note_sounds_and_stops() {
        let mut s = synth();
        let m = defaults();
        let (l, r) = run(&mut s, 4800, &[Midi::note_on(0, 0, 60, 100)], &m);
        // The patch takes a block to set up; then it plays.
        assert!(rms(&l[480..]) > 0.005, "plays: {}", rms(&l[480..]));
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
        run(&mut s, 480, &[Midi::note_off(0, 0, 60)], &m);
        // E.PIANO 1 rings out in about a second or two.
        let mut tail = 0.0;
        for _ in 0..100 {
            tail = rms(&run(&mut s, 4800, &[], &m).0);
        }
        assert!(tail < 1e-3, "rings out: {tail}");
        assert!(s.slots.iter().all(|v| v.key.is_none()));
    }

    #[test]
    fn wiring_matches_the_dx7_algorithms() {
        // 1: 2 into 1, 6 into 5 into 4 into 3, feedback on 6.
        let w = wiring(1);
        assert_eq!(w.carriers, vec![1, 3]);
        let mut links = w.links.clone();
        links.sort_unstable();
        assert_eq!(links, vec![(2, 1), (4, 3), (5, 4), (6, 5)]);
        assert_eq!(w.feedback, (6, 6));
        // 4: the loop runs from 4 back into 6.
        assert_eq!(wiring(4).feedback, (4, 6));
        // 32: six carriers, nothing modulated.
        let w = wiring(32);
        assert_eq!(w.carriers, vec![1, 2, 3, 4, 5, 6]);
        assert!(w.links.is_empty());
        for n in 1..=32 {
            let w = wiring(n);
            assert!(!w.carriers.is_empty(), "algorithm {n}");
            assert!(w
                .links
                .iter()
                .all(|&(f, t)| f != t && (1..=6).contains(&f) && (1..=6).contains(&t)));
        }
    }

    #[test]
    fn the_readout_names_the_algorithm_and_glows_while_playing() {
        let mut s = synth();
        let m = defaults();
        run(&mut s, 480, &[], &m);
        assert_eq!(s.readout().len(), READOUT);
        // E.PIANO 1 is algorithm 5.
        assert_eq!(s.readout()[0], 5.0);
        assert!(s.readout()[1..].iter().all(|&g| g == 0.0));
        run(&mut s, 4800, &[Midi::note_on(0, 0, 60, 100)], &m);
        let r = s.readout();
        assert!(r[1..].iter().any(|&g| g > 0.1), "glows: {r:?}");
        assert!(r[1..].iter().all(|&g| (0.0..=1.0).contains(&g)));
    }

    #[test]
    fn brightness_adds_overtones() {
        // Zero crossings rise with brighter modulators.
        let crossings = |b: f32| {
            let mut s = synth();
            let mut m = defaults();
            m[0] = b;
            m[5] = 0.0;
            let (l, _) = run(&mut s, 9600, &[Midi::note_on(0, 0, 48, 100)], &m);
            l[2400..]
                .windows(2)
                .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
                .count()
        };
        assert!(crossings(0.9) > crossings(0.1));
    }

    #[test]
    fn more_notes_than_voices_steal_the_oldest() {
        let mut s = synth();
        let notes: Vec<Midi> = (0..10)
            .map(|k| Midi::note_on(k * 10, 0, 50 + k as u8, 100))
            .collect();
        run(&mut s, 480, &notes, &defaults());
        let keys: Vec<u8> = s.slots.iter().filter_map(|v| v.key).collect();
        assert_eq!(keys.len(), VOICES);
        assert!(!keys.contains(&50) && !keys.contains(&51));
        assert!(keys.contains(&59));
    }

    #[test]
    fn presets_and_state_switch_the_voice() {
        let Loaded { main, .. } = load(48_000);
        let mut main = main.unwrap();
        main.load_preset("factory:0").unwrap();
        let state = main.save_state().unwrap();
        assert_eq!(voice_name(state[..].try_into().unwrap()), "SOLID BASS");
        main.load_state(&factory_voice(95).unwrap()).unwrap();
        assert_eq!(
            voice_name(main.save_state().unwrap()[..].try_into().unwrap()),
            "BR TRUMPET"
        );
        assert!(main.load_preset("factory:999").is_err());
    }

    #[test]
    fn cartridges_read_with_and_without_their_frame() {
        let mut cart = vec![0xF0, 0x43, 0x00, 0x09, 0x20, 0x00];
        cart.extend_from_slice(&SYX_BANK_1);
        cart.extend_from_slice(&[0x00, 0xF7]);
        let voices = read_syx(&cart).unwrap();
        assert_eq!(voices.len(), 32);
        assert_eq!(voice_name(&voices[0]), "E.PIANO 1");
        assert_eq!(read_syx(&SYX_BANK_0).unwrap().len(), 32);
        assert!(read_syx(&[1, 2, 3]).is_err());
    }

    /// Writes a short demo of some factory presets to `OPENDJ_FM_DEMO`
    /// (a .wav path): `cargo test -p opendj-plugin-host fm::tests::demo -- --ignored`.
    #[test]
    #[ignore]
    fn demo() {
        let Some(path) = std::env::var_os("OPENDJ_FM_DEMO") else {
            return;
        };
        let sr = 48_000usize;
        let mut out: Vec<f32> = Vec::new();
        // E.PIANO 1, SOLID BASS, BELLS, M1 PADS, BRASS 1: a chord or a riff each.
        for (preset, notes) in [
            (32usize, &[48u8, 55, 60, 64][..]),
            (0, &[36, 36, 43, 34][..]),
            (53, &[72, 76, 79, 84][..]),
            (75, &[53, 57, 60, 64][..]),
            (93, &[60, 64, 67][..]),
        ] {
            let mut s = Synth::new(sr as f32, &factory_voice(preset).unwrap(), Arc::default());
            let m = defaults();
            for (i, &k) in notes.iter().enumerate() {
                let on = [Midi::note_on(0, 0, k, 100)];
                let (l, r) = run(&mut s, sr / 2, &on, &m);
                out.extend(l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]));
                if i % 2 == 1 || preset == 0 {
                    run(&mut s, 0, &[Midi::note_off(0, 0, k)], &m);
                }
            }
            for k in notes {
                run(&mut s, 0, &[Midi::note_off(0, 0, *k)], &m);
            }
            let (l, r) = run(&mut s, sr, &[], &m);
            out.extend(l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]));
        }
        let data: Vec<u8> = out
            .iter()
            .flat_map(|x| ((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
            .collect();
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&(sr as u32).to_le_bytes());
        wav.extend_from_slice(&(sr as u32 * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
        wav.extend_from_slice(&data);
        std::fs::write(path, wav).unwrap();
    }
}

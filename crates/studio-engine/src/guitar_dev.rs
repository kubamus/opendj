//! Amp and Cab: the guitar rig's amp capture and cabinet as devices on a
//! Session or Studio track (see [`opendj_engine::guitar`]), so a guitar on
//! a track, or any sound, can go through them.
//!
//! - **Amp** plays a `.nam` capture with an input level before it, a
//!   Bass, Middle and Treble tone stack after it and an output level.
//! - **Cab** plays a cabinet impulse response, then a low cut and a high
//!   cut, and an output level.
//!
//! Both work in mono (the two sides averaged) and put the result on both
//! sides. The file each plays is kept by path in the set; its contents
//! are read when the set loads (see `als::load_simplers`) or when a file
//! is picked, off the audio thread, and the device is made from them there
//! too ([`crate::devices::Device::new`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use opendj_engine::dsp::Biquad;
use opendj_engine::guitar::{Amp, Cab, CAB_BLOCK, CHUNK};

use crate::devices::{Param, Unit};

/// The tone stack's frequencies, as the guitar rig's.
const BASS_HZ: f64 = 150.0;
const MIDDLE_HZ: f64 = 425.0;
const TREBLE_HZ: f64 = 1800.0;
/// The cuts' off positions.
const LOW_CUT_OFF: f32 = 20.0;
const HIGH_CUT_OFF: f32 = 20_000.0;

fn gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

pub(crate) fn stem(p: &Option<PathBuf>) -> Option<String> {
    p.as_ref()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AmpSettings {
    /// The `.nam` capture.
    pub path: Option<PathBuf>,
    pub input_db: f32,
    /// The tone stack, dB each.
    pub bass_db: f32,
    pub middle_db: f32,
    pub treble_db: f32,
    pub output_db: f32,
    /// The capture's text, read from `path`.
    #[serde(skip)]
    pub capture: Option<Arc<String>>,
}

impl Default for AmpSettings {
    fn default() -> Self {
        Self {
            path: None,
            input_db: 0.0,
            bass_db: 0.0,
            middle_db: 0.0,
            treble_db: 0.0,
            output_db: 0.0,
            capture: None,
        }
    }
}

impl AmpSettings {
    pub fn summary(&self) -> String {
        match stem(&self.path) {
            Some(name) => format!("{name} · in {:+.1} dB", self.input_db),
            None => "No capture: pick a .nam file".into(),
        }
    }

    pub(crate) fn params(&self) -> Vec<Param> {
        vec![
            Param::knob("Input", self.input_db, -24.0, 24.0, Unit::Db).bipolar(),
            Param::knob("Bass", self.bass_db, -10.0, 10.0, Unit::Db).bipolar(),
            Param::knob("Middle", self.middle_db, -10.0, 10.0, Unit::Db).bipolar(),
            Param::knob("Treble", self.treble_db, -10.0, 10.0, Unit::Db).bipolar(),
            Param::knob("Output", self.output_db, -24.0, 12.0, Unit::Db).bipolar(),
        ]
    }

    pub(crate) fn set(&mut self, i: usize, v: f32) {
        match i {
            0 => self.input_db = v.clamp(-24.0, 24.0),
            1 => self.bass_db = v.clamp(-10.0, 10.0),
            2 => self.middle_db = v.clamp(-10.0, 10.0),
            3 => self.treble_db = v.clamp(-10.0, 10.0),
            4 => self.output_db = v.clamp(-24.0, 12.0),
            _ => {}
        }
    }

    /// Plays the capture at `path` from now on (read here).
    pub fn pick(&mut self, path: &Path, rate: f64) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        // Checked here, so a bad file says so rather than playing dry.
        Amp::from_json(&text, rate)?;
        self.path = Some(path.to_path_buf());
        self.capture = Some(Arc::new(text));
        Ok(())
    }

    /// Reads the capture its path names, if not read yet.
    pub fn load(&mut self) -> Result<(), String> {
        if self.capture.is_some() {
            return Ok(());
        }
        let Some(path) = &self.path else {
            return Ok(());
        };
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        self.capture = Some(Arc::new(text));
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CabSettings {
    /// The impulse response.
    pub path: Option<PathBuf>,
    pub low_cut: f32,
    pub high_cut: f32,
    pub output_db: f32,
    /// The impulse response, mono, and its rate.
    #[serde(skip)]
    pub ir: Option<Arc<(Vec<f32>, f64)>>,
}

impl Default for CabSettings {
    fn default() -> Self {
        Self {
            path: None,
            low_cut: LOW_CUT_OFF,
            high_cut: HIGH_CUT_OFF,
            output_db: 0.0,
            ir: None,
        }
    }
}

/// An impulse response file, its sides averaged.
fn read_ir(path: &Path) -> Result<(Vec<f32>, f64), String> {
    let audio = opendj_engine::decode::decode(path)?;
    let ir: Vec<f32> = audio
        .decoded_chunks()
        .flat_map(|c| c.iter().map(|f| 0.5 * (f[0] + f[1])))
        .collect();
    Ok((ir, f64::from(audio.sample_rate)))
}

impl CabSettings {
    pub fn summary(&self) -> String {
        match stem(&self.path) {
            Some(name) => name,
            None => "No cabinet: pick an impulse response".into(),
        }
    }

    pub(crate) fn params(&self) -> Vec<Param> {
        vec![
            Param::knob("Low Cut", self.low_cut, LOW_CUT_OFF, 400.0, Unit::Hz).log(),
            Param::knob("High Cut", self.high_cut, 2000.0, HIGH_CUT_OFF, Unit::Hz).log(),
            Param::knob("Output", self.output_db, -24.0, 12.0, Unit::Db).bipolar(),
        ]
    }

    pub(crate) fn set(&mut self, i: usize, v: f32) {
        match i {
            0 => self.low_cut = v.clamp(LOW_CUT_OFF, 400.0),
            1 => self.high_cut = v.clamp(2000.0, HIGH_CUT_OFF),
            2 => self.output_db = v.clamp(-24.0, 12.0),
            _ => {}
        }
    }

    /// Plays the impulse response at `path` from now on (read here).
    pub fn pick(&mut self, path: &Path, rate: f64) -> Result<(), String> {
        let (ir, ir_rate) = read_ir(path)?;
        Cab::new(&ir, ir_rate, rate)?;
        self.path = Some(path.to_path_buf());
        self.ir = Some(Arc::new((ir, ir_rate)));
        Ok(())
    }

    /// Reads the impulse response its path names, if not read yet.
    pub fn load(&mut self) -> Result<(), String> {
        if self.ir.is_some() {
            return Ok(());
        }
        let Some(path) = &self.path else {
            return Ok(());
        };
        self.ir = Some(Arc::new(read_ir(path)?));
        Ok(())
    }
}

/// The Amp as the audio thread runs it.
pub struct AmpDevice {
    s: AmpSettings,
    rate: f64,
    amp: Option<Box<Amp>>,
    tone: [Biquad; 3],
    made_for: [f32; 3],
    mono: Vec<f32>,
}

impl AmpDevice {
    pub fn new(s: &AmpSettings, rate: f64) -> Self {
        let amp = s
            .capture
            .as_ref()
            .and_then(|text| Amp::from_json(text, rate).ok())
            .map(|(a, _)| Box::new(a));
        Self {
            s: s.clone(),
            rate,
            amp,
            tone: Default::default(),
            made_for: [f32::NAN; 3],
            mono: vec![0.0; CHUNK],
        }
    }

    pub fn set(&mut self, i: usize, v: f32) {
        self.s.set(i, v);
    }

    fn retune(&mut self) {
        let now = [self.s.bass_db, self.s.middle_db, self.s.treble_db];
        if now == self.made_for {
            return;
        }
        let r = self.rate;
        self.tone[0].set_low_shelf(r, BASS_HZ, 0.707, f64::from(now[0]));
        self.tone[1].set_peaking(r, MIDDLE_HZ, 0.7, f64::from(now[1]));
        self.tone[2].set_high_shelf(r, TREBLE_HZ, 0.707, f64::from(now[2]));
        self.made_for = now;
    }

    pub fn process(&mut self, buf: &mut [[f32; 2]]) {
        self.retune();
        let (input, output) = (gain(self.s.input_db), gain(self.s.output_db));
        for chunk in buf.chunks_mut(CHUNK) {
            let mono = &mut self.mono[..chunk.len()];
            for (m, f) in mono.iter_mut().zip(chunk.iter()) {
                *m = 0.5 * (f[0] + f[1]) * input;
            }
            if let Some(amp) = &mut self.amp {
                amp.process(mono);
            }
            for f in &mut self.tone {
                for m in mono.iter_mut() {
                    *m = f.process([*m, *m])[0];
                }
            }
            for (f, m) in chunk.iter_mut().zip(mono.iter()) {
                let v = m * output;
                *f = [v, v];
            }
        }
    }
}

/// The Cab as the audio thread runs it.
pub struct CabDevice {
    s: CabSettings,
    rate: f64,
    cab: Option<Box<Cab>>,
    cuts: [Biquad; 2],
    made_for: [f32; 2],
    mono: Vec<f32>,
}

impl CabDevice {
    pub fn new(s: &CabSettings, rate: f64) -> Self {
        let cab =
            s.ir.as_ref()
                .and_then(|ir| Cab::new(&ir.0, ir.1, rate).ok())
                .map(Box::new);
        Self {
            s: s.clone(),
            rate,
            cab,
            cuts: Default::default(),
            made_for: [f32::NAN; 2],
            mono: vec![0.0; CHUNK],
        }
    }

    pub fn set(&mut self, i: usize, v: f32) {
        self.s.set(i, v);
    }

    /// Frames the cabinet delays the sound by.
    pub fn latency(&self) -> usize {
        if self.cab.is_some() {
            CAB_BLOCK
        } else {
            0
        }
    }

    fn retune(&mut self) {
        let now = [self.s.low_cut, self.s.high_cut];
        if now == self.made_for {
            return;
        }
        let r = self.rate;
        self.cuts[0].set_highpass(r, f64::from(now[0]), 0.707);
        self.cuts[1].set_lowpass(r, f64::from(now[1]).min(r * 0.45), 0.707);
        self.made_for = now;
    }

    pub fn process(&mut self, buf: &mut [[f32; 2]]) {
        self.retune();
        let low = self.s.low_cut > LOW_CUT_OFF + 0.5;
        let high = self.s.high_cut < HIGH_CUT_OFF - 1.0;
        let output = gain(self.s.output_db);
        for chunk in buf.chunks_mut(CHUNK) {
            let mono = &mut self.mono[..chunk.len()];
            for (m, f) in mono.iter_mut().zip(chunk.iter()) {
                *m = 0.5 * (f[0] + f[1]);
            }
            if let Some(cab) = &mut self.cab {
                cab.process(mono);
            }
            for (f, on) in self.cuts.iter_mut().zip([low, high]) {
                if on {
                    for m in mono.iter_mut() {
                        *m = f.process([*m, *m])[0];
                    }
                }
            }
            for (f, m) in chunk.iter_mut().zip(mono.iter()) {
                let v = m * output;
                *f = [v, v];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::{Device, Settings};

    const RATE: f64 = 48_000.0;

    /// A one-cell LSTM capture whose output is `bias`, whatever it hears.
    fn constant_capture(bias: f32) -> String {
        let mut w = vec![0.0f32; 16];
        w[15] = bias;
        format!(
            r#"{{"version":"0.5.4","architecture":"LSTM",
            "config":{{"input_size":1,"hidden_size":1,"num_layers":1}},
            "weights":{w:?},"sample_rate":{RATE},
            "metadata":{{"name":"Test amp","gear_type":"amp"}}}}"#
        )
    }

    fn temp(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("opendj-ampcab-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn the_amp_plays_its_capture_on_both_sides_and_its_output_level() {
        let path = temp("amp.nam", constant_capture(0.25).as_bytes());
        let mut s = AmpSettings::default();
        s.pick(&path, RATE).unwrap();
        assert_eq!(s.summary(), "amp · in +0.0 dB");
        // The capture's DC blocker takes its constant away over time:
        // look early.
        let mut d = Device::new(&Settings::Amp(s.clone()), RATE);
        let mut buf = vec![[0.1f32, -0.3]; 64];
        d.process(&mut buf, 120.0);
        let [l, r] = buf[10];
        assert_eq!(l, r);
        assert!((l - 0.25).abs() < 0.02, "{l}");
        // Output +6 dB: twice as loud.
        let mut louder = s.clone();
        louder.set(4, 6.0206);
        let mut d = Device::new(&Settings::Amp(louder), RATE);
        let mut buf = vec![[0.1f32; 2]; 64];
        d.process(&mut buf, 120.0);
        assert!((buf[10][0] - 0.5).abs() < 0.04, "{}", buf[10][0]);
        // A capture that isn't one is refused, and the old one kept.
        let bad = temp("bad.nam", b"not a capture");
        assert!(s.pick(&bad, RATE).is_err());
        assert_eq!(s.path.as_deref(), Some(path.as_path()));
    }

    #[test]
    fn the_cab_plays_its_impulse_response_a_block_late() {
        let mut ir = vec![0.0f32; 128];
        ir[0] = 1.0;
        let s = CabSettings {
            ir: Some(Arc::new((ir, RATE))),
            path: Some(PathBuf::from("/irs/Room.wav")),
            ..CabSettings::default()
        };
        assert_eq!(s.summary(), "Room");
        let mut d = Device::new(&Settings::Cab(s), RATE);
        assert_eq!(d.latency(), CAB_BLOCK);
        let mut buf = vec![[0.0f32; 2]; 512];
        buf[0] = [0.5, 0.5];
        d.process(&mut buf, 120.0);
        let loudest = (0..512).max_by(|&a, &b| buf[a][0].abs().total_cmp(&buf[b][0].abs()));
        assert_eq!(loudest, Some(CAB_BLOCK));
        assert_eq!(buf[CAB_BLOCK][0], buf[CAB_BLOCK][1]);
    }

    #[test]
    fn a_set_keeps_the_files_by_path_and_reads_them_again() {
        let path = temp("keep.nam", constant_capture(0.1).as_bytes());
        let mut s = AmpSettings::default();
        s.pick(&path, RATE).unwrap();
        let saved = serde_json::to_string(&Settings::Amp(s)).unwrap();
        let Settings::Amp(mut back) = serde_json::from_str(&saved).unwrap() else {
            panic!("not an Amp");
        };
        assert!(back.capture.is_none());
        back.load().unwrap();
        assert!(back.capture.is_some());
        let mut gone = CabSettings {
            path: Some(PathBuf::from("/nowhere/cab.wav")),
            ..CabSettings::default()
        };
        assert!(gone.load().is_err());
    }
}

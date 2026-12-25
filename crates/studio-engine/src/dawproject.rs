//! Writes the Arrangement as a DAWproject file (`.dawproject`): the open
//! project format other DAWs read (Bitwig Studio, Studio One, Cubase). It
//! is a zip holding `project.xml`, `metadata.xml` and the audio the clips
//! play, so the set travels as one file.
//!
//! What goes in: the tracks with their names, colours, volume, pan, mute,
//! solo and sends; the two returns and the main channel; every Arrangement
//! clip (notes, or audio through its warp markers, with loops, offsets and
//! fades); volume and pan automation; the tempo lane; locators as markers;
//! plug-ins by their ids so a DAW that has them loads them. What the format
//! can't hold from the studio (built-in sounds and devices, plug-in sounds,
//! clip gain, other lanes) is listed in [`Written::left_out`].
//!
//! The format is Bitwig's, MIT licensed: https://github.com/bitwig/dawproject

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::arrangement::{Lane, Placed, Point, Target, Timeline};
use crate::clip::{PluginFormat, Sound, Track};
use crate::control::{fader_gain, UNITY};

/// The file's extension, without the dot.
pub const EXTENSION: &str = "dawproject";
/// The format version written.
const VERSION: &str = "1.0";

/// What to write: the set as the window has it.
pub struct Project<'a> {
    pub name: &'a str,
    pub tracks: &'a [Track],
    /// Return tracks' names and colours (0xRRGGBB).
    pub returns: &'a [(String, u32)],
    pub timeline: &'a Timeline,
    pub tempo: f64,
    /// The Main fader, 0..1.
    pub main_volume: f32,
}

/// What was written.
#[derive(Debug, Default)]
pub struct Written {
    /// Audio files packed into the project.
    pub files: usize,
    /// What the format couldn't take, one line each, for the status line.
    pub left_out: Vec<String>,
}

/// Writes `project` to `path` as a DAWproject zip: to a file beside it
/// first, then moved over it, so a failed export never leaves half a file.
pub fn write(path: &Path, project: &Project) -> Result<Written, String> {
    let name = path
        .file_name()
        .ok_or_else(|| format!("{} isn't a file name", path.display()))?;
    let mut temp = name.to_os_string();
    temp.push(".saving");
    let temp = path.with_file_name(temp);
    let result = write_zip(&temp, project);
    match result {
        Ok(written) => {
            std::fs::rename(&temp, path).map_err(|e| {
                let _ = std::fs::remove_file(&temp);
                format!("can't save {}: {e}", path.display())
            })?;
            Ok(written)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(e)
        }
    }
}

fn write_zip(path: &Path, project: &Project) -> Result<Written, String> {
    let built = build(project, &probe)?;
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let text = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    // Audio is compressed already (or close to it): stored as it is.
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let err = |e: zip::result::ZipError| e.to_string();
    zip.start_file("project.xml", text).map_err(err)?;
    zip.write_all(built.project.as_bytes())
        .map_err(|e| e.to_string())?;
    zip.start_file("metadata.xml", text).map_err(err)?;
    zip.write_all(built.metadata.as_bytes())
        .map_err(|e| e.to_string())?;
    for (inside, source) in &built.media {
        zip.start_file(inside.as_str(), stored.large_file(true))
            .map_err(err)?;
        let mut f = std::fs::File::open(source)
            .map_err(|e| format!("can't read {}: {e}", source.display()))?;
        std::io::copy(&mut f, &mut zip).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(err)?;
    Ok(Written {
        files: built.media.len(),
        left_out: built.left_out,
    })
}

/// A file's sample rate, channels and length in seconds, or None when it
/// can't be read.
pub type Probe<'p> = dyn Fn(&Path) -> Option<(u32, u32, f64)> + 'p;

fn probe(path: &Path) -> Option<(u32, u32, f64)> {
    let d = opendj_engine::decode::Decoder::open(path).ok()?;
    let (rate, frames) = d.frames()?;
    Some((rate, 2, frames as f64 / rate.max(1) as f64))
}

/// The project's XML documents and the files to pack.
pub struct Built {
    pub project: String,
    pub metadata: String,
    /// (Path inside the zip, file on disk.)
    pub media: Vec<(String, PathBuf)>,
    pub left_out: Vec<String>,
}

/// Builds the documents for `project`, reading audio files' lengths with
/// `probe`.
pub fn build(project: &Project, probe: &Probe) -> Result<Built, String> {
    let mut b = Builder {
        x: String::new(),
        next_id: 0,
        media: Vec::new(),
        left_out: BTreeSet::new(),
        tempo: project.tempo.max(1.0),
    };
    b.project(project, probe)?;
    let mut metadata = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<MetaData>\n");
    let _ = writeln!(
        metadata,
        "  <Title>{}</Title>\n  <Comment>Exported from openDJ Studio</Comment>",
        esc(project.name)
    );
    metadata.push_str("</MetaData>\n");
    Ok(Built {
        project: b.x,
        metadata,
        media: b.media,
        left_out: b.left_out.into_iter().collect(),
    })
}

struct Builder {
    x: String,
    next_id: u32,
    media: Vec<(String, PathBuf)>,
    left_out: BTreeSet<String>,
    /// The set's tempo: an unwarped clip plays a beat of it at a time.
    tempo: f64,
}

/// Ids the arrangement refers back to, per track.
struct TrackIds {
    track: String,
    volume: String,
    pan: String,
}

impl Builder {
    fn id(&mut self) -> String {
        self.next_id += 1;
        format!("id{}", self.next_id)
    }

    fn line(&mut self, depth: usize, text: &str) {
        for _ in 0..depth {
            self.x.push_str("  ");
        }
        self.x.push_str(text);
        self.x.push('\n');
    }

    fn project(&mut self, p: &Project, probe: &Probe) -> Result<(), String> {
        self.line(0, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
        self.line(0, &format!("<Project version=\"{VERSION}\">"));
        self.line(
            1,
            &format!(
                "<Application name=\"openDJ Studio\" version=\"{}\"/>",
                env!("CARGO_PKG_VERSION")
            ),
        );
        // Transport.
        let tempo_id = self.id();
        let sig_id = self.id();
        self.line(1, "<Transport>");
        self.line(
            2,
            &format!(
                "<Tempo id=\"{tempo_id}\" name=\"Tempo\" unit=\"bpm\" min=\"20\" max=\"999\" value=\"{}\"/>",
                num(p.tempo)
            ),
        );
        self.line(
            2,
            &format!("<TimeSignature id=\"{sig_id}\" numerator=\"4\" denominator=\"4\"/>"),
        );
        self.line(1, "</Transport>");

        // Structure: the tracks, the returns, then the main channel they
        // all go to.
        let main_id = self.id();
        let return_ids: Vec<String> = p.returns.iter().map(|_| self.id()).collect();
        self.line(1, "<Structure>");
        let mut ids = Vec::with_capacity(p.tracks.len());
        for t in p.tracks {
            ids.push(self.track(t, &main_id, &return_ids));
        }
        for ((name, color), id) in p.returns.iter().zip(&return_ids) {
            let track = self.id();
            let vol = self.id();
            let pan = self.id();
            self.line(
                2,
                &format!(
                    "<Track id=\"{track}\" name=\"{}\" color=\"{}\" contentType=\"audio\" loaded=\"true\">",
                    esc(name),
                    hex(*color)
                ),
            );
            self.line(
                3,
                &format!(
                    "<Channel id=\"{id}\" role=\"effect\" audioChannels=\"2\" destination=\"{main_id}\">"
                ),
            );
            self.volume_pan(4, &vol, 1.0, &pan, 0.5);
            self.line(3, "</Channel>");
            self.line(2, "</Track>");
        }
        let main_track = self.id();
        let main_vol = self.id();
        let main_pan = self.id();
        self.line(
            2,
            &format!(
                "<Track id=\"{main_track}\" name=\"Main\" contentType=\"audio notes\" loaded=\"true\">"
            ),
        );
        self.line(
            3,
            &format!("<Channel id=\"{main_id}\" role=\"master\" audioChannels=\"2\">"),
        );
        self.volume_pan(
            4,
            &main_vol,
            fader_gain(p.main_volume.clamp(0.0, 1.0)) as f64,
            &main_pan,
            0.5,
        );
        self.line(3, "</Channel>");
        self.line(2, "</Track>");
        self.line(1, "</Structure>");

        // The Arrangement.
        let arr = self.id();
        let lanes = self.id();
        self.line(1, &format!("<Arrangement id=\"{arr}\">"));
        self.line(2, &format!("<Lanes id=\"{lanes}\" timeUnit=\"beats\">"));
        for (t, ids) in p.tracks.iter().zip(&ids) {
            self.arrangement_track(t, ids, probe)?;
        }
        self.line(2, "</Lanes>");
        if !p.timeline.locators.is_empty() {
            let m = self.id();
            self.line(2, &format!("<Markers id=\"{m}\">"));
            for l in &p.timeline.locators {
                self.line(
                    3,
                    &format!(
                        "<Marker time=\"{}\" name=\"{}\"/>",
                        num(l.beat),
                        esc(&l.name)
                    ),
                );
            }
            self.line(2, "</Markers>");
        }
        if !p.timeline.tempo.is_empty() {
            let pts = self.id();
            self.line(
                2,
                &format!("<TempoAutomation id=\"{pts}\" unit=\"bpm\" timeUnit=\"beats\">"),
            );
            self.line(3, &format!("<Target parameter=\"{tempo_id}\"/>"));
            self.points(3, &p.timeline.tempo, |v| v as f64);
            self.line(2, "</TempoAutomation>");
        }
        self.line(1, "</Arrangement>");
        self.line(0, "</Project>");
        Ok(())
    }

    fn volume_pan(&mut self, depth: usize, vol: &str, gain: f64, pan: &str, pan_value: f64) {
        self.pan(depth, pan, pan_value);
        self.volume(depth, vol, gain);
    }

    fn pan(&mut self, depth: usize, pan: &str, pan_value: f64) {
        self.line(
            depth,
            &format!(
                "<Pan id=\"{pan}\" name=\"Pan\" unit=\"normalized\" min=\"0\" max=\"1\" value=\"{}\"/>",
                num(pan_value)
            ),
        );
    }

    fn volume(&mut self, depth: usize, vol: &str, gain: f64) {
        self.line(
            depth,
            &format!(
                "<Volume id=\"{vol}\" name=\"Volume\" unit=\"linear\" min=\"0\" max=\"2\" value=\"{}\"/>",
                num(gain)
            ),
        );
    }

    fn track(&mut self, t: &Track, main: &str, returns: &[String]) -> TrackIds {
        let track = self.id();
        let channel = self.id();
        let volume = self.id();
        let pan = self.id();
        let mute = self.id();
        let audio = t.sound == Sound::Audio;
        let color = t
            .color
            .map(|c| format!(" color=\"{}\"", hex(c)))
            .unwrap_or_default();
        self.line(
            2,
            &format!(
                "<Track id=\"{track}\" name=\"{}\"{color} contentType=\"{}\" loaded=\"true\">",
                esc(&t.name),
                if audio { "audio" } else { "notes" }
            ),
        );
        self.line(
            3,
            &format!(
                "<Channel id=\"{channel}\" role=\"regular\" audioChannels=\"2\" destination=\"{main}\" solo=\"{}\">",
                t.solo
            ),
        );
        // Devices: plug-ins by their ids. Built-in sounds and devices have
        // no equivalent in the format.
        let mut devices = Vec::new();
        for d in &t.devices {
            let Some(pl) = &d.plugin else {
                self.left_out.insert(format!(
                    "Built-in devices and sounds (\"{}\" on {})",
                    d.name, t.name
                ));
                continue;
            };
            let role = if pl.instrument {
                "instrument"
            } else {
                "audioFX"
            };
            let (element, id) = match &pl.format {
                PluginFormat::Vst3(id) | PluginFormat::Vst3File { id, .. } => {
                    ("Vst3Plugin", Some(id.clone()))
                }
                PluginFormat::Clap { id, .. } => ("ClapPlugin", Some(id.clone())),
                PluginFormat::Au(codes) => ("AuPlugin", Some(codes.clone())),
                PluginFormat::Named => ("Vst3Plugin", None),
            };
            if pl.state.is_some() {
                self.left_out
                    .insert("Plug-in sounds (each loads with its default sound)".into());
            }
            let enabled = self.id();
            let dev = self.id();
            let id = id
                .map(|i| format!(" deviceID=\"{}\"", esc(&i)))
                .unwrap_or_default();
            let vendor = if pl.vendor.is_empty() {
                String::new()
            } else {
                format!(" deviceVendor=\"{}\"", esc(&pl.vendor))
            };
            devices.push(format!(
                "<{element} id=\"{dev}\" deviceName=\"{}\"{id}{vendor} deviceRole=\"{role}\" loaded=\"true\"><Enabled id=\"{enabled}\" name=\"On/Off\" value=\"{}\"/></{element}>",
                esc(&pl.name),
                d.on
            ));
        }
        if t.sound != Sound::Audio
            && !t
                .devices
                .iter()
                .any(|d| d.plugin.as_ref().is_some_and(|p| p.instrument))
        {
            self.left_out.insert(format!(
                "Built-in devices and sounds ({} on {})",
                sound_name(t.sound),
                t.name
            ));
        }
        if !devices.is_empty() {
            self.line(4, "<Devices>");
            for d in devices {
                self.line(5, &d);
            }
            self.line(4, "</Devices>");
        }
        self.line(
            4,
            &format!("<Mute id=\"{mute}\" name=\"Mute\" value=\"{}\"/>", t.muted),
        );
        let gain = fader_gain(t.volume.unwrap_or(UNITY).clamp(0.0, 1.0)) as f64;
        // The schema's order: Mute, Pan, Sends, Volume.
        self.pan(4, &pan, t.pan.clamp(0.0, 1.0) as f64);
        let sends: Vec<(f32, &String)> = t
            .sends
            .iter()
            .zip(returns)
            .filter(|(s, _)| **s > 0.0)
            .map(|(s, r)| (*s, r))
            .collect();
        if !sends.is_empty() {
            self.line(4, "<Sends>");
            for (level, to) in sends {
                let send = self.id();
                let vol = self.id();
                self.line(
                    5,
                    &format!("<Send id=\"{send}\" destination=\"{to}\" type=\"post\">"),
                );
                self.line(
                    6,
                    &format!(
                        "<Volume id=\"{vol}\" name=\"Send\" unit=\"linear\" min=\"0\" max=\"1\" value=\"{}\"/>",
                        num(level as f64)
                    ),
                );
                self.line(5, "</Send>");
            }
            self.line(4, "</Sends>");
        }
        self.volume(4, &volume, gain);
        self.line(3, "</Channel>");
        self.line(2, "</Track>");
        TrackIds { track, volume, pan }
    }

    fn arrangement_track(
        &mut self,
        t: &Track,
        ids: &TrackIds,
        probe: &Probe,
    ) -> Result<(), String> {
        let lanes = self.id();
        self.line(
            3,
            &format!("<Lanes id=\"{lanes}\" track=\"{}\">", ids.track),
        );
        let clips = self.id();
        self.line(4, &format!("<Clips id=\"{clips}\">"));
        for p in &t.arrangement {
            // A scratch played from the track runs backwards, which a
            // DAWproject's warp can't.
            if p.clip.audio.as_ref().is_some_and(|a| a.vinyl) {
                self.left_out.insert(format!("{}: scratches", t.name));
                continue;
            }
            self.clip(p, probe)?;
        }
        self.line(4, "</Clips>");
        for lane in &t.automation {
            self.lane(t, lane, ids);
        }
        self.line(3, "</Lanes>");
        Ok(())
    }

    fn lane(&mut self, t: &Track, lane: &Lane, ids: &TrackIds) {
        if lane.points.is_empty() {
            return;
        }
        let (param, unit, to): (&str, &str, fn(f32) -> f64) = match lane.target {
            Target::Volume => (&ids.volume, "linear", |v| {
                fader_gain(v.clamp(0.0, 1.0)) as f64
            }),
            Target::Pan => (&ids.pan, "normalized", |v| v.clamp(0.0, 1.0) as f64),
            Target::Param(_) | Target::Device { .. } => {
                self.left_out.insert(format!(
                    "Automation of built-in sounds and devices ({})",
                    t.name
                ));
                return;
            }
        };
        let param = param.to_string();
        let pts = self.id();
        self.line(
            4,
            &format!("<Points id=\"{pts}\" unit=\"{unit}\" timeUnit=\"beats\">"),
        );
        self.line(5, &format!("<Target parameter=\"{param}\"/>"));
        self.points(5, &lane.points, to);
        self.line(4, "</Points>");
    }

    fn points(&mut self, depth: usize, points: &[Point], to: impl Fn(f32) -> f64) {
        if points.iter().any(|p| p.curve.abs() > 1e-4) {
            self.left_out
                .insert("Curved automation (comes in as straight lines)".into());
        }
        for p in points {
            self.line(
                depth,
                &format!(
                    "<RealPoint time=\"{}\" value=\"{}\" interpolation=\"linear\"/>",
                    num(p.beat),
                    num(to(p.value))
                ),
            );
        }
    }

    fn clip(&mut self, p: &Placed, probe: &Probe) -> Result<(), String> {
        let c = &p.clip;
        let mut attrs = format!(
            "time=\"{}\" duration=\"{}\" name=\"{}\" contentTimeUnit=\"beats\"",
            num(p.start),
            num(p.length),
            esc(&c.name)
        );
        // Where in its content the clip starts, and the loop.
        let (play_start, loop_range) = match &c.audio {
            Some(a) if p.looped => (a.start + p.offset, Some((a.start, a.start + c.beats))),
            Some(_) => (p.offset, None),
            None if p.looped => (
                c.loop_start + p.offset,
                Some((c.loop_start, c.loop_start + c.beats)),
            ),
            None => (p.offset, None),
        };
        let _ = write!(attrs, " playStart=\"{}\"", num(play_start));
        if let Some((a, b)) = loop_range {
            let _ = write!(attrs, " loopStart=\"{}\" loopEnd=\"{}\"", num(a), num(b));
        }
        if p.fade_in > 0.0 || p.fade_out > 0.0 {
            let _ = write!(
                attrs,
                " fadeTimeUnit=\"beats\" fadeInTime=\"{}\" fadeOutTime=\"{}\"",
                num(p.fade_in.max(0.0)),
                num(p.fade_out.max(0.0))
            );
        }
        self.line(5, &format!("<Clip {attrs}>"));
        match &c.audio {
            Some(a) => {
                if (a.gain - 1.0).abs() > 1e-3 {
                    self.left_out
                        .insert("Clip gain (set it on the track instead)".into());
                }
                let Some((rate, channels, seconds)) = probe(&a.path) else {
                    return Err(format!("can't read {}", a.path.display()));
                };
                let inside = self.pack(&a.path);
                let warps = self.id();
                let audio = self.id();
                self.line(
                    6,
                    &format!(
                        "<Warps id=\"{warps}\" timeUnit=\"beats\" contentTimeUnit=\"seconds\">"
                    ),
                );
                self.line(
                    7,
                    &format!(
                        "<Audio id=\"{audio}\" algorithm=\"stretch\" channels=\"{channels}\" sampleRate=\"{rate}\" duration=\"{}\">",
                        num(seconds)
                    ),
                );
                self.line(8, &format!("<File path=\"{}\"/>", esc(&inside)));
                self.line(7, "</Audio>");
                let warp: Vec<(f64, f64)> = if a.warp.len() >= 2 {
                    a.warp.clone()
                } else {
                    // Plays at the set's tempo, a beat at a time.
                    vec![(0.0, 0.0), (1.0, 60.0 / self.tempo)]
                };
                for (beat, second) in warp {
                    self.line(
                        7,
                        &format!(
                            "<Warp time=\"{}\" contentTime=\"{}\"/>",
                            num(beat),
                            num(second)
                        ),
                    );
                }
                self.line(6, "</Warps>");
            }
            None => {
                let notes = self.id();
                self.line(6, &format!("<Notes id=\"{notes}\">"));
                for n in c.notes.iter().filter(|n| !n.muted) {
                    self.line(
                        7,
                        &format!(
                            "<Note time=\"{}\" duration=\"{}\" channel=\"0\" key=\"{}\" vel=\"{}\" rel=\"{}\"/>",
                            num(n.start),
                            num(n.length),
                            n.pitch,
                            num(n.velocity.clamp(0.0, 1.0) as f64),
                            num(n.velocity.clamp(0.0, 1.0) as f64)
                        ),
                    );
                }
                self.line(6, "</Notes>");
                if c.stages.is_some() {
                    self.left_out
                        .insert("Stage clips (exported as their notes)".into());
                }
            }
        }
        self.line(5, "</Clip>");
        Ok(())
    }

    /// The path inside the zip `source` is packed at, once per file.
    fn pack(&mut self, source: &Path) -> String {
        if let Some((inside, _)) = self.media.iter().find(|(_, s)| s == source) {
            return inside.clone();
        }
        let file = source
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "audio".into());
        let mut inside = format!("audio/{file}");
        let mut n = 2;
        while self.media.iter().any(|(i, _)| *i == inside) {
            inside = format!("audio/{n} {file}");
            n += 1;
        }
        self.media.push((inside.clone(), source.to_path_buf()));
        inside
    }
}

fn sound_name(s: Sound) -> &'static str {
    match s {
        Sound::Drums(_) => "Drums",
        Sound::Bass => "Bass",
        Sound::Pad => "Pad",
        Sound::Lead => "Lead",
        Sound::Audio => "Audio",
    }
}

/// A number as the format writes it: plain decimals, no exponent.
fn num(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

fn hex(c: u32) -> String {
    format!("#{:06x}", c & 0xFF_FFFF)
}

/// Text made safe for an XML attribute or element.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrangement::Locator;
    use crate::clip::{AudioClip, Clip, Note};

    fn set() -> (Vec<Track>, Timeline) {
        let mut keys = Track::new("Keys & Co", Sound::Lead, vec![None]);
        keys.color = Some(0xb69cff);
        keys.volume = Some(UNITY);
        keys.sends = [0.5, 0.0];
        keys.devices = vec![crate::clip::DeviceInfo {
            name: "Pigments".into(),
            kind: "VST3".into(),
            on: true,
            plugin: Some(crate::clip::PluginRef {
                name: "Pigments".into(),
                vendor: "Arturia".into(),
                format: PluginFormat::Vst3("0123456789ABCDEF0123456789ABCDEF".into()),
                instrument: true,
                state: None,
            }),
            builtin: None,
        }];
        let clip = Clip::new("Riff", 4.0, vec![Note::new(0.0, 1.0, 60, 0.8)]);
        let mut looped = Placed::new(8.0, 8.0, clip.clone());
        looped.looped = true;
        keys.arrangement = vec![Placed::new(0.0, 4.0, clip), looped];
        keys.automation = vec![
            Lane {
                target: Target::Volume,
                points: vec![Point::new(0.0, UNITY), Point::new(4.0, 0.0)],
            },
            Lane {
                target: Target::Param(0),
                points: vec![Point::new(0.0, 0.5)],
            },
        ];
        let mut deck = Track::new("Deck 1", Sound::Audio, vec![None]);
        let mut clip = Clip::new("Song", 16.0, Vec::new());
        clip.audio = Some(AudioClip {
            path: PathBuf::from("/music/song.flac"),
            data: None,
            stream: None,
            warp: vec![(0.0, 1.0), (16.0, 9.0)],
            start: 0.0,
            gain: 1.0,
            vinyl: false,
            pitch: 0.0,
            begin: None,
            once: false,
        });
        let mut p = Placed::new(16.0, 16.0, clip);
        p.offset = 2.0;
        p.fade_in = 1.0;
        deck.arrangement = vec![p];
        let timeline = Timeline {
            tempo: vec![Point::new(0.0, 120.0), Point::new(32.0, 124.0)],
            locators: vec![Locator {
                name: "Drop".into(),
                beat: 16.0,
            }],
            ..Timeline::default()
        };
        (vec![keys, deck], timeline)
    }

    fn built() -> Built {
        let (tracks, timeline) = set();
        let returns = vec![
            ("A Reverb".to_string(), 0x336699),
            ("B Delay".to_string(), 0x996633),
        ];
        let project = Project {
            name: "My set",
            tracks: &tracks,
            returns: &returns,
            timeline: &timeline,
            tempo: 120.0,
            main_volume: UNITY,
        };
        build(&project, &|_| Some((44_100, 2, 180.0))).expect("builds")
    }

    #[test]
    fn the_project_is_well_formed_and_links_up() {
        let b = built();
        let doc = roxmltree::Document::parse(&b.project).expect("well-formed XML");
        let root = doc.root_element();
        assert_eq!(root.tag_name().name(), "Project");
        assert_eq!(root.attribute("version"), Some("1.0"));
        // Every reference names an element that exists.
        let ids: BTreeSet<&str> = doc
            .descendants()
            .filter_map(|n| n.attribute("id"))
            .collect();
        for n in doc.descendants() {
            for a in ["destination", "track", "parameter"] {
                if let Some(v) = n.attribute(a) {
                    assert!(ids.contains(v), "{a}=\"{v}\" points nowhere");
                }
            }
        }
        // Two tracks, two returns and the main channel.
        let channels: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name("Channel"))
            .map(|n| n.attribute("role").unwrap_or_default())
            .collect();
        assert_eq!(
            channels,
            ["regular", "regular", "effect", "effect", "master"]
        );
        let first = doc
            .descendants()
            .find(|n| n.has_tag_name("Track"))
            .expect("a track");
        assert_eq!(first.attribute("name"), Some("Keys & Co"));
        assert_eq!(first.attribute("color"), Some("#b69cff"));
        assert_eq!(
            doc.descendants().filter(|n| n.has_tag_name("Send")).count(),
            1
        );
        let plugin = doc
            .descendants()
            .find(|n| n.has_tag_name("Vst3Plugin"))
            .expect("the plug-in");
        assert_eq!(
            plugin.attribute("deviceID"),
            Some("0123456789ABCDEF0123456789ABCDEF")
        );
        assert_eq!(plugin.attribute("deviceRole"), Some("instrument"));
    }

    #[test]
    fn clips_keep_their_place_loops_and_notes() {
        let b = built();
        let doc = roxmltree::Document::parse(&b.project).expect("parses");
        let clips: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name("Clip"))
            .collect();
        assert_eq!(clips.len(), 3);
        assert_eq!(clips[0].attribute("time"), Some("0"));
        assert_eq!(clips[0].attribute("loopStart"), None);
        assert_eq!(clips[1].attribute("time"), Some("8"));
        assert_eq!(clips[1].attribute("loopEnd"), Some("4"));
        let note = clips[0]
            .descendants()
            .find(|n| n.has_tag_name("Note"))
            .expect("a note");
        assert_eq!(note.attribute("key"), Some("60"));
        assert_eq!(note.attribute("vel"), Some("0.8"));
        // The audio clip: its offset, fade, warp markers and packed file.
        let audio = clips[2];
        assert_eq!(audio.attribute("playStart"), Some("2"));
        assert_eq!(audio.attribute("fadeInTime"), Some("1"));
        let warps: Vec<_> = audio
            .descendants()
            .filter(|n| n.has_tag_name("Warp"))
            .map(|n| {
                (
                    n.attribute("time").unwrap_or(""),
                    n.attribute("contentTime").unwrap_or(""),
                )
            })
            .collect();
        assert_eq!(warps, [("0", "1"), ("16", "9")]);
        let file = audio
            .descendants()
            .find(|n| n.has_tag_name("File"))
            .and_then(|n| n.attribute("path"));
        assert_eq!(file, Some("audio/song.flac"));
        assert_eq!(
            b.media,
            [(
                "audio/song.flac".to_string(),
                PathBuf::from("/music/song.flac")
            )]
        );
    }

    #[test]
    fn lanes_markers_and_tempo_come_along() {
        let b = built();
        let doc = roxmltree::Document::parse(&b.project).expect("parses");
        let points: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name("Points"))
            .collect();
        // Volume only: the built-in sound's knob lane is left out.
        assert_eq!(points.len(), 1);
        let values: Vec<_> = points[0]
            .children()
            .filter(|n| n.has_tag_name("RealPoint"))
            .map(|n| n.attribute("value").unwrap_or(""))
            .collect();
        assert_eq!(values, ["1", "0"]);
        let marker = doc
            .descendants()
            .find(|n| n.has_tag_name("Marker"))
            .expect("a marker");
        assert_eq!(marker.attribute("name"), Some("Drop"));
        let tempo = doc
            .descendants()
            .find(|n| n.has_tag_name("TempoAutomation"))
            .expect("tempo lane");
        assert_eq!(
            tempo
                .children()
                .filter(|n| n.has_tag_name("RealPoint"))
                .count(),
            2
        );
        assert!(b
            .left_out
            .iter()
            .any(|l| l.starts_with("Automation of built-in")));
    }

    #[test]
    fn writes_a_zip_with_the_audio_inside() {
        let dir = std::env::temp_dir().join(format!("dawproject-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        // A short WAV the decoder can read.
        let wav = dir.join("tone.wav");
        let frames: Vec<i16> = (0..4_800)
            .map(|i| ((i as f32 * 0.05).sin() * 8_000.0) as i16)
            .collect();
        let mut bytes = Vec::new();
        let data = (frames.len() * 2) as u32;
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&48_000u32.to_le_bytes());
        bytes.extend_from_slice(&96_000u32.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        for f in frames {
            bytes.extend_from_slice(&f.to_le_bytes());
        }
        std::fs::write(&wav, &bytes).expect("wav");
        let mut t = Track::new("Tone", Sound::Audio, vec![None]);
        let mut clip = Clip::new("Tone", 1.0, Vec::new());
        clip.audio = Some(AudioClip {
            path: wav.clone(),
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
        t.arrangement = vec![Placed::new(0.0, 1.0, clip)];
        let tracks = vec![t];
        let timeline = Timeline::default();
        let out = dir.join("set.dawproject");
        let written = write(
            &out,
            &Project {
                name: "Tone",
                tracks: &tracks,
                returns: &[],
                timeline: &timeline,
                tempo: 120.0,
                main_volume: UNITY,
            },
        )
        .expect("writes");
        assert_eq!(written.files, 1);
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&out).expect("open")).expect("zip");
        let names: Vec<String> = (0..zip.len())
            .filter_map(|i| {
                zip.by_index(i)
                    .ok()
                    .and_then(|f| f.name().ok().map(|n| n.to_string()))
            })
            .collect();
        for n in ["project.xml", "metadata.xml", "audio/tone.wav"] {
            assert!(names.iter().any(|x| x == n), "{n} missing from {names:?}");
        }
        let mut packed = Vec::new();
        std::io::Read::read_to_end(
            &mut zip.by_name("audio/tone.wav").expect("audio"),
            &mut packed,
        )
        .expect("read");
        assert_eq!(packed, bytes);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

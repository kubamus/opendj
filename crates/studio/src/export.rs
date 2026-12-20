//! File › Export Audio: the Arrangement rendered offline to a 24-bit WAV
//! file, from bar 1 to the end of its last clip and a few seconds of tail,
//! with the tracks' mutes and solos, automation, tempo lane and main
//! volume as the window has them. The tracks' plug-ins start in helpers
//! of the render's own, and each block waits for them, so they sound as
//! they do in the window.
//!
//! Long files play from disk, as they do in the window; the render waits
//! for each stream's next chunks before going on, so it never skips.

use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use opendj_studio_engine::arrangement::Timeline;
use opendj_studio_engine::clip::Track;
use opendj_studio_engine::control::Controls;
use opendj_studio_engine::engine::{self, Command, Studio};
use opendj_studio_engine::plugins::{self, Plugins};
use opendj_studio_engine::stream::Stream;

/// The rate exports are written at.
pub const RATE: f64 = 48_000.0;
/// Seconds rendered after the last clip ends, for tails.
pub const TAIL_SECONDS: f64 = 3.0;
/// Frames rendered at a time.
const BLOCK: usize = 512;
/// How long a stream may take to load its next chunks before the render
/// goes on without them.
const WAIT: Duration = Duration::from_secs(5);
/// How long the plug-ins may take to start before the render goes on
/// without the ones still loading.
const PLUGINS_WAIT: Duration = Duration::from_secs(60);

/// What to render: the window's set as it is now.
pub struct Job {
    pub tracks: Vec<Track>,
    pub timeline: Timeline,
    pub tempo: f64,
    /// The main fader, 0..1 (as the window's).
    pub main_volume: f32,
}

/// The export running now, for the status line ("" when none).
pub fn status() -> String {
    STATUS.lock().map(|s| s.clone()).unwrap_or_default()
}

static STATUS: Mutex<String> = Mutex::new(String::new());

pub(crate) fn say(text: String) {
    if let Ok(mut s) = STATUS.lock() {
        *s = text;
    }
}

/// Renders `job` to `path` on its own thread, the status line following
/// along; `done` gets the outcome for the window's note.
pub fn start(job: Job, path: std::path::PathBuf, done: impl FnOnce(String) + Send + 'static) {
    std::thread::spawn(move || {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let result = render(job, &path, &|f| {
            say(format!("Exporting {name}: {:.0}%", f * 100.0));
        });
        say(String::new());
        done(match result {
            Ok(seconds) => format!(
                "Exported {name} ({}:{:02})",
                (seconds / 60.0) as u64,
                (seconds % 60.0) as u64
            ),
            Err(e) => format!("Not exported: {e}"),
        });
    });
}

/// Where the song ends, in beats: the end of the last clip that sounds.
pub fn song_end(tracks: &[Track]) -> f64 {
    let audible = engine::audible(tracks);
    tracks
        .iter()
        .enumerate()
        .filter(|(i, _)| audible & (1 << i) != 0)
        .flat_map(|(_, t)| t.arrangement.iter().map(|p| p.end()))
        .fold(0.0, f64::max)
}

/// Renders `job` to `path`, calling `progress` (0..1) as it goes; returns
/// the file's length in seconds.
pub fn render(mut job: Job, path: &Path, progress: &dyn Fn(f64)) -> Result<f64, String> {
    let end = song_end(&job.tracks);
    if end <= 0.0 {
        return Err("the Arrangement is empty".into());
    }
    // Its own streams: the window's follow the window's playhead.
    let mut streams: Vec<Arc<Stream>> = Vec::new();
    for t in &mut job.tracks {
        for p in &mut t.arrangement {
            let beat = if p.looped {
                p.offset
            } else {
                p.offset - p.clip.audio.as_ref().map_or(0.0, |a| a.start)
            };
            let Some(a) = p.clip.audio.as_mut() else {
                continue;
            };
            if a.stream.is_some() {
                let entry = a.seconds(a.start + beat, 120.0).0;
                a.stream = Stream::open(&a.path, entry).ok();
                streams.extend(a.stream.clone());
            }
        }
    }
    // Loop brace off: the song plays through once.
    job.timeline.brace.on = false;
    let (mut s, r) = Studio::new(&job.tracks, RATE, job.tempo);
    s.patient();
    let engine::Remote {
        commands,
        monitor,
        trash: _trash,
        ..
    } = r;
    let mut out = vec![[0.0f32; 2]; BLOCK];
    // With plug-ins, the commands go through the render's own controls,
    // which the plug-ins attach through once their helpers are up.
    let has_plugins = job.tracks.iter().any(|t| {
        t.devices.iter().any(|d| {
            d.plugin.is_some()
                || matches!(
                    d.builtin,
                    Some(opendj_studio_engine::devices::Settings::Rack(_))
                )
        })
    });
    let mut raw = None;
    let mut _plugins = None;
    let controls = if has_plugins && plugins::helper_path().is_some() {
        let c = Arc::new(Controls::new(&job.tracks, &[], commands, monitor.clone()));
        let p = Plugins::start(&job.tracks, RATE as u32, c.clone());
        let started = Instant::now();
        progress(0.0);
        while p.loading() && started.elapsed() < PLUGINS_WAIT {
            s.process(&mut out);
            std::thread::sleep(Duration::from_millis(5));
        }
        _plugins = Some(p);
        Some(c)
    } else {
        raw = Some(commands);
        None
    };
    let mut send = |cmd: Command| match (&controls, raw.as_mut()) {
        (Some(c), _) => c.send(cmd),
        (None, Some(q)) => {
            let _ = q.push(cmd);
        }
        (None, None) => {}
    };
    send(Command::Timeline(Box::new(job.timeline.clone())));
    send(Command::Tempo(job.tempo));
    send(Command::MainVolume(
        opendj_studio_engine::control::fader_gain(job.main_volume.clamp(0.0, 1.0)),
    ));
    send(Command::Audible(engine::audible(&job.tracks)));
    send(Command::Locate(0.0));
    // The commands (and plug-ins attaching) land, then play from bar 1.
    s.process(&mut out);
    s.process(&mut out);
    send(Command::Play(true));

    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut w = BufWriter::new(file);
    write_header(&mut w, 0).map_err(|e| e.to_string())?;
    let mut frames: u64 = 0;
    let mut tail: Option<u64> = None;
    let tail_frames = (TAIL_SECONDS * RATE) as u64;
    let mut last = Instant::now();
    loop {
        wait_for(&streams);
        s.process(&mut out);
        for f in &out {
            for c in f {
                let v = (c.clamp(-1.0, 1.0) as f64 * 8_388_607.0).round() as i32;
                w.write_all(&v.to_le_bytes()[..3])
                    .map_err(|e| e.to_string())?;
            }
        }
        frames += BLOCK as u64;
        let beat = monitor.beat();
        match tail {
            None if beat >= end => tail = Some(frames + tail_frames),
            Some(stop) if frames >= stop => break,
            _ => {}
        }
        if last.elapsed() > Duration::from_millis(250) {
            last = Instant::now();
            progress((beat / end).clamp(0.0, 1.0));
        }
    }
    let data = frames * 6;
    if data > u32::MAX as u64 - 36 {
        return Err("longer than a WAV file can hold".into());
    }
    w.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    write_header(&mut w, data as u32).map_err(|e| e.to_string())?;
    w.flush().map_err(|e| e.to_string())?;
    Ok(frames as f64 / RATE)
}

/// Waits (up to [`WAIT`]) until every stream has the chunks around where
/// it plays and where it comes in.
fn wait_for(streams: &[Arc<Stream>]) {
    let started = Instant::now();
    while streams.iter().any(|s| !s.settled()) && started.elapsed() < WAIT {
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A 24-bit stereo WAV header for `data` bytes of samples.
fn write_header(w: &mut impl Write, data: u32) -> std::io::Result<()> {
    let rate = RATE as u32;
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + data).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&1u16.to_le_bytes())?;
    w.write_all(&2u16.to_le_bytes())?;
    w.write_all(&rate.to_le_bytes())?;
    w.write_all(&(rate * 6).to_le_bytes())?;
    w.write_all(&6u16.to_le_bytes())?;
    w.write_all(&24u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data.to_le_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use opendj_studio_engine::arrangement::Placed;
    use opendj_studio_engine::clip::{AudioClip, Clip, Sound};

    /// A one-second 440 Hz tone, as a decoded clip of 2 beats at 120 BPM.
    fn tone_track(muted: bool) -> Track {
        let rate = 48_000u32;
        let frames: Vec<[f32; 2]> = (0..rate)
            .map(|i| {
                let v = (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.5;
                [v, v]
            })
            .collect();
        let audio = opendj_engine::track::Audio::from_frames(rate, frames);
        let mut clip = Clip::new("tone", 2.0, vec![]);
        clip.audio = Some(AudioClip {
            path: "tone.wav".into(),
            data: Some(Arc::new(audio)),
            stream: None,
            warp: Vec::new(),
            start: 0.0,
            gain: 1.0,
        });
        let mut t = Track::new("Tone", Sound::Audio, vec![]);
        t.arrangement = vec![Placed::new(0.0, 2.0, clip)];
        t.muted = muted;
        t
    }

    fn rms(bytes: &[u8]) -> f64 {
        let n = bytes.len() / 3;
        let sum: f64 = bytes
            .as_chunks::<3>()
            .0
            .iter()
            .map(|b| {
                let v = i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8;
                (v as f64 / 8_388_607.0).powi(2)
            })
            .sum();
        (sum / n.max(1) as f64).sqrt()
    }

    #[test]
    fn the_arrangement_renders_to_a_wav_file() {
        let dir = std::env::temp_dir().join(format!("studio-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("out.wav");
        let job = |muted| Job {
            tracks: vec![tone_track(muted)],
            timeline: Timeline::default(),
            tempo: 120.0,
            main_volume: opendj_studio_engine::recording::fader_position(1.0),
        };
        let seconds = render(job(false), &path, &|_| {}).unwrap();
        // One second of song, then the tail.
        assert!((seconds - 1.0 - TAIL_SECONDS).abs() < 0.1, "{seconds}");
        let wav = std::fs::read(&path).unwrap();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(wav.len() as u64, 44 + (seconds * RATE) as u64 * 6);
        let second = 48_000 * 6;
        let heard = rms(&wav[44 + second / 4..44 + second * 3 / 4]);
        assert!(heard > 0.2, "the tone plays ({heard})");
        let after = rms(&wav[44 + second * 2..]);
        assert!(after < 0.001, "silence after ({after})");
        // Muted, nothing.
        assert!(render(job(true), &path, &|_| {}).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

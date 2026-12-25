//! File › Export Audio: the Arrangement rendered offline to a 24-bit WAV
//! file, from bar 1 to the end of its last clip and a few seconds of tail,
//! with the tracks' mutes and solos, automation, tempo lane and main
//! volume as the window has them. The tracks' plug-ins start in helpers
//! of the render's own, and each block waits for them, so they sound as
//! they do in the window.
//!
//! Long files play from disk, as they do in the window; the render waits
//! for each stream's next chunks before going on, so it never skips.
//!
//! Export Audio's options pick what is written: the mix, each track on
//! its own (stems: one render per track, soloed, as long as the mix so
//! they line up), or both; as 16-bit, 24-bit or 32-bit float WAV, or 16
//! or 24-bit FLAC, with dither on request.
//!
//! With a loudness target the song renders twice: once to measure it,
//! then with the gain that reaches the target and a true-peak limiter at
//! the ceiling. Beside the file go its chapters, from the locators: a
//! `.cue` sheet, a tracklist (Mixcloud) and YouTube chapters.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use opendj_engine::dsp::Limiter;
use opendj_engine::loudness::{LoudnessMeter, TruePeak};
use opendj_engine::recorder::{AudioFile, Depth, RecordFormat};
use opendj_engine::set_chapters::{self, Chapter};
use opendj_engine::set_checks::{CheckKind, Finding, Severity, Stretch};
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
    /// Loudness to reach: (LUFS, true-peak ceiling in dBTP); None as is.
    pub loudness: Option<(f64, f64)>,
}

/// The kind of file an export writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub file: RecordFormat,
    pub depth: Depth,
    /// Triangular dither before rounding to 16 or 24 bits.
    pub dither: bool,
}

impl Default for Format {
    /// 24-bit WAV, as exports were before there was a choice.
    fn default() -> Format {
        FORMATS[1].2
    }
}

/// The formats on offer: the name `--format` takes, the name the window
/// shows, and the format. 16-bit files are dithered unless told not to.
pub const FORMATS: [(&str, &str, Format); 5] = [
    (
        "wav16",
        "WAV 16-bit",
        Format {
            file: RecordFormat::Wav,
            depth: Depth::Int16,
            dither: true,
        },
    ),
    (
        "wav24",
        "WAV 24-bit",
        Format {
            file: RecordFormat::Wav,
            depth: Depth::Int24,
            dither: false,
        },
    ),
    (
        "wav32f",
        "WAV 32-bit float",
        Format {
            file: RecordFormat::Wav,
            depth: Depth::Float32,
            dither: false,
        },
    ),
    (
        "flac16",
        "FLAC 16-bit",
        Format {
            file: RecordFormat::Flac,
            depth: Depth::Int16,
            dither: true,
        },
    ),
    (
        "flac24",
        "FLAC 24-bit",
        Format {
            file: RecordFormat::Flac,
            depth: Depth::Int24,
            dither: false,
        },
    ),
];

impl Format {
    /// The file extension, without the dot.
    pub fn extension(self) -> &'static str {
        self.file.name()
    }

    /// Whether dither does anything at this depth.
    pub fn can_dither(self) -> bool {
        self.depth != Depth::Float32
    }
}

/// What an export writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum What {
    /// The whole mix as one file.
    #[default]
    Mix,
    /// Each track that sounds as its own file.
    Stems,
    Both,
}

/// Export Audio's choices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub what: What,
    pub format: Format,
}

/// What an export wrote.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exported {
    /// The stem files written, in track order.
    pub stems: Vec<std::path::PathBuf>,
    pub seconds: f64,
    /// The file's loudness, when measured.
    pub lufs: Option<f64>,
    /// How far the limiter pulled the loudest peak down, in dB.
    pub limiting_db: f64,
    /// The chapter files written beside it.
    pub chapters: Vec<std::path::PathBuf>,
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
pub fn start(
    job: Job,
    options: Options,
    path: std::path::PathBuf,
    done: impl FnOnce(String) + Send + 'static,
) {
    std::thread::spawn(move || {
        // Stems are a render per track: the window and its sound go first.
        opendj_engine::background::lower_priority();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let result = export(job, options, &path, &|f| {
            say(format!("Exporting {name}: {:.0}%", f * 100.0));
        });
        say(String::new());
        done(match result {
            Ok(x) => {
                let what = match (options.what, x.stems.len()) {
                    (What::Mix, _) => name.clone(),
                    (What::Stems, n) => format!("{n} stem{}", plural(n)),
                    (What::Both, n) => format!("{name} and {n} stem{}", plural(n)),
                };
                let mut text = format!(
                    "Exported {what} ({}:{:02}",
                    (x.seconds / 60.0) as u64,
                    (x.seconds % 60.0) as u64
                );
                if let Some(l) = x.lufs {
                    text += &format!(", {l:.1} LUFS");
                }
                text.push(')');
                if x.limiting_db > opendj_engine::set_fixes::LIMITING_WARNING {
                    text += &format!(
                        " · the limiter took {:.1} dB off the peaks: a lower target sounds less squashed",
                        x.limiting_db
                    );
                }
                if !x.chapters.is_empty() {
                    text += " · chapters beside it";
                }
                text
            }
            Err(e) => format!("Not exported: {e}"),
        });
    });
}

/// Writes the Arrangement as an Ableton Live Set at `path`; returns the
/// note for the status line, naming what the set leaves out.
pub fn live_set(path: &Path, tracks: &[Track], timeline: &Timeline, tempo: f64) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match opendj_studio_engine::als_write::write(path, tracks, timeline, tempo) {
        Ok(left) if left.is_empty() => format!("Exported {name}"),
        Ok(left) => format!("Exported {name}, without {}", left.join(", ")),
        Err(e) => format!("Not exported: {e}"),
    }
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

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

/// Renders `job` to `path` as a 24-bit WAV file of the mix, calling
/// `progress` (0..1) as it goes, then writes its chapters beside it.
pub fn render(job: Job, path: &Path, progress: &dyn Fn(f64)) -> Result<Exported, String> {
    export(job, Options::default(), path, progress)
}

/// The tracks that get a stem: those that sound in the mix and have
/// clips on the Arrangement.
pub fn stem_tracks(tracks: &[Track]) -> Vec<usize> {
    let audible = engine::audible(tracks);
    (0..tracks.len())
        .filter(|&i| audible & (1 << i) != 0 && !tracks[i].arrangement.is_empty())
        .collect()
}

/// Where the stem of track `index` goes for an export to `path`:
/// `<name> - 03 Bass.wav`, numbered so the files sort in track order and
/// two tracks with one name don't share a file.
pub fn stem_path(path: &Path, index: usize, track: &str) -> std::path::PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let track: String = track
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!("{stem} - {:02} {}.{ext}", index + 1, track.trim()))
}

/// Renders `job` to `path` as `options` say, calling `progress` (0..1) as
/// it goes. The mix goes to `path` with its chapters beside it; stems go
/// beside it too (see [`stem_path`]), each one track soloed through its
/// own devices, sends and automation, from bar 1 and as long as the mix.
/// Stems are written as mixed: a loudness target is the mix's alone.
/// They add up to the mix while the mix stays under the Main output's
/// soft clip (each stem passes it alone).
pub fn export(
    job: Job,
    options: Options,
    path: &Path,
    progress: &dyn Fn(f64),
) -> Result<Exported, String> {
    let end = song_end(&job.tracks);
    if end <= 0.0 {
        return Err("the Arrangement is empty".into());
    }
    let stems = match options.what {
        What::Mix => Vec::new(),
        _ => stem_tracks(&job.tracks),
    };
    let mix = options.what != What::Stems;
    // Too long for the format: say so before hours of rendering.
    let frames = ((job.timeline.seconds_at(end, job.tempo) + TAIL_SECONDS) * RATE) as u64;
    if !opendj_engine::recorder::holds(options.format.file, options.format.depth, frames) {
        return Err(
            "the set is too long for one WAV file in this format: pick FLAC or fewer bits".into(),
        );
    }
    // Each render's share of the progress (a loudness target renders the
    // mix twice, which `one` counts as one).
    let parts = (stems.len() + usize::from(mix)).max(1) as f64;
    let mut done = 0.0;
    let mut exported = Exported::default();
    if mix {
        exported = one(&job, options.format, path, end, true, &|x| {
            progress(x / parts)
        })?;
        done += 1.0;
    }
    for &i in &stems {
        let mut tracks = job.tracks.clone();
        for (k, t) in tracks.iter_mut().enumerate() {
            t.solo = k == i;
        }
        let stem = Job {
            tracks,
            timeline: job.timeline.clone(),
            tempo: job.tempo,
            main_volume: job.main_volume,
            loudness: None,
        };
        let to = stem_path(path, i, &job.tracks[i].name);
        let x = one(&stem, options.format, &to, end, false, &|x| {
            progress((done + x) / parts)
        })
        .map_err(|e| {
            // What was finished stays on disk: say so.
            let n = exported.stems.len() + usize::from(mix);
            match n {
                0 => e,
                n => format!("{e} ({n} file{} written before that stay)", plural(n)),
            }
        })?;
        done += 1.0;
        if !mix {
            exported.seconds = x.seconds;
        }
        exported.stems.push(to);
    }
    Ok(exported)
}

/// One render of `job` from bar 1 to `end` and the tail, to `path`.
fn one(
    job: &Job,
    format: Format,
    path: &Path,
    end: f64,
    chapters: bool,
    progress: &dyn Fn(f64),
) -> Result<Exported, String> {
    let mut out = Out {
        file: AudioFile::create(path, format.file, format.depth, format.dither, RATE)
            .map_err(|e| format!("{}: {e}", path.display()))?,
        block: Vec::with_capacity(BLOCK),
        frames: 0,
        failed: None,
    };
    let mut put = |f: [f32; 2]| out.put(f);
    let mut exported = Exported::default();
    match job.loudness {
        None => {
            let mut meter = LoudnessMeter::new(RATE);
            pass(
                job,
                end,
                &mut |f| {
                    meter.push(f);
                    put(f);
                },
                progress,
            )?;
            exported.lufs = meter.finish().map(|l| l.lufs as f64);
        }
        Some((lufs, ceiling)) => {
            // Measure, then render again with the gain and the limiter.
            let mut meter = LoudnessMeter::new(RATE);
            let mut tp = TruePeak::new();
            let mut peak = 0f32;
            pass(
                job,
                end,
                &mut |f| {
                    meter.push(f);
                    peak = peak.max(tp.push(f));
                },
                &|x| progress(x / 2.0),
            )?;
            let before = meter.finish().map_or(lufs, |l| l.lufs as f64);
            let gain_db = (lufs - before).clamp(-24.0, 24.0);
            let peak_db = 20.0 * (peak.max(1e-9) as f64).log10();
            exported.limiting_db = (peak_db + gain_db - ceiling).max(0.0);
            let gain = 10f64.powf(gain_db / 20.0) as f32;
            let mut limiter = Limiter::new(RATE, 10f64.powf(ceiling / 20.0) as f32);
            let latency = limiter.latency();
            let mut after = LoudnessMeter::new(RATE);
            let (mut skipped, mut fed) = (0usize, 0usize);
            let mut emit = |y: [f32; 2], put: &mut dyn FnMut([f32; 2])| {
                if skipped < latency {
                    skipped += 1;
                } else {
                    after.push(y);
                    put(y);
                }
            };
            pass(
                job,
                end,
                &mut |f| {
                    fed += 1;
                    let y = limiter.process(f.map(|v| v * gain));
                    emit(y, &mut put);
                },
                &|x| progress(0.5 + x / 2.0),
            )?;
            for _ in 0..latency.min(fed) {
                let y = limiter.process([0.0; 2]);
                emit(y, &mut put);
            }
            exported.lufs = after.finish().map(|l| l.lufs as f64);
        }
    }
    exported.seconds = match out.finish() {
        Ok(frames) => frames as f64 / RATE,
        Err(e) => {
            // Half a file would pass for the song.
            let _ = std::fs::remove_file(path);
            return Err(e);
        }
    };
    if chapters {
        exported.chapters = write_chapters(job, path, exported.seconds);
    }
    Ok(exported)
}

/// The file a render writes to, a block at a time.
struct Out {
    file: AudioFile,
    block: Vec<[f32; 2]>,
    frames: u64,
    failed: Option<String>,
}

impl Out {
    fn put(&mut self, f: [f32; 2]) {
        if self.failed.is_some() {
            return;
        }
        self.block.push(f);
        self.frames += 1;
        if self.block.len() == BLOCK {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.file.full(self.block.len()) {
            self.failed = Some("longer than a WAV file can hold: FLAC has no limit".into());
        } else if let Err(e) = self.file.write(&self.block) {
            self.failed = Some(e.to_string());
        }
        self.block.clear();
    }

    /// Completes the file; returns its length in frames.
    fn finish(mut self) -> Result<u64, String> {
        if self.failed.is_none() && !self.block.is_empty() {
            self.flush();
        }
        match self.failed {
            Some(e) => Err(e),
            None => self
                .file
                .finish()
                .map(|_| self.frames)
                .map_err(|e| e.to_string()),
        }
    }
}

/// Plays the song through once from bar 1 to `end` and on for the tail,
/// handing every frame to `each`.
fn pass(
    job: &Job,
    end: f64,
    each: &mut dyn FnMut([f32; 2]),
    progress: &dyn Fn(f64),
) -> Result<(), String> {
    let mut tracks = job.tracks.clone();
    // Its own streams: the window's follow the window's playhead.
    let mut streams: Vec<Arc<Stream>> = Vec::new();
    for t in &mut tracks {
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
    let mut timeline = job.timeline.clone();
    timeline.brace.on = false;
    let (mut s, r) = Studio::new(&tracks, RATE, job.tempo);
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
    let has_plugins = tracks.iter().any(|t| {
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
        let c = Arc::new(Controls::new(&tracks, &[], commands, monitor.clone()));
        let p = Plugins::start(&tracks, RATE as u32, c.clone());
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
    send(Command::Timeline(Box::new(timeline)));
    send(Command::Tempo(job.tempo));
    send(Command::MainVolume(
        opendj_studio_engine::control::fader_gain(job.main_volume.clamp(0.0, 1.0)),
    ));
    send(Command::Audible(engine::audible(&tracks)));
    send(Command::Locate(0.0));
    // The commands (and plug-ins attaching) land, then play from bar 1.
    s.process(&mut out);
    s.process(&mut out);
    send(Command::Play(true));
    let mut frames: u64 = 0;
    let mut tail: Option<u64> = None;
    let tail_frames = (TAIL_SECONDS * RATE) as u64;
    let mut last = Instant::now();
    loop {
        wait_for(&streams);
        s.process(&mut out);
        for &f in &out {
            each(f);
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
    Ok(())
}

/// The song's chapters: a locator each, timed through the tempo lane, its
/// name split into artist and title at " – " or " - ".
pub fn chapters(timeline: &Timeline, tempo: f64) -> Vec<Chapter> {
    timeline
        .locators
        .iter()
        .map(|l| {
            let name = l.name.trim();
            let (artist, title) = name
                .split_once(" – ")
                .or_else(|| name.split_once(" - "))
                .map_or(("", name), |(a, t)| (a.trim(), t.trim()));
            Chapter {
                start: timeline.seconds_at(l.beat, tempo),
                artist: artist.to_string(),
                title: title.to_string(),
            }
        })
        .collect()
}

/// Writes the chapters beside the file at `path`: `<name>.cue`,
/// `<name> tracklist.txt` and, when they make YouTube chapters,
/// `<name> YouTube chapters.txt`. Returns the files written (none without
/// locators).
fn write_chapters(job: &Job, path: &Path, seconds: f64) -> Vec<std::path::PathBuf> {
    let list = chapters(&job.timeline, job.tempo);
    if list.is_empty() {
        return Vec::new();
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let audio = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut files = vec![
        (
            path.with_extension("cue"),
            set_chapters::cue_sheet(&list, &stem, &audio),
        ),
        (
            path.with_file_name(format!("{stem} tracklist.txt")),
            set_chapters::tracklist(&list),
        ),
    ];
    let (youtube, notes) = set_chapters::youtube(&list, seconds);
    if !notes.contains(&set_chapters::YoutubeNote::TooFew) {
        files.push((
            path.with_file_name(format!("{stem} YouTube chapters.txt")),
            youtube,
        ));
    }
    files
        .into_iter()
        .filter_map(|(p, text)| std::fs::write(&p, text).ok().map(|_| p))
        .collect()
}

/// Check my mix on the Arrangement: renders the song (without writing
/// it) and finds clipping, silence and level jumps between songs with
/// openDJ's set checks, plus clips whose file is missing. Each finding
/// with the beat it starts on, in song order.
pub fn check(job: Job, progress: &dyn Fn(f64)) -> Result<Vec<(f64, Finding)>, String> {
    let end = song_end(&job.tracks);
    if end <= 0.0 {
        return Err("the Arrangement is empty".into());
    }
    let (timeline, tempo) = (job.timeline.clone(), job.tempo);
    let secs = |beat: f64| timeline.seconds_at(beat, tempo);
    // Where each song plays alone, for comparing levels.
    let songs = opendj_studio_engine::tracklist::entries(&job.tracks);
    let stretches: Vec<Stretch> = songs
        .iter()
        .enumerate()
        .filter_map(|(k, e)| {
            let from = k
                .checked_sub(1)
                .map_or(e.start, |p| e.start.max(songs[p].end));
            let to = songs.get(k + 1).map_or(e.end, |n| e.end.min(n.start));
            let s = Stretch {
                start: secs(from),
                end: secs(to),
                title: job.tracks[e.track].arrangement[e.index].clip.name.clone(),
            };
            (s.end - s.start >= 3.0).then_some(s)
        })
        .collect();
    let mut found: Vec<Finding> = Vec::new();
    for t in job.tracks.iter().filter(|t| !t.muted) {
        for p in &t.arrangement {
            if let Some(a) = p.clip.audio.as_ref() {
                if a.data.is_none() && a.stream.is_none() {
                    found.push(Finding {
                        kind: CheckKind::Silence,
                        start: secs(p.start),
                        end: secs(p.end()),
                        text: format!("{} plays nothing: its file is missing", p.clip.name),
                        severity: Severity::Problem,
                    });
                }
            }
        }
    }
    // The song's frames, from a render on a thread of its own.
    let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<[f32; 2]>>(16);
    let (ptx, prx) = std::sync::mpsc::channel::<f64>();
    let worker = std::thread::spawn(move || {
        let mut block = Vec::with_capacity(BLOCK * 16);
        let tx2 = tx.clone();
        let r = pass(
            &job,
            end,
            &mut |f| {
                block.push(f);
                if block.len() >= BLOCK * 16 {
                    let _ = tx2.send(std::mem::replace(
                        &mut block,
                        Vec::with_capacity(BLOCK * 16),
                    ));
                }
            },
            &|x| {
                let _ = ptx.send(x);
            },
        );
        let _ = tx.send(block);
        r
    });
    let frames = rx.into_iter().flat_map(|b| {
        while let Ok(x) = prx.try_recv() {
            progress(x);
        }
        b.into_iter()
    });
    found.extend(opendj_engine::set_checks::check_audio(
        frames, RATE, &stretches,
    ));
    worker
        .join()
        .map_err(|_| "the check stopped".to_string())??;
    let mut out: Vec<(f64, Finding)> = found
        .into_iter()
        .map(|f| (beat_at(&timeline, tempo, f.start), f))
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(out)
}

/// The beat `seconds` into the song falls on, through the tempo lane.
fn beat_at(timeline: &Timeline, tempo: f64, seconds: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, seconds * 999.0 / 60.0 + 1.0);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if timeline.seconds_at(mid, tempo) < seconds {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}

/// Waits (up to [`WAIT`]) until every stream has the chunks around where
/// it plays and where it comes in.
fn wait_for(streams: &[Arc<Stream>]) {
    let started = Instant::now();
    while streams.iter().any(|s| !s.settled()) && started.elapsed() < WAIT {
        std::thread::sleep(Duration::from_millis(1));
    }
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
            vinyl: false,
            pitch: 0.0,
            begin: None,
            once: false,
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
            loudness: None,
        };
        let seconds = render(job(false), &path, &|_| {}).unwrap().seconds;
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

    #[test]
    fn check_my_mix_finds_the_gap_between_songs() {
        let mut a = tone_track(false);
        let mut late = a.arrangement[0].clone();
        // A second tone 8 beats (4 s) after the first ends.
        late.start = 10.0;
        a.arrangement.push(late);
        let job = Job {
            tracks: vec![a],
            timeline: Timeline::default(),
            tempo: 120.0,
            main_volume: opendj_studio_engine::recording::fader_position(1.0),
            loudness: None,
        };
        let found = check(job, &|_| {}).unwrap();
        let gap = found
            .iter()
            .find(|(_, f)| f.kind == CheckKind::Silence)
            .expect("the gap is found");
        assert!((gap.0 - 2.0).abs() < 0.5, "at beat {}", gap.0);
    }

    #[test]
    fn a_loudness_target_is_reached_and_locators_become_chapters() {
        let dir = std::env::temp_dir().join(format!("studio-export-lufs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mix.wav");
        let mut timeline = Timeline::default();
        for (beat, name) in [(0.0, "One – Tone"), (1.0, "Two – Tone"), (1.5, "Three")] {
            timeline
                .locators
                .push(opendj_studio_engine::arrangement::Locator {
                    name: name.into(),
                    beat,
                });
        }
        let job = Job {
            tracks: vec![tone_track(false)],
            timeline,
            tempo: 120.0,
            main_volume: opendj_studio_engine::recording::fader_position(1.0),
            loudness: Some((-14.0, -1.0)),
        };
        let x = render(job, &path, &|_| {}).unwrap();
        let lufs = x.lufs.unwrap();
        assert!((lufs + 14.0).abs() < 1.0, "{lufs}");
        // The tone's file, with a tail as long as the song.
        assert!((x.seconds - 1.0 - TAIL_SECONDS).abs() < 0.1);
        let cue = std::fs::read_to_string(dir.join("mix.cue")).unwrap();
        assert!(cue.contains("TITLE \"Tone\"") && cue.contains("PERFORMER \"One\""));
        assert!(
            cue.contains("INDEX 01 00:00:38"),
            "beat 1 at 120 BPM: {cue}"
        );
        let list = std::fs::read_to_string(dir.join("mix tracklist.txt")).unwrap();
        assert_eq!(list, "0:00 One - Tone\n0:00 Two - Tone\n0:00 Three\n");
        // Chapters closer than YouTube allows make none.
        assert!(!dir.join("mix YouTube chapters.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A track playing a one-second tone of `hz`.
    fn tone_of(name: &str, hz: f32, muted: bool) -> Track {
        let mut t = tone_track(muted);
        t.name = name.into();
        let rate = 48_000u32;
        let frames: Vec<[f32; 2]> = (0..rate)
            .map(|i| {
                let v = (i as f32 * hz * std::f32::consts::TAU / rate as f32).sin() * 0.25;
                [v, v]
            })
            .collect();
        let audio = opendj_engine::track::Audio::from_frames(rate, frames);
        t.arrangement[0].clip.audio.as_mut().unwrap().data = Some(Arc::new(audio));
        t
    }

    fn floats(path: &Path) -> Vec<f32> {
        let bytes = std::fs::read(path).unwrap();
        bytes[44..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect()
    }

    #[test]
    fn stems_line_up_and_add_up_to_the_mix() {
        let dir = std::env::temp_dir().join(format!("studio-export-stems-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Song.wav");
        let mut short = tone_of("Bass: sub", 110.0, false);
        // The bass stops halfway: its stem is still as long as the mix.
        short.arrangement[0].length = 1.0;
        let job = Job {
            tracks: vec![
                tone_of("Lead", 440.0, false),
                short,
                tone_of("Muted", 880.0, true),
                Track::new("Empty", Sound::Audio, vec![]),
            ],
            timeline: Timeline::default(),
            tempo: 120.0,
            main_volume: opendj_studio_engine::recording::fader_position(1.0),
            loudness: None,
        };
        let options = Options {
            what: What::Both,
            format: FORMATS[2].2,
        };
        let x = export(job, options, &path, &|_| {}).unwrap();
        // The muted track and the one without clips get no stem; names
        // are numbered by track and made safe for a file.
        assert_eq!(
            x.stems,
            vec![
                dir.join("Song - 01 Lead.wav"),
                dir.join("Song - 02 Bass_ sub.wav")
            ]
        );
        let mix = floats(&path);
        let lead = floats(&x.stems[0]);
        let bass = floats(&x.stems[1]);
        assert_eq!(mix.len(), lead.len());
        assert_eq!(mix.len(), bass.len());
        assert!(mix.iter().any(|v| v.abs() > 0.2), "the mix plays");
        assert!(bass.iter().any(|v| v.abs() > 0.1), "the bass plays");
        let worst = mix
            .iter()
            .zip(lead.iter().zip(&bass))
            .fold(0f32, |w, (m, (a, b))| w.max((m - a - b).abs()));
        assert!(worst < 1e-5, "stems differ from the mix by {worst}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stems_alone_write_no_mix_and_flac_decodes() {
        let dir = std::env::temp_dir().join(format!("studio-export-flac-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Song.flac");
        let job = Job {
            tracks: vec![tone_of("Lead", 440.0, false)],
            timeline: Timeline::default(),
            tempo: 120.0,
            main_volume: opendj_studio_engine::recording::fader_position(1.0),
            // A target is the mix's alone: stems stay as mixed.
            loudness: Some((-9.0, -1.0)),
        };
        let options = Options {
            what: What::Stems,
            format: FORMATS[3].2,
        };
        let x = export(job, options, &path, &|_| {}).unwrap();
        assert!(!path.exists(), "no mix was asked for");
        assert!(x.chapters.is_empty() && x.lufs.is_none());
        assert_eq!(x.stems, vec![dir.join("Song - 01 Lead.flac")]);
        let audio = opendj_engine::decode::decode(&x.stems[0]).unwrap();
        assert_eq!(audio.len() as f64, x.seconds * RATE);
        let peak = audio
            .decoded_chunks()
            .flatten()
            .fold(0f32, |p, f| p.max(f[0].abs()));
        // The 0.25 tone through the track's fader, not raised to -9 LUFS.
        assert!((0.15..0.26).contains(&peak), "as mixed, not raised: {peak}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn formats_have_the_names_the_window_and_the_command_line_use() {
        assert_eq!(Format::default(), FORMATS[1].2);
        assert_eq!(FORMATS[2].2.extension(), "wav");
        assert_eq!(FORMATS[4].2.extension(), "flac");
        assert!(!FORMATS[2].2.can_dither());
        assert!(FORMATS[0].2.dither && FORMATS[3].2.dither);
        assert_eq!(
            stem_path(Path::new("/x/My Song.wav"), 9, " Keys/Pad "),
            Path::new("/x/My Song - 10 Keys_Pad.wav")
        );
    }
}

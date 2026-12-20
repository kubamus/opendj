//! openDJ Studio: a clip-launching DAW on openDJ's engine. This is the
//! first test app (OpenSpec change add-opendj-studio, step 1): four tracks
//! by eight scenes of MIDI clips playing built-in sounds, launched on the
//! bar of the studio's own clock or of an Ableton Link session shared with
//! openDJ.
//!
//! `opendj-studio` opens the window. `opendj-studio --check` renders
//! offline and prints launch timing and CPU figures; `--render out.wav`
//! writes 32 bars of the demo set going through its scenes.
//!
//! The engine is in `opendj-studio-engine`, so openDJ can play a set too;
//! this crate adds the sound card, MIDI ports, Push and the window.

// The engine's modules, under their old paths.
use opendj_push as push;
pub use opendj_studio_engine::{
    als, clip, control, conv, dawproject, devices, engine, fx, link, plugins, rack, scale,
    set_file, simpler, sound, steps,
};

mod arrange_ui;
mod audio;
mod check;
mod collection;
mod dialog;
mod export;
mod freeze;
mod midi;
mod peaks;
mod piano;
mod rack_ui;
mod samples;
mod scanned;
mod settings;
mod skin;
mod tracklist_ui;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};

use clip::{AudioTo, Io, MidiFrom, Monitoring, SCENES, TRACKS};
use control::{Controls, Mix};
use engine::{Quantize, Studio};
use std::path::{Path, PathBuf};

slint::include_modules!();

thread_local! {
    /// A set to open once the window closes (Open… restarts the studio
    /// with it, so the sound card, Push and plug-ins start clean).
    static NEXT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// The demo set's tempo.
const TEMPO: f64 = 124.0;

/// Starts the studio with a new mixed set (File › New Mixed Set).
const NEW_MIX: &str = "--new-mix";

/// A new mixed set: two empty audio tracks, the decks songs are dragged
/// onto from the Tracklist.
fn mix_set() -> Vec<clip::Track> {
    (1..=2)
        .map(|n| {
            let mut t =
                clip::Track::new(&format!("Deck {n}"), clip::Sound::Audio, vec![None; SCENES]);
            t.color = Some([0x5d8cc9, 0xff8a65][n - 1]);
            t
        })
        .collect()
}

/// A set of audio tracks with nothing in the Session: one for mixing,
/// which opens on the Arrangement and the Tracklist.
fn is_mix_set(tracks: &[clip::Track]) -> bool {
    !tracks.is_empty()
        && tracks
            .iter()
            .all(|t| t.sound == clip::Sound::Audio && t.slots.iter().all(Option::is_none))
}

const TRACK_COLORS: [u32; TRACKS] = [0xff8a65, 0x4fc3f7, 0xb69cff, 0xf48fb1];

fn color(rgb: u32) -> Color {
    Color::from_rgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// What the device row calls a track's instrument.
fn device_name(sound: clip::Sound) -> String {
    match sound {
        clip::Sound::Drums(kit) => format!("Drum Kit · {kit}"),
        clip::Sound::Bass => "Bass Synth".into(),
        clip::Sound::Pad => "Pad Synth".into(),
        clip::Sound::Lead => "Lead Synth".into(),
        clip::Sound::Audio => "Audio".into(),
    }
}

/// A meter's next height (0..1 over -60..+6 dB) from its last height and
/// the peak since: jumps up, falls back about 20 dB a second.
fn meter(last: f32, peak: f32) -> f32 {
    let now = if peak > 0.0 {
        ((20.0 * peak.log10() + 60.0) / 66.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    now.max(last - 0.01)
}

/// A strip's peak before anything played.
const NO_PEAK: f32 = -200.0;

/// A peak in dB, louder of the last one and `peak` (linear).
fn peak_db(last: f32, peak: f32) -> f32 {
    if peak > 0.0 {
        last.max(20.0 * peak.log10())
    } else {
        last
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--check") => std::process::exit(check::run()),
        Some("--render") => {
            let path = args.get(1).map(String::as_str).unwrap_or("studio.wav");
            std::process::exit(check::render(path));
        }
        Some("--link-check") => std::process::exit(check::link()),
        Some("--als-info") => {
            let Some(path) = args.get(1) else {
                eprintln!("--als-info needs a .als file");
                std::process::exit(2);
            };
            match als::read(std::path::Path::new(path)) {
                Ok(set) => print!("{}", als::summary(&set)),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
            std::process::exit(0);
        }
        // A set or recording's Arrangement to a WAV file, without the window.
        Some("--export-audio") => {
            let (Some(set), Some(out)) = (args.get(1), args.get(2)) else {
                eprintln!("--export-audio needs a set or recording and a .wav file");
                std::process::exit(2);
            };
            let opened = match open_set(std::path::Path::new(set)) {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            };
            let job = export::Job {
                tracks: opened.tracks,
                timeline: opened.timeline,
                tempo: opened.tempo,
                main_volume: opened
                    .doc
                    .main_volume
                    .unwrap_or(opendj_studio_engine::recording::fader_position(1.0)),
            };
            match export::render(job, std::path::Path::new(out), &|_| {}) {
                Ok(seconds) => println!("wrote {out}: {seconds:.1} s"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
            std::process::exit(0);
        }
        // A set or recording's Arrangement to a DAWproject file.
        Some("--export-dawproject") => {
            let (Some(set), Some(out)) = (args.get(1), args.get(2)) else {
                eprintln!("--export-dawproject needs a set or recording and a .dawproject file");
                std::process::exit(2);
            };
            let opened = match open_set(std::path::Path::new(set)) {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            };
            let project = dawproject::Project {
                name: &opened.doc.name,
                tracks: &opened.tracks,
                returns: &opened.returns,
                timeline: &opened.timeline,
                tempo: opened.tempo,
                main_volume: opened
                    .doc
                    .main_volume
                    .unwrap_or(opendj_studio_engine::recording::fader_position(1.0)),
            };
            match dawproject::write(std::path::Path::new(out), &project) {
                Ok(w) => {
                    println!("wrote {out}: {} audio files", w.files);
                    for l in w.left_out {
                        println!("left out: {l}");
                    }
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
            std::process::exit(0);
        }
        Some("--push-preview") => {
            let path = args.get(1).map(String::as_str).unwrap_or("push.png");
            std::process::exit(check::push_preview(path));
        }
        Some(path) if !path.starts_with("--") || path == NEW_MIX => {}
        Some(other) => {
            eprintln!(
                "unknown option {other}; use a .als file, --check, --render <file.wav>, --export-audio <set> <file.wav>, --export-dawproject <set> <file.dawproject>, --link-check, --als-info <file.als> or --push-preview <file.png>"
            );
            std::process::exit(2);
        }
        None => {}
    }
    let opened = match args.first() {
        Some(flag) if flag == NEW_MIX => Opened {
            tracks: mix_set(),
            tempo: TEMPO,
            returns: vec![("A Return".into(), 0), ("B Return".into(), 0)],
            note: String::new(),
            doc: Doc::new("Mixed set".into(), None),
            timeline: Default::default(),
        },
        Some(path) => match open_set(Path::new(path)) {
            Ok(o) => o,
            Err(e) => {
                eprintln!("openDJ Studio: {e}");
                std::process::exit(1);
            }
        },
        None => Opened {
            tracks: clip::demo_set(),
            tempo: TEMPO,
            returns: vec![("A Return".into(), 0), ("B Return".into(), 0)],
            note: String::new(),
            doc: Doc::new("Untitled".into(), None),
            timeline: Default::default(),
        },
    };
    if let Err(e) = run_ui(opened) {
        eprintln!("openDJ Studio: {e}");
        std::process::exit(1);
    }
    // Open…: the studio again, with the set picked.
    if let Some(next) = NEXT.take() {
        let started = std::env::current_exe()
            .and_then(|exe| std::process::Command::new(exe).arg(next).spawn());
        if let Err(e) = started {
            eprintln!("openDJ Studio: can't open the set: {e}");
            std::process::exit(1);
        }
    }
}

/// A set to play: the demo, a Live set or one of the studio's own.
struct Opened {
    tracks: Vec<clip::Track>,
    tempo: f64,
    returns: Vec<(String, u32)>,
    /// For the status line: what didn't come in.
    note: String,
    doc: Doc,
    /// The Arrangement's tempo lane, locators and loop brace.
    timeline: opendj_studio_engine::arrangement::Timeline,
}

/// Which set the window has, and what it was saved with.
struct Doc {
    /// Its name, for the title and Save As.
    name: String,
    /// The studio's own file it saves to (a Live set or the demo asks
    /// where first).
    path: Option<PathBuf>,
    key: Option<scale::Key>,
    main_volume: Option<f32>,
}

impl Doc {
    fn new(name: String, path: Option<PathBuf>) -> Doc {
        Doc {
            name,
            path,
            key: None,
            main_volume: None,
        }
    }
}

fn is_studio_set(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(set_file::EXTENSION))
}

fn set_name(path: &Path) -> String {
    path.file_stem()
        .map_or(String::new(), |n| n.to_string_lossy().into())
}

/// One of the studio's own sets: its recordings decoded (samples load
/// with the window, as a Live set's).
fn open_studio_set(path: &Path) -> Result<Opened, String> {
    let set = set_file::read(path)?;
    if let Some(folder) = path.parent() {
        let _ = samples::SET_FOLDER.set(folder.to_path_buf());
    }
    let mut tracks = set.tracks;
    let missing = als::decode_audio(&mut tracks);
    for m in &missing {
        eprintln!("not found: {m}");
    }
    let name = set_name(path);
    let mut note = name.clone();
    if !missing.is_empty() {
        note += &format!(" · {} recordings not found", missing.len());
    }
    Ok(Opened {
        tracks,
        tempo: set.tempo,
        returns: set.returns,
        note,
        timeline: set.timeline,
        doc: Doc {
            name,
            path: Some(path.to_path_buf()),
            key: Some(set.key),
            main_volume: Some(set.main_volume),
        },
    })
}

/// A recording openDJ made (its first audio file): the decks as tracks,
/// from its control log (see `opendj_studio_engine::recording`).
fn is_recording(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        ["wav", "flac", "mp3", "aiff", "aif"]
            .iter()
            .any(|x| e.eq_ignore_ascii_case(x))
    })
}

fn open_recording(path: &Path) -> Result<Opened, String> {
    if !path.is_file() {
        return Err(format!("{}: not found", path.display()));
    }
    let relink = collection::relinker();
    let mut r = opendj_studio_engine::recording::open(path, true, SCENES, &|lt| {
        let old = lt.path.as_deref()?;
        relink(old, &lt.artist, &lt.title)
    });
    let missing = als::decode_audio(&mut r.tracks);
    for m in &missing {
        eprintln!("not found: {m}");
    }
    let name = set_name(path);
    let mut note = name.clone();
    if r.cue_only {
        note += " · no control log: the mix on one track, a locator per track";
    }
    if !missing.is_empty() {
        note += &format!(" · {} songs not found", missing.len());
    }
    Ok(Opened {
        tracks: r.tracks,
        tempo: r.tempo,
        returns: vec![("A Return".into(), 0), ("B Return".into(), 0)],
        note,
        doc: Doc::new(name, None),
        timeline: r.timeline,
    })
}

fn open_set(path: &Path) -> Result<Opened, String> {
    if is_studio_set(path) {
        return open_studio_set(path);
    }
    if is_recording(path) {
        return open_recording(path);
    }
    let mut set = als::read(path)?;
    if let Some(folder) = path.parent() {
        let _ = samples::SET_FOLDER.set(folder.to_path_buf());
    }
    let mut files: Vec<_> = set
        .tracks
        .iter()
        .flat_map(|t| t.slots.iter().flatten())
        .filter_map(|c| c.audio.as_ref().map(|a| a.path.clone()))
        .collect();
    files.sort();
    files.dedup();
    let files = files.len();
    let missing = als::decode_audio(&mut set.tracks);
    for m in &missing {
        eprintln!("not found: {m}");
    }
    for l in &set.left_out {
        eprintln!("left out: {l}");
    }
    let name = set_name(path);
    let mut note = name.clone();
    if !missing.is_empty() {
        note += &format!(" · {} of {files} recordings not found", missing.len());
    }
    if !set.left_out.is_empty() {
        note += " · Arrangement and some parts left out";
    }
    Ok(Opened {
        tracks: set.tracks,
        tempo: set.tempo,
        returns: set.returns,
        note,
        doc: Doc::new(name, None),
        timeline: Default::default(),
    })
}

fn run_ui(opened: Opened) -> Result<(), slint::PlatformError> {
    let Opened {
        tracks: mut set,
        tempo,
        returns,
        note,
        doc,
        timeline,
    } = opened;
    let mixing = is_mix_set(&set);
    let chosen = settings::audio();
    let rate = audio::rate(&chosen);
    // Drum Racks' samples, at the rate the studio runs at.
    let missing = als::load_kits(&mut set, rate);
    for m in &missing {
        eprintln!("drum sample not found: {m}");
    }
    let note = if missing.is_empty() {
        note
    } else {
        format!("{note} · {} drum samples not found", missing.len())
    };
    // Hybrid Reverbs' rooms, from the Live that's installed.
    let mut rooms = als::load_irs(&mut set, rate);
    for m in &rooms {
        eprintln!("reverb room not found: {m}");
    }
    // Simplers' samples count with them: files the set needs.
    for m in als::load_simplers(&mut set, rate) {
        eprintln!("Simpler sample not found: {m}");
        rooms.push(m);
    }
    let note = if rooms.is_empty() {
        note
    } else {
        format!("{note} · {} reverb rooms or samples not found", rooms.len())
    };
    let (mut studio, remote) = Studio::new(&set, rate, tempo);
    let mut link_clock = link::LinkClock::new(tempo, rate);
    let link = link_clock.handle();
    link_clock.set_latency(chosen.buffer as f64 / rate);
    studio.link = Some(link_clock);
    // The sound card input is for audio tracks and External Instruments: a
    // set without them (the demo) never asks for the microphone.
    // A mixed set's decks play files, so it doesn't ask either.
    let wants_input = !mixing
        && set.iter().any(|t| {
            t.sound == clip::Sound::Audio
                || t.devices
                    .iter()
                    .any(|d| matches!(d.builtin, Some(devices::Settings::External(_))))
        });
    let audio = audio::Audio::start(studio, &chosen, wants_input);
    ui(
        set, &returns, audio, chosen, remote, link, note, doc, timeline,
    )
}

/// The I/O pickers' channel lists for the sound card's channels.
fn show_channels(w: &AppWindow, ch: Channels) {
    w.set_in_channels(strings(
        in_channel_options(ch.inputs)
            .into_iter()
            .map(|(name, _)| name),
    ));
    w.set_out_channels(strings(out_pair_options(ch.outputs)));
}

const SAMPLE_RATES: [u32; 4] = opendj_engine::SAMPLE_RATES;
const BUFFER_SIZES: [u32; 6] = opendj_engine::BUFFER_SIZES;

/// The Audio settings page: the lists, the choices and what is running.
fn show_audio(w: &AppWindow, audio: &audio::Audio, c: &settings::AudioSettings) {
    let (outs, ins) = audio::devices();
    let default = "System default".to_string();
    w.set_out_devices(strings(std::iter::once(default.clone()).chain(outs)));
    w.set_in_devices(strings(
        ["None".to_string(), default.clone()].into_iter().chain(ins),
    ));
    w.set_rates(strings(
        std::iter::once("Device default".to_string())
            .chain(SAMPLE_RATES.iter().map(|r| format!("{r} Hz"))),
    ));
    w.set_buffers(strings(BUFFER_SIZES.iter().map(|b| {
        format!("{b} frames ({:.1} ms)", *b as f64 / audio.rate * 1000.0)
    })));
    let or_default = |s: &str| {
        if s.is_empty() {
            default.clone()
        } else {
            s.to_string()
        }
    };
    w.set_out_choice(or_default(&c.output).into());
    w.set_in_choice(c.input.as_deref().map_or("None".into(), or_default).into());
    w.set_rate_choice(
        c.sample_rate
            .map_or("Device default".into(), |r| format!("{r} Hz"))
            .into(),
    );
    w.set_buffer_choice(
        format!(
            "{} frames ({:.1} ms)",
            c.buffer,
            c.buffer as f64 / audio.rate * 1000.0
        )
        .into(),
    );
    let mut lines = vec![if audio.out_name.is_empty() {
        audio.status.clone()
    } else {
        format!(
            "Playing on {}: {} outputs at {} Hz.",
            audio.out_name, audio.out_channels, audio.rate as u32
        )
    }];
    if !audio.in_name.is_empty() {
        lines.push(format!(
            "Listening to {}: {} inputs.",
            audio.in_name, audio.in_channels
        ));
    }
    w.set_audio_info(lines.join("\n").into());
    let wanted = c.sample_rate.unwrap_or(audio.rate as u32);
    w.set_rate_note(if wanted != audio.rate as u32 && c.sample_rate.is_some() {
        "The new rate takes effect when the studio opens again.".into()
    } else {
        SharedString::new()
    });
}

/// The sound card's channel counts, for the I/O pickers.
#[derive(Clone, Copy, Default)]
struct Channels {
    inputs: usize,
    outputs: usize,
}

/// Input channels as Live lists them: each one, then each pair.
fn in_channel_options(n: usize) -> Vec<(String, (u16, bool))> {
    let n = n.max(2) as u16;
    let mono = (0..n).map(|c| (format!("{}", c + 1), (c, false)));
    let pairs = (0..n / 2).map(|p| (format!("{}/{}", 2 * p + 1, 2 * p + 2), (2 * p, true)));
    mono.chain(pairs).collect()
}

/// Output pairs: "1/2", "3/4", …
fn out_pair_options(n: usize) -> Vec<String> {
    (0..n.max(2) / 2)
        .map(|p| format!("{}/{}", 2 * p + 1, 2 * p + 2))
        .collect()
}

fn strings(v: impl IntoIterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        v.into_iter().map(SharedString::from).collect::<Vec<_>>(),
    ))
}

/// The MIDI From list: every input, between All Ins and No Input.
fn midi_froms(ports: &midi::Ports) -> Vec<String> {
    std::iter::once("All Ins".to_string())
        .chain(ports.inputs.iter().cloned())
        .chain(std::iter::once("No Input".to_string()))
        .collect()
}

/// The MIDI To list: No Output, then every output.
fn midi_tos(ports: &midi::Ports) -> Vec<String> {
    std::iter::once("No Output".to_string())
        .chain(ports.outputs.iter().cloned())
        .collect()
}

/// Applies a pick from a track's I/O section (see `io-pick` in the window).
fn pick_io(io: &mut Io, which: i32, k: usize, ch: Channels, ports: &midi::Ports) {
    match which {
        0 => io.audio_in = (k == 0).then(|| io.audio_in.unwrap_or((0, false))),
        1 => {
            if let Some((_, c)) = in_channel_options(ch.inputs).get(k) {
                io.audio_in = Some(*c);
            }
        }
        2 => {
            io.audio_to = match k {
                0 => AudioTo::Main,
                1 => match io.audio_to {
                    AudioTo::Ext(a) => AudioTo::Ext(a),
                    _ => AudioTo::Ext(0),
                },
                _ => AudioTo::SendsOnly,
            }
        }
        3 => {
            if matches!(io.audio_to, AudioTo::Ext(_)) {
                io.audio_to = AudioTo::Ext(2 * k as u16);
            }
        }
        4 => {
            io.midi_from = match k {
                0 => MidiFrom::All,
                k => match ports.inputs.get(k - 1) {
                    Some(p) => MidiFrom::Port(p.clone()),
                    None => MidiFrom::None,
                },
            }
        }
        5 => io.midi_channel = k.checked_sub(1).map(|c| c as u8),
        6 => {
            let channel = io.midi_to.as_ref().map_or(0, |m| m.1);
            io.midi_to = k
                .checked_sub(1)
                .and_then(|k| ports.outputs.get(k))
                .map(|p| (p.clone(), channel));
        }
        7 => {
            if let Some(m) = io.midi_to.as_mut() {
                m.1 = k.min(15) as u8;
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn ui(
    set: Vec<clip::Track>,
    returns: &[(String, u32)],
    audio: audio::Audio,
    chosen: settings::AudioSettings,
    remote: engine::Remote,
    link: Arc<rusty_link::AblLink>,
    note: String,
    doc: Doc,
    timeline: opendj_studio_engine::arrangement::Timeline,
) -> Result<(), slint::PlatformError> {
    let rate = audio.rate;
    let mixing = is_mix_set(&set);
    let channels = Rc::new(Cell::new(Channels {
        inputs: audio.in_channels,
        outputs: audio.out_channels,
    }));
    let audio = Rc::new(RefCell::new(audio));
    let chosen = Rc::new(RefCell::new(chosen));
    let n = set.len();
    let window = AppWindow::new()?;
    skin::install(&window);
    let monitor = remote.monitor.clone();
    let controls = Arc::new(Controls::new(
        &set,
        &TRACK_COLORS,
        remote.commands,
        monitor.clone(),
    ));
    if !timeline.is_empty() {
        controls.edit_timeline(|t| *t = timeline);
    }
    // Keyboards to tracks, tracks' notes to external synths.
    let router = Rc::new(midi::start(controls.clone(), remote.midi_out));
    let mut ports = router.ports();
    show_channels(&window, channels.get());
    window.set_midi_froms(strings(midi_froms(&ports)));
    window.set_midi_tos(strings(midi_tos(&ports)));
    // Plug-ins start in their helpers and join the tracks as they come up.
    let plugins = plugins::Plugins::start(&set, rate as u32, controls.clone());
    let tracks = Rc::new(VecModel::from(
        (0..set.len())
            .map(|i| track_row(&controls, &plugins, i, None))
            .collect::<Vec<_>>(),
    ));
    let slots = Rc::new(VecModel::from(
        (0..SCENES)
            .flat_map(|s| {
                let colors: Vec<u32> = set
                    .iter()
                    .enumerate()
                    .map(|(t, tr)| tr.color.unwrap_or(TRACK_COLORS[t % TRACKS]))
                    .collect();
                set.iter().enumerate().map(move |(t, track)| {
                    let clip = track.slots[s].as_ref();
                    SlotData {
                        name: clip.map_or(SharedString::new(), |c| c.name.as_str().into()),
                        color: color(colors[t]),
                        state: if clip.is_some() {
                            SlotState::Stopped
                        } else {
                            SlotState::Empty
                        },
                        beats: clip.map_or(0.0, |c| c.beats as f32),
                    }
                })
            })
            .collect::<Vec<_>>(),
    ));
    window.set_tracks(ModelRc::from(tracks.clone()));
    window.set_slots(ModelRc::from(slots.clone()));
    window.set_scenes(SCENES as i32);
    window.set_quantize(Quantize::Bar.label().into());
    if let Some(key) = doc.key {
        controls.edit_key(|k| *k = key);
    }
    if let Some(v) = doc.main_volume {
        controls.set_main_volume(v);
    }
    window.set_main_volume(controls.main_volume());
    // Save, Save As and Open.
    let note = Rc::new(RefCell::new(note));
    let returns_kept = returns.to_vec();
    let file = Rc::new(RefCell::new(FileState {
        saved: set_text(&controls, &returns_kept),
        doc,
    }));
    window.set_set_name(file.borrow().doc.name.as_str().into());
    window.set_mod_key(
        if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl+"
        }
        .into(),
    );
    {
        let (c, p, w, f, n) = (
            controls.clone(),
            plugins.clone(),
            window.as_weak(),
            file.clone(),
            note.clone(),
        );
        window.on_save_to(move |path| {
            let Some(w) = w.upgrade() else { return };
            let mut path = PathBuf::from(path.as_str());
            if !is_studio_set(&path) {
                let mut name = path.file_name().unwrap_or_default().to_os_string();
                name.push(".");
                name.push(set_file::EXTENSION);
                path.set_file_name(name);
            }
            match save_set(&c, &p, &returns_kept, &path) {
                Ok(text) => {
                    let mut f = f.borrow_mut();
                    f.saved = text;
                    f.doc.name = set_name(&path);
                    f.doc.path = Some(path);
                    w.set_set_name(f.doc.name.as_str().into());
                    *n.borrow_mut() = format!("{} saved", f.doc.name);
                }
                Err(e) => *n.borrow_mut() = format!("Not saved: {e}"),
            }
        });
    }
    {
        let (c, w, f, n) = (
            controls.clone(),
            window.as_weak(),
            file.clone(),
            note.clone(),
        );
        let returns = returns.to_vec();
        {
            let n = note.clone();
            window.on_export_done(move |text| *n.borrow_mut() = text.to_string());
        }
        window.on_file(move |action| {
            let Some(win) = w.upgrade() else { return };
            match action {
                // Open…, unless there are changes to save first.
                0 => {
                    if f.borrow().saved != set_text(&c, &returns) {
                        win.set_confirm_then(3);
                        win.set_confirm_open(true);
                    } else {
                        ask_open(&w);
                    }
                }
                // Save, or Save As… for a set that isn't one of ours yet.
                1 if f.borrow().doc.path.is_some() => {
                    let path = f.borrow().doc.path.clone().unwrap_or_default();
                    win.invoke_save_to(path.to_string_lossy().as_ref().into());
                }
                1 | 2 => {
                    let name = format!("{}.{}", f.borrow().doc.name, set_file::EXTENSION);
                    let w = w.clone();
                    dialog::save_file("Save the set as", &name, move |path| {
                        let path = path.to_string_lossy().to_string();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(w) = w.upgrade() {
                                w.invoke_save_to(path.into());
                            }
                        });
                    });
                }
                // From the unsaved-changes question: open without saving.
                3 => ask_open(&w),
                // New Mixed Set, unless there are changes to save first.
                4 => {
                    if f.borrow().saved != set_text(&c, &returns) {
                        win.set_confirm_then(5);
                        win.set_confirm_open(true);
                    } else {
                        win.invoke_open_path(NEW_MIX.into());
                    }
                }
                5 => win.invoke_open_path(NEW_MIX.into()),
                // Export Audio…: the Arrangement to a WAV file.
                6 => {
                    let job = export::Job {
                        tracks: c.snapshot(),
                        timeline: c.timeline(),
                        tempo: c.monitor.tempo(),
                        main_volume: c.main_volume(),
                    };
                    if export::song_end(&job.tracks) <= 0.0 {
                        *n.borrow_mut() = "Nothing on the Arrangement to export".into();
                        return;
                    }
                    let name = format!("{}.wav", f.borrow().doc.name);
                    let w = w.clone();
                    dialog::save_file("Export the Arrangement as", &name, move |path| {
                        export::start(job, path, move |done| {
                            let _ = slint::invoke_from_event_loop(move || {
                                if let Some(w) = w.upgrade() {
                                    w.invoke_export_done(done.into());
                                }
                            });
                        });
                    });
                }
                // Export DAWproject…: the Arrangement for other DAWs.
                9 => {
                    let tracks = c.snapshot();
                    if export::song_end(&tracks) <= 0.0 {
                        *n.borrow_mut() = "Nothing on the Arrangement to export".into();
                        return;
                    }
                    let timeline = c.timeline();
                    let tempo = c.monitor.tempo();
                    let main_volume = c.main_volume();
                    let returns = returns.clone();
                    let set_name = f.borrow().doc.name.clone();
                    let name = format!("{set_name}.{}", dawproject::EXTENSION);
                    let w = w.clone();
                    dialog::save_file("Export the Arrangement as", &name, move |path| {
                        // Packing the audio can take a while: off the window's thread.
                        std::thread::spawn(move || {
                            let project = dawproject::Project {
                                name: &set_name,
                                tracks: &tracks,
                                returns: &returns,
                                timeline: &timeline,
                                tempo,
                                main_volume,
                            };
                            let file = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let done = match dawproject::write(&path, &project) {
                                Ok(written) if written.left_out.is_empty() => {
                                    format!("Exported {file}")
                                }
                                Ok(written) => format!(
                                    "Exported {file}; left out: {}",
                                    written.left_out.join(", ")
                                ),
                                Err(e) => format!("Not exported: {e}"),
                            };
                            let _ = slint::invoke_from_event_loop(move || {
                                if let Some(w) = w.upgrade() {
                                    w.invoke_export_done(done.into());
                                }
                            });
                        });
                    });
                }
                _ => {}
            }
        });
    }
    {
        window.on_open_path(move |path| {
            NEXT.set(Some(PathBuf::from(path.as_str())));
            let _ = slint::quit_event_loop();
        });
    }
    for (i, (name, rgb)) in returns.iter().take(2).enumerate() {
        let c = if *rgb == 0 { None } else { Some(color(*rgb)) };
        if i == 0 {
            window.set_return_a(name.as_str().into());
            if let Some(c) = c {
                window.set_return_a_color(c);
            }
        } else {
            window.set_return_b(name.as_str().into());
            if let Some(c) = c {
                window.set_return_b_color(c);
            }
        }
    }

    let trash = RefCell::new(remote.trash);
    let push_status: push::Status = Arc::new(Mutex::new(String::new()));
    let push = push::start(controls.clone(), push_status.clone());

    {
        let c = controls.clone();
        window.on_launch_clip(move |t, s| c.launch(t as usize, s as usize));
    }
    // The piano roll in the bottom panel (or its own window).
    let piano = piano::Ctx::new(controls.clone(), &window);
    {
        let p = Rc::downgrade(&piano);
        window.on_open_notes(move |t, s| {
            if let Some(p) = p.upgrade() {
                p.open(t as usize, s as usize);
            }
        });
    }
    {
        let c = controls.clone();
        window.on_select(move |t, s| c.select(t as usize, usize::try_from(s).ok()));
    }
    {
        let c = controls.clone();
        window.on_launch_scene(move |s| c.launch_scene(s as usize));
    }
    {
        let c = controls.clone();
        window.on_stop_track(move |t| c.stop(t as usize));
    }
    {
        let c = controls.clone();
        window.on_stop_all(move || c.stop_all());
    }
    {
        let c = controls.clone();
        window.on_toggle_play(move || c.toggle_play());
    }
    {
        let c = controls.clone();
        window.on_tempo_step(move |d| c.tempo_step(d as f64));
    }
    {
        let link = link.clone();
        window.on_toggle_link(move || {
            let link = link.clone();
            // Opening and closing sockets: off the UI thread.
            std::thread::spawn(move || link.enable(!link.is_enabled()));
        });
    }
    {
        let c = controls.clone();
        window.on_next_quantize(move || {
            c.next_quantize();
        });
        let c = controls.clone();
        window.on_pick_quantize(move |i| {
            let want = ["None", "1/4", "1 Bar"].get(i as usize).copied();
            for _ in 0..3 {
                if Some(c.quantize().label()) == want {
                    break;
                }
                c.next_quantize();
            }
        });
        let c = controls.clone();
        window.on_toggle_metronome(move || c.toggle_metronome());
        let c = controls.clone();
        window.on_tap(move || {
            c.tap_tempo(std::time::Instant::now());
        });
        window.set_key_roots(strings(
            opendj_studio_engine::scale::NOTE_NAMES
                .iter()
                .map(|s| s.to_string()),
        ));
        window.set_key_scales(strings(
            opendj_studio_engine::scale::SCALES
                .iter()
                .map(|s| s.name.to_string()),
        ));
        let c = controls.clone();
        window.on_pick_key_root(move |i| c.edit_key(|k| k.root = (i.clamp(0, 11)) as u8));
        let c = controls.clone();
        window.on_pick_key_scale(move |i| {
            c.edit_key(|k| {
                k.scale = (i.max(0) as usize).min(opendj_studio_engine::scale::SCALES.len() - 1)
            })
        });
    }
    // The Arrangement: shown at the start when the set has one.
    let view = Rc::new(RefCell::new(arrange_ui::View::default()));
    // The Tracklist and the Collection, read from openDJ's library early.
    let panel = Rc::new(RefCell::new(tracklist_ui::Panel::default()));
    let _ = collection::songs();
    {
        let (c, v) = (controls.clone(), view.clone());
        window.on_tl_row_clicked(move |row| {
            if let Ok(row) = usize::try_from(row) {
                tracklist_ui::select_row(&c, &mut v.borrow_mut(), row);
            }
        });
        let (c, v) = (controls.clone(), view.clone());
        window.on_tl_row_double_clicked(move |row| {
            if let Ok(row) = usize::try_from(row) {
                tracklist_ui::locate_row(&c, &mut v.borrow_mut(), row);
            }
        });
        let v = view.clone();
        window.on_tl_edited(move |t, i| {
            let mut v = v.borrow_mut();
            v.selected = Some((t.max(0) as usize, i.max(0) as usize));
            v.dirty();
        });
        let pn = panel.clone();
        window.on_col_search(move |t| {
            let mut p = pn.borrow_mut();
            p.words = t.to_string();
        });
        let pn = panel.clone();
        window.on_col_toggle_bpm(move || {
            let mut p = pn.borrow_mut();
            p.bpm_on = !p.bpm_on;
        });
        let pn = panel.clone();
        window.on_col_toggle_key(move || {
            let mut p = pn.borrow_mut();
            p.key_on = !p.key_on;
        });
        let pn = panel.clone();
        window.on_col_pick_genre(move |i| {
            let genre = usize::try_from(i)
                .ok()
                .and_then(|i| collection::songs().and_then(|s| s.genres().into_iter().nth(i)));
            pn.borrow_mut().genre = genre;
        });
        let pn = panel.clone();
        window.on_col_song_pressed(move |row, toggle, run| {
            if let Ok(row) = usize::try_from(row) {
                tracklist_ui::press(&mut pn.borrow_mut(), row, toggle, run);
            }
        });
        let pn = panel.clone();
        window.on_col_song_picked(move |row| {
            if let Ok(row) = usize::try_from(row) {
                tracklist_ui::pick(&mut pn.borrow_mut(), row);
            }
        });
        let (c, pn, m, wk) = (
            controls.clone(),
            panel.clone(),
            monitor.clone(),
            window.as_weak(),
        );
        window.on_col_song_double_clicked(move |row| {
            if let (Some(w), Ok(row)) = (wk.upgrade(), usize::try_from(row)) {
                tracklist_ui::double_clicked(&w, &c, &pn.borrow(), row, m.tempo(), m.playing());
            }
        });
        let (c, pn, m, wk) = (
            controls.clone(),
            panel.clone(),
            monitor.clone(),
            window.as_weak(),
        );
        window.global::<SongDrag>().on_dropped(move || {
            if let Some(w) = wk.upgrade() {
                tracklist_ui::dropped(&w, &c, &pn.borrow(), m.tempo(), m.playing());
            }
        });
    }
    window.set_arrangement_shown(mixing || (0..n).any(|t| !controls.arrangement(t).is_empty()));
    if mixing {
        window.set_left_tab(1);
    }
    {
        let (c, v) = (controls.clone(), view.clone());
        window.on_arr_locate(move |b| {
            c.locate(b as f64);
            let mut v = v.borrow_mut();
            v.follow = true;
            v.dirty();
        });
        let v = view.clone();
        window.on_arr_select_clip(move |t, i| {
            v.borrow_mut().selected = Some((t as usize, i as usize))
        });
        let v = view.clone();
        window.on_arr_deselect(move || v.borrow_mut().selected = None);
        let (c, v) = (controls.clone(), view.clone());
        window.on_arr_clip_edit(move |t, i, what, value| {
            let (t, i) = (t as usize, i as usize);
            if let Some(start) = arrange_ui::edit_clip(&c, t, i, what, value as f64) {
                v.borrow_mut().selected = arrange_ui::find(&c, t, start).map(|i| (t, i));
            }
        });
        // Freeze a track, or unfreeze a frozen one. The render (or the
        // reload) runs on its own thread; its result waits in
        // `freeze::finished` until the window's thread swaps the track.
        let (c, p, n) = (controls.clone(), plugins.clone(), note.clone());
        window.on_arr_freeze_done(move || {
            for done in freeze::finished() {
                let t = done.track;
                let what = if done.was_frozen {
                    "Unfrozen"
                } else {
                    "Frozen"
                };
                *n.borrow_mut() = match done.result {
                    Ok(new) => {
                        let same = c.tracks().get(t).is_some_and(|i| i.name == done.name)
                            && c.frozen(t) == done.was_frozen;
                        if same && p.replace_track(t, new).is_some() {
                            format!("{what} {}", done.name)
                        } else {
                            format!("Not {}: the track changed", what.to_lowercase())
                        }
                    }
                    Err(e) => format!("Not {}: {e}", what.to_lowercase()),
                };
            }
        });
        let (c, p, n, f, wk) = (
            controls.clone(),
            plugins.clone(),
            note.clone(),
            file.clone(),
            window.as_weak(),
        );
        window.on_arr_freeze(move |t| {
            let t = t as usize;
            let Some(mut track) = c.snapshot().into_iter().nth(t) else {
                return;
            };
            let tell = {
                let wk = wk.clone();
                move || {
                    let wk = wk.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = wk.upgrade() {
                            w.invoke_arr_freeze_done();
                        }
                    });
                }
            };
            if track.frozen.is_some() {
                std::thread::spawn(move || {
                    let result = freeze::thaw(&track, rate).ok_or_else(|| "not frozen".to_string());
                    freeze::finish(freeze::Done {
                        track: t,
                        name: track.name.clone(),
                        was_frozen: true,
                        result,
                    });
                    tell();
                });
                return;
            }
            if freeze::busy() {
                *n.borrow_mut() = "Another track is freezing".into();
                return;
            }
            if !opendj_studio_engine::freeze::can_freeze(&track) {
                *n.borrow_mut() = format!("Nothing on {}'s Arrangement to freeze", track.name);
                return;
            }
            // Its plug-ins' sounds as they are now, to render and to keep.
            for (d, info) in track.devices.iter_mut().enumerate() {
                p.keep_sounds(t, d, info);
            }
            let folder = freeze::folder(f.borrow().doc.path.as_deref());
            let name = track.name.clone();
            freeze::start(
                track,
                c.timeline(),
                c.monitor.tempo(),
                folder,
                move |result| {
                    freeze::finish(freeze::Done {
                        track: t,
                        name,
                        was_frozen: false,
                        result,
                    });
                    tell();
                },
            );
        });
        let (c, n) = (controls.clone(), note.clone());
        window.on_arr_new_take(move |t| {
            let t = t.max(0) as usize;
            *n.borrow_mut() = match c.new_take(t) {
                Some(name) => {
                    format!("Kept the comp as {name}: edit away, pick it back from its lane")
                }
                None if c.frozen(t) => "Unfreeze the track to keep a take".into(),
                None => "Nothing on the Arrangement to keep as a take".into(),
            };
        });
        let c = controls.clone();
        window.on_arr_take_pick(move |t, k, a, b| {
            arrange_ui::pick_take(&c, t.max(0) as usize, k.max(0) as usize, a as f64, b as f64);
        });
        let c = controls.clone();
        window.on_arr_remove_take(move |t, k| {
            c.remove_take(t.max(0) as usize, k.max(0) as usize);
        });
        let v = view.clone();
        window.on_arr_fold(move |t| {
            let mut v = v.borrow_mut();
            let t = t as usize;
            if !v.folded.remove(&t) {
                v.folded.insert(t);
            }
        });
        let (c, m) = (controls.clone(), monitor.clone());
        window.on_arr_add_locator(move || arrange_ui::add_locator(&c, m.beat()));
        let c = controls.clone();
        window.on_arr_remove_locator(move |i| arrange_ui::remove_locator(&c, i.max(0) as usize));
        let c = controls.clone();
        window.on_arr_jump_locator(move |next| {
            c.jump_to_locator(next);
        });
        let v = view.clone();
        window.on_arr_pick_snap(move |i| v.borrow_mut().snap = i.max(0) as usize);
        let c = controls.clone();
        window.on_back_to_arrangement(move || c.back_to_arrangement());
        let (c, v) = (controls.clone(), view.clone());
        window.on_arr_delete(move |close_gap| {
            let sel = v.borrow_mut().selected.take();
            if let Some((t, i)) = sel {
                arrange_ui::delete(&c, t, i, close_gap);
            }
        });
        let (c, v, m) = (controls.clone(), view.clone(), monitor.clone());
        window.on_arr_split(move || {
            let sel = v.borrow().selected;
            arrange_ui::split(&c, sel, m.beat());
        });
    }
    {
        let c = controls.clone();
        window.on_mix(move |t, which, v| {
            if let Some(&m) = Mix::ALL.get(which as usize) {
                c.set_mix(t as usize, m, v);
            }
        });
    }
    {
        let c = controls.clone();
        window.on_main_volume_changed(move |v| c.set_main_volume(v));
    }
    {
        let c = controls.clone();
        window.on_param(move |t, i, v| c.set_param(t as usize, i as usize, v));
    }
    {
        let c = controls.clone();
        window.on_play_note(move |t, p, v| c.note(t as usize, p.clamp(0, 127) as u8, v));
    }
    {
        let c = controls.clone();
        window.on_toggle_device(move |t, d, on| c.set_device_on(t as usize, d as usize, on));
    }
    {
        let (c, r, ch) = (controls.clone(), router.clone(), channels.clone());
        window.on_io_pick(move |t, which, k| {
            let ports = r.ports();
            c.edit_io(t as usize, |io| {
                pick_io(io, which, k.max(0) as usize, ch.get(), &ports)
            });
        });
    }
    {
        let c = controls.clone();
        window.on_set_monitor(move |t, m| {
            if let Some(&m) = Monitoring::ALL.get(m as usize) {
                c.edit_io(t as usize, |io| io.monitor = m);
            }
        });
    }
    {
        let c = controls.clone();
        window.on_toggle_arm(move |t| c.toggle_arm(t as usize));
    }
    {
        let c = controls.clone();
        window.on_record(move || {
            let (t, s) = c.recording().unwrap_or_else(|| c.steps_slot());
            c.record(t, s);
        });
        let c = controls.clone();
        window.on_undo(move |redo| {
            c.undo(redo);
        });
    }
    {
        let c = controls.clone();
        window.on_toggle_mute(move |t| c.toggle_mute(t as usize));
        let c = controls.clone();
        window.on_toggle_solo(move |t| c.toggle_solo(t as usize, false));
    }
    {
        // Cues add up, as a DJ mixer's; the cue plays on outputs 3 and 4.
        let c = controls.clone();
        let weak = window.as_weak();
        window.on_toggle_cue(move |t| {
            let Some(w) = weak.upgrade() else { return };
            let rows = w.get_tracks();
            if let Some(mut row) = rows.row_data(t as usize) {
                row.cue = !row.cue;
                c.set_cue(t as usize, row.cue);
                rows.set_row_data(t as usize, row);
            }
        });
        let weak = window.as_weak();
        window.on_reset_peak(move |t| {
            let Some(w) = weak.upgrade() else { return };
            if t < 0 {
                w.set_main_peak(NO_PEAK);
                return;
            }
            let rows = w.get_tracks();
            if let Some(mut row) = rows.row_data(t as usize) {
                row.peak = NO_PEAK;
                rows.set_row_data(t as usize, row);
            }
        });
    }
    {
        let c = controls.clone();
        window.on_device_param(move |t, d, i, n| {
            let (t, d, i) = (t as usize, d as usize, i as usize);
            if let Some(p) = c.builtin(t, d).and_then(|s| rack_ui::param(&s, i)) {
                c.set_device_param(t, d, i, p.at_norm(n));
            }
        });
    }
    {
        let c = controls.clone();
        window.on_device_click(move |t, d, i| {
            let (t, d, i) = (t as usize, d as usize, i as usize);
            if let Some(p) = c.builtin(t, d).and_then(|s| rack_ui::param(&s, i)) {
                c.set_device_param(t, d, i, p.next());
            }
        });
    }
    {
        // An EQ Eight band's dot dragged on its graph: frequency across,
        // gain up and down (for the shapes with a gain). The panel names
        // the band by its Freq setting, so an EQ inside a rack works too
        // (its settings are the rack's inner ones).
        let c = controls.clone();
        window.on_device_drag(move |t, d, freq_at, x, y| {
            let (t, d, at) = (t as usize, d as usize, freq_at.max(1) as usize);
            let Some(s) = c.builtin(t, d) else {
                return;
            };
            // The band's Shape sits just before its Freq, its Gain after.
            let Some(shape) = rack_ui::param(&s, at - 1) else {
                return;
            };
            if !matches!(shape.unit, devices::Unit::Choice(n) if n == devices::SHAPES) {
                return;
            }
            let freq = devices::graph_freq(x.clamp(0.0, 1.0));
            c.set_device_param(t, d, at, freq);
            if devices::Shape::from_live(shape.value.round() as u8).has_gain() {
                let gain = devices::EQ_GAIN - y.clamp(0.0, 1.0) * 2.0 * devices::EQ_GAIN;
                c.set_device_param(t, d, at + 1, gain);
            }
        });
    }
    {
        let (p, c) = (plugins.clone(), controls.clone());
        window.on_open_device(move |t, d| {
            let (t, d) = (t as usize, d as usize);
            match c.builtin(t, d) {
                // An Amp or Cab: pick the file it plays, kept with its knobs.
                Some(mut s) if s.file_label().is_some() => {
                    let prompt = match s {
                        devices::Settings::Amp(_) => "Pick an amp capture (.nam)",
                        _ => "Pick a cabinet impulse response",
                    };
                    let (p, c) = (p.clone(), c.clone());
                    dialog::open_file(prompt, move |path| {
                        // The rate only checks the file plays.
                        if let Err(e) = s.pick_file(&path, 48_000.0) {
                            eprintln!("{}: {e}", path.display());
                            return;
                        }
                        let Some(mut info) = c.devices(t).get(d).cloned() else {
                            return;
                        };
                        if info.builtin.as_mut().is_some_and(|now| now.take_file(s)) {
                            p.replace(t, d, info);
                        }
                    });
                }
                _ => {
                    p.toggle_window(t, d);
                }
            }
        });
    }
    {
        let p = plugins.clone();
        window.on_open_inner(move |t, a, b, d| {
            p.toggle_inner_window(t as usize, a as usize, b.max(0) as usize, d.max(0) as usize);
        });
    }
    // Devices: the browser's, dragged onto tracks; a track's, moved,
    // copied or removed.
    let (instruments, effects, midi, all) = browser_devices();
    window.set_browser_instruments(ModelRc::new(VecModel::from(instruments)));
    window.set_browser_effects(ModelRc::new(VecModel::from(effects)));
    window.set_browser_midi_effects(ModelRc::new(VecModel::from(midi)));
    window.set_browser_all(ModelRc::new(VecModel::from(all)));
    // Plug-ins: those openDJ's scan found, instruments then effects.
    let scanned = Rc::new(scanned::load());
    window.set_browser_plugins(ModelRc::new(VecModel::from(plugin_items(&scanned))));
    // Search: devices, plug-ins and samples whose name (or maker, or kind)
    // holds every word typed, wherever they're listed.
    {
        let w = window.as_weak();
        window.on_browser_search(move |text| {
            let Some(w) = w.upgrade() else { return };
            let words: Vec<String> = text
                .to_lowercase()
                .split_whitespace()
                .map(String::from)
                .collect();
            let mut found: Vec<BrowserItem> = Vec::new();
            for list in [
                w.get_browser_all(),
                w.get_browser_plugins(),
                w.get_browser_samples(),
            ] {
                for item in list.iter() {
                    let hay = format!("{} {}", item.name, item.detail).to_lowercase();
                    let fits =
                        item.kind != 3 && words.iter().all(|word| hay.contains(word.as_str()));
                    if fits
                        && !found
                            .iter()
                            .any(|f| f.kind == item.kind && f.id == item.id && f.name == item.name)
                    {
                        found.push(item);
                    }
                }
            }
            w.set_browser_found(ModelRc::new(VecModel::from(found)));
        });
    }
    // Samples: found on their own thread, then listed.
    let sample_files: Arc<Mutex<Vec<std::path::PathBuf>>> = Arc::default();
    {
        let (w, files) = (window.as_weak(), sample_files.clone());
        let _ = std::thread::Builder::new()
            .name("samples".into())
            .spawn(move || {
                let found = samples::scan(&samples::folders());
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(w) = w.upgrade() else { return };
                    let items: Vec<BrowserItem> = found
                        .iter()
                        .enumerate()
                        .map(|(i, p)| BrowserItem {
                            name: p
                                .file_stem()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default()
                                .into(),
                            kind: 5,
                            detail: p
                                .extension()
                                .map(|e| e.to_string_lossy().to_lowercase())
                                .unwrap_or_default()
                                .into(),
                            id: i as i32 + 1,
                        })
                        .collect();
                    w.set_browser_samples(ModelRc::new(VecModel::from(items)));
                    if let Ok(mut f) = files.lock() {
                        *f = found;
                    }
                });
            });
    }
    {
        let p = plugins.clone();
        window.on_remove_device(move |t, d| {
            p.remove(t as usize, d as usize);
        });
    }
    // Racks: chains opened, edited and mapped.
    {
        let c = controls.clone();
        window.on_select_chain(move |t, a, b| {
            rack_ui::select_chain(&c, t as usize, a as usize, b.max(0) as usize)
        });
    }
    {
        let (c, p) = (controls.clone(), plugins.clone());
        window.on_remove_chain(move |t, a, b| {
            rack_ui::remove_chain(&c, &p, t as usize, a as usize, b.max(0) as usize)
        });
    }
    {
        let (c, p) = (controls.clone(), plugins.clone());
        window.on_remove_inner(move |t, a, b, d| {
            rack_ui::remove_inner(
                &c,
                &p,
                t as usize,
                a as usize,
                b.max(0) as usize,
                d.max(0) as usize,
            )
        });
    }
    {
        let c = controls.clone();
        window.on_toggle_map(move |t, a| rack_ui::toggle_map(&c, t as usize, a as usize));
    }
    {
        let c = controls.clone();
        window.on_pick_macro(move |t, a, m| {
            rack_ui::pick_macro(&c, t as usize, a as usize, m.max(0) as usize)
        });
    }
    {
        let (c, p) = (controls.clone(), plugins.clone());
        window.on_map_knob(move |t, a, i| {
            rack_ui::map_knob(&c, &p, t as usize, a as usize, i.max(0) as usize)
        });
    }
    {
        let (p, c, w) = (plugins.clone(), controls.clone(), window.as_weak());
        let (a, ch) = (audio.clone(), chosen.clone());
        window.global::<Drag>().on_dropped(move || {
            let Some(w) = w.upgrade() else { return };
            let d = w.global::<Drag>();
            let to_track = d.get_to_track();
            let Ok(to_track) = usize::try_from(to_track) else {
                return;
            };
            // A plug-in from the browser: it starts in its own helper.
            let plugin = (d.get_from_track() < 0)
                .then(|| usize::try_from(d.get_item() - PLUGIN_ITEMS - 1).ok())
                .flatten()
                .and_then(|i| scanned.get(i).cloned());
            if let Some(device) = plugin {
                let place = usize::try_from(d.get_to_place()).ok();
                if let Ok(at) = usize::try_from(d.get_to_rack()) {
                    let into = rack_ui::Into {
                        track: to_track,
                        at,
                        chain: usize::try_from(d.get_to_chain()).ok(),
                        place,
                    };
                    rack_ui::drop_in(&c, &p, into, rack_ui::Source::New(Box::new(device)), false);
                } else if p.drop_new(to_track, place, device).is_some() {
                    c.select_track(to_track);
                }
                return;
            }
            let from = if d.get_from_track() >= 0 {
                plugins::From::Chain(
                    d.get_from_track() as usize,
                    d.get_from_device().max(0) as usize,
                )
            } else {
                plugins::From::Browser(d.get_item().max(1) as usize - 1)
            };
            let place = usize::try_from(d.get_to_place()).ok();
            // Into a rack's chain (or a new chain), or out of one.
            let to_rack = usize::try_from(d.get_to_rack()).ok();
            let to_chain = usize::try_from(d.get_to_chain()).ok();
            let from_inner = (d.get_from_chain() >= 0 && d.get_from_track() >= 0).then(|| {
                (
                    d.get_from_track() as usize,
                    d.get_from_rack().max(0) as usize,
                    d.get_from_chain() as usize,
                    d.get_from_device().max(0) as usize,
                )
            });
            if d.get_kind() != 5 {
                if let Some(at) = to_rack {
                    let source = if let Some((t, a, b, x)) = from_inner {
                        rack_ui::Source::Inner(t, a, b, x)
                    } else if let plugins::From::Chain(t, x) = from {
                        rack_ui::Source::Chain(t, x)
                    } else {
                        let i = d.get_item().max(1) as usize - 1;
                        let Some((name, s)) = devices::catalog().into_iter().nth(i) else {
                            return;
                        };
                        rack_ui::Source::New(Box::new(clip::DeviceInfo {
                            name: name.into(),
                            kind: "Built-in".into(),
                            on: true,
                            plugin: None,
                            builtin: Some(s),
                        }))
                    };
                    let into = rack_ui::Into {
                        track: to_track,
                        at,
                        chain: to_chain,
                        place,
                    };
                    rack_ui::drop_in(&c, &p, into, source, d.get_copy());
                    return;
                }
                if let Some(inner) = from_inner {
                    rack_ui::drag_out(&c, &p, inner, to_track, place, d.get_copy());
                    return;
                }
            }
            if d.get_kind() == 5 {
                // A sample: it plays on a Simpler, the track's own if it
                // has one (keeping its settings), else a new one.
                let Some(path) = sample_files
                    .lock()
                    .ok()
                    .and_then(|f| f.get(d.get_item().max(1) as usize - 1).cloned())
                else {
                    return;
                };
                let sample = match opendj_engine::sampler::Sample::load(&path, rate) {
                    Ok(s) => Arc::new(s),
                    Err(e) => {
                        eprintln!("{}: {e}", path.display());
                        return;
                    }
                };
                // Into a rack's chain: a new Simpler there.
                if let Some(at) = to_rack {
                    let device = clip::DeviceInfo {
                        name: path
                            .file_stem()
                            .map_or("Simpler".into(), |n| n.to_string_lossy().to_string()),
                        kind: "Built-in".into(),
                        on: true,
                        plugin: None,
                        builtin: Some(devices::Settings::Simpler(simpler::SimplerSettings {
                            path: Some(path),
                            sample: Some(sample),
                            ..Default::default()
                        })),
                    };
                    let into = rack_ui::Into {
                        track: to_track,
                        at,
                        chain: to_chain,
                        place,
                    };
                    rack_ui::drop_in(&c, &p, into, rack_ui::Source::New(Box::new(device)), false);
                    return;
                }
                let chain = c.devices(to_track);
                // Onto a Drum Rack: a pad (the one it was let go on, else
                // the next free one).
                let drum = chain.iter().find(|d| {
                    matches!(&d.builtin, Some(devices::Settings::Rack(r)) if r.kind == rack::Kind::Drum)
                });
                if let Some(mut info) = drum.cloned() {
                    let Some(devices::Settings::Rack(r)) = info.builtin.as_mut() else {
                        return;
                    };
                    let pad = u8::try_from(d.get_to_pad()).ok();
                    if rack::put_sample(r, pad, path, sample).is_some()
                        && p.drop_new(to_track, place, info).is_some()
                    {
                        c.select_track(to_track);
                    }
                    return;
                }
                let mut s = chain
                    .into_iter()
                    .find_map(|d| match d.builtin {
                        Some(devices::Settings::Simpler(s)) => Some(s),
                        _ => None,
                    })
                    .unwrap_or_default();
                // Named after its sample, as Live does.
                let name = path
                    .file_stem()
                    .map_or("Simpler".into(), |n| n.to_string_lossy().to_string());
                s.path = Some(path);
                s.sample = Some(sample);
                let device = clip::DeviceInfo {
                    name,
                    kind: "Built-in".into(),
                    on: true,
                    plugin: None,
                    builtin: Some(devices::Settings::Simpler(s)),
                };
                if p.drop_new(to_track, place, device).is_some() {
                    c.select_track(to_track);
                }
                return;
            }
            let dropped = plugins::Dropped {
                from,
                to_track,
                place,
                copy: d.get_copy(),
            };
            if let Some(external) = p.drop_device(dropped) {
                c.select_track(to_track);
                if external {
                    a.borrow_mut().want_input(&ch.borrow());
                }
            }
        });
    }

    // Settings: the Audio page.
    let audio_status = Rc::new(RefCell::new(audio.borrow().status.clone()));
    show_audio(&window, &audio.borrow(), &chosen.borrow());
    {
        let w = window.as_weak();
        let (a, ch) = (audio.clone(), chosen.clone());
        window.on_settings_opened(move || {
            if let Some(w) = w.upgrade() {
                show_audio(&w, &a.borrow(), &ch.borrow());
            }
        });
    }
    {
        let w = window.as_weak();
        let (a, chosen, ch, st) = (
            audio.clone(),
            chosen.clone(),
            channels.clone(),
            audio_status.clone(),
        );
        window.on_settings_pick(move |field, k| {
            let Some(w) = w.upgrade() else { return };
            let k = k.max(0) as usize;
            let (outs, ins) = audio::devices();
            let mut c = chosen.borrow_mut();
            let before = c.clone();
            match field {
                // System default, then the devices.
                0 => {
                    c.output = k
                        .checked_sub(1)
                        .and_then(|k| outs.get(k))
                        .cloned()
                        .unwrap_or_default()
                }
                // None, System default, then the devices.
                1 => {
                    c.input = match k {
                        0 => None,
                        1 => Some(String::new()),
                        k => ins.get(k - 2).cloned().or(Some(String::new())),
                    }
                }
                // Device default, then the rates.
                2 => c.sample_rate = k.checked_sub(1).and_then(|k| SAMPLE_RATES.get(k)).copied(),
                3 => {
                    c.buffer = BUFFER_SIZES
                        .get(k)
                        .copied()
                        .unwrap_or(settings::DEFAULT_BUFFER)
                }
                _ => {}
            }
            if *c == before {
                return;
            }
            settings::save_audio(&c);
            // A new rate waits for the next opening; the rest moves now.
            if field != 2 {
                let mut audio = a.borrow_mut();
                audio.open(&c);
                ch.set(Channels {
                    inputs: audio.in_channels,
                    outputs: audio.out_channels,
                });
                *st.borrow_mut() = audio.status.clone();
                show_channels(&w, ch.get());
            }
            show_audio(&w, &a.borrow(), &c);
        });
    }

    let timer = slint::Timer::default();
    let w = window.as_weak();
    let mut seen = 0u64;
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(33),
        move || {
            let Some(w) = w.upgrade() else { return };
            let now = router.ports();
            if now != ports {
                w.set_midi_froms(strings(midi_froms(&now)));
                w.set_midi_tos(strings(midi_tos(&now)));
                ports = now;
            }
            // Programs the audio thread replaced are dropped here.
            while trash.borrow_mut().pop().is_ok() {}
            controls.record_tick();
            let rec = controls.recording();
            w.set_rec_track(rec.map_or(-1, |r| r.0 as i32));
            w.set_rec_scene(rec.map_or(-1, |r| r.1 as i32));
            for s in 0..SCENES {
                for t in 0..n {
                    let i = s * n + t;
                    let state = match monitor.slot(t, s) {
                        engine::SlotState::Empty => SlotState::Empty,
                        engine::SlotState::Stopped => SlotState::Stopped,
                        engine::SlotState::Queued => SlotState::Queued,
                        engine::SlotState::Playing => SlotState::Playing,
                    };
                    if let Some(mut row) = slots.row_data(i) {
                        if row.state != state {
                            row.state = state;
                            slots.set_row_data(i, row);
                        }
                    }
                }
            }
            // Mixer, knobs and selection: from either the window or Push.
            let version = controls.version();
            let changed = version != seen;
            seen = version;
            if changed {
                // Clips Push made or changed in Steps mode.
                for i in 0..slots.row_count() {
                    let (t, sc) = (i % n, i / n);
                    let info = controls.clip_info(t, sc);
                    if let Some(mut row) = slots.row_data(i) {
                        let name: SharedString = info
                            .as_ref()
                            .map_or(SharedString::new(), |(n, _)| n.as_str().into());
                        let beats = info.as_ref().map_or(0.0, |(_, b)| *b as f32);
                        if row.name != name || row.beats != beats {
                            row.name = name;
                            row.beats = beats;
                            slots.set_row_data(i, row);
                        }
                    }
                }
                w.set_selected_track(controls.selected_track() as i32);
                w.set_selected_scene(controls.selected_scene().map_or(-1, |s| s as i32));
                w.set_main_volume(controls.main_volume());
                w.set_quantize(controls.quantize().label().into());
            }
            for t in 0..tracks.row_count() {
                if let Some(mut row) = tracks.row_data(t) {
                    let progress = monitor.progress(t);
                    let stopping = monitor.stopping(t);
                    let [pl, pr] = monitor.take_peaks(t);
                    let level = meter(row.level, pl);
                    let level_r = meter(row.level_r, pr);
                    let peak = peak_db(row.peak, pl.max(pr));
                    if changed {
                        row = TrackData {
                            progress: row.progress,
                            stopping: row.stopping,
                            level: row.level,
                            level_r: row.level_r,
                            peak: row.peak,
                            cue: row.cue,
                            ..track_row(&controls, &plugins, t, Some(&row))
                        };
                    }
                    if changed
                        || (row.progress - progress).abs() > 0.002
                        || row.stopping != stopping
                        || (row.level - level).abs() > 0.005
                        || (row.level_r - level_r).abs() > 0.005
                        || (row.peak - peak).abs() > 0.05
                    {
                        row.progress = progress;
                        row.stopping = stopping;
                        row.level = level;
                        row.level_r = level_r;
                        row.peak = peak;
                        tracks.set_row_data(t, row);
                    }
                }
            }
            piano.tick(changed);
            if changed {
                w.set_metronome(controls.metronome());
                let key = controls.key();
                w.set_key_root(
                    opendj_studio_engine::scale::NOTE_NAMES[key.root as usize % 12].into(),
                );
                w.set_key_scale(key.scale().name.into());
            }
            let tempo = monitor.tempo();
            w.set_clock(
                arrange_ui::clock(
                    controls
                        .timeline()
                        .seconds_at(monitor.beat().max(0.0), tempo),
                )
                .into(),
            );
            if w.get_browser_shown() && w.get_left_tab() == 1 {
                tracklist_ui::refresh(
                    &w,
                    &controls,
                    &view.borrow(),
                    &mut panel.borrow_mut(),
                    tempo,
                );
            }
            if w.get_arrangement_shown() {
                w.set_arr_off(!monitor.all_arranged(n));
                arrange_ui::refresh(
                    &w,
                    &controls,
                    &mut view.borrow_mut(),
                    tempo,
                    monitor.playing(),
                    monitor.beat(),
                    &|t| monitor.arranged(t),
                );
            }
            let [ml, mr] = monitor.take_main_peaks();
            w.set_main_level(meter(w.get_main_level(), ml));
            w.set_main_level_r(meter(w.get_main_level_r(), mr));
            w.set_main_peak(peak_db(w.get_main_peak(), ml.max(mr)));
            let beat = monitor.beat();
            let bar = (beat / engine::QUANTUM).floor();
            let in_bar = beat.rem_euclid(engine::QUANTUM).floor();
            w.set_position(format!("{}.{}", bar as i64 + 1, in_bar as i64 + 1).into());
            w.set_tempo(format!("{:.1}", monitor.tempo()).into());
            w.set_playing(monitor.playing());
            w.set_blink(beat.rem_euclid(1.0) < 0.5);
            w.set_link(link.is_enabled());
            w.set_peers(link.num_peers() as i32);
            w.set_load(format!("{:.0}%", monitor.load() * 100.0).into());
            let push = push_status.lock().map(|s| s.clone()).unwrap_or_default();
            let note = note.borrow();
            let exporting = export::status();
            let line = [
                exporting.as_str(),
                note.as_str(),
                audio_status.borrow().as_str(),
                push.as_str(),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
            if w.get_status().as_str() != line {
                w.set_status(line.into());
            }
        },
    );

    let result = window.run();
    // Push back to Live before the sound stops.
    drop(push);
    drop(audio);
    result
}

/// The window's set and its text as last saved or opened, to tell when
/// there are changes to save.
struct FileState {
    doc: Doc,
    saved: String,
}

/// The set as the file would have it, without plug-ins' sounds (asking
/// each helper for its sound is for saving only).
fn set_text(c: &Controls, returns: &[(String, u32)]) -> String {
    let set = set_file::SetFile {
        format: set_file::FORMAT,
        tempo: c.monitor.tempo(),
        key: c.key(),
        main_volume: c.main_volume(),
        returns: returns.to_vec(),
        tracks: c.snapshot(),
        timeline: c.timeline(),
        decks: Vec::new(),
    };
    serde_json::to_string(&set).unwrap_or_default()
}

/// Writes the set to `path`, with each plug-in's sound as it is now.
/// Returns the set's text without those sounds, as [`set_text`] makes it.
fn save_set(
    c: &Controls,
    p: &plugins::Plugins,
    returns: &[(String, u32)],
    path: &Path,
) -> Result<String, String> {
    let mut tracks = c.snapshot();
    for (t, track) in tracks.iter_mut().enumerate() {
        for (d, info) in track.devices.iter_mut().enumerate() {
            p.keep_sounds(t, d, info);
        }
    }
    let set = set_file::SetFile {
        format: set_file::FORMAT,
        tempo: c.monitor.tempo(),
        key: c.key(),
        main_volume: c.main_volume(),
        returns: returns.to_vec(),
        tracks,
        timeline: c.timeline(),
        decks: Vec::new(),
    };
    set_file::write(path, &set)?;
    Ok(set_text(c, returns))
}

/// Asks for a set to open (one of ours or a Live set).
fn ask_open(w: &slint::Weak<AppWindow>) {
    let w = w.clone();
    dialog::open_file("Open a set", move |path| {
        let path = path.to_string_lossy().to_string();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(w) = w.upgrade() {
                w.invoke_open_path(path.into());
            }
        });
    });
}

/// Puts `new` in `old`'s model when it has as many rows, so the lists on
/// screen keep their items (a knob being dragged stays under the pointer).
fn reuse<T: Clone + PartialEq + 'static>(old: Option<&ModelRc<T>>, new: Vec<T>) -> ModelRc<T> {
    if let Some(old) = old {
        if let Some(m) = old.as_any().downcast_ref::<VecModel<T>>() {
            if m.row_count() == new.len() {
                for (i, v) in new.into_iter().enumerate() {
                    if m.row_data(i).as_ref() != Some(&v) {
                        m.set_row_data(i, v);
                    }
                }
                return old.clone();
            }
        }
    }
    ModelRc::new(VecModel::from(new))
}

/// The device rows: the old model while no row changed (a knob being
/// dragged changes only its panel's list, in place), else a new one, since
/// a row changed in place isn't always shown again.
fn reuse_rows(old: Option<&ModelRc<DeviceData>>, new: Vec<DeviceData>) -> ModelRc<DeviceData> {
    if let Some(o) = old {
        let same = o.row_count() == new.len()
            && new
                .iter()
                .enumerate()
                .all(|(i, n)| o.row_data(i).as_ref() == Some(n));
        if same {
            return o.clone();
        }
    }
    ModelRc::new(VecModel::from(new))
}

/// A knob or switch on a built-in device's panel.
fn knob_data(i: usize, p: &devices::Param) -> KnobData {
    KnobData {
        index: i as i32,
        name: p.name.as_str().into(),
        value: p.norm(),
        text: p.text().into(),
        bipolar: p.bipolar,
        toggle: p.unit == devices::Unit::Toggle,
        on: p.unit == devices::Unit::Toggle && p.value >= 0.5,
        mapped: 0,
    }
}

/// Fills a device row's panel from its built-in settings.
fn device_row(
    mut row: DeviceData,
    s: Option<&devices::Settings>,
    old: Option<&DeviceData>,
) -> DeviceData {
    let Some(s) = s else {
        return row;
    };
    let params = s.params();
    let all: Vec<KnobData> = params
        .iter()
        .enumerate()
        .map(|(i, p)| knob_data(i, p))
        .collect();
    let layout = s.knob_layout();
    let knobs: Vec<KnobData> = match &layout {
        Some((order, _)) => order.iter().filter_map(|&i| all.get(i).cloned()).collect(),
        None => params
            .iter()
            .zip(&all)
            .filter(|(p, _)| !p.is_switch())
            .map(|(_, k)| k.clone())
            .collect(),
    };
    // Switches on the left; Wavetable's lists (its waves) are knobs only.
    let lists_as_knobs = matches!(s, devices::Settings::Wavetable(_));
    let switches: Vec<KnobData> = params
        .iter()
        .zip(&all)
        .enumerate()
        .filter(|(i, (p, _))| {
            p.is_switch()
                && !(lists_as_knobs && layout.as_ref().is_some_and(|(order, _)| order.contains(i)))
        })
        .map(|(_, (_, k))| k.clone())
        .collect();
    let eq = matches!(s, devices::Settings::Eq8(_));
    let rows = if knobs.len() > 8 {
        3
    } else if knobs.len() > 3 {
        2
    } else {
        1
    };
    let cols = layout.map_or(knobs.len().div_ceil(rows).max(1), |(_, c)| c);
    let mut dots = Vec::new();
    if let Some((curve, top, bottom)) = s.curve() {
        let y = |db: f32| ((top - db) / (top - bottom) * 100.0).clamp(-2.0, 102.0);
        let mut path = String::new();
        for (i, db) in curve.iter().enumerate() {
            let x = i as f32 / (curve.len() - 1) as f32 * 300.0;
            path += &format!("{} {x:.1} {:.1} ", if i == 0 { "M" } else { "L" }, y(*db));
        }
        row.curve = path.into();
        row.zero = y(0.0);
        if let devices::Settings::Eq8(e) = s {
            dots = e
                .bands
                .iter()
                .enumerate()
                .map(|(b, band)| {
                    let at = if band.shape.has_gain() {
                        band.gain_db
                    } else {
                        e.response(48_000.0, band.freq as f64) - e.gain_db
                    };
                    DotData {
                        band: b as i32,
                        x: devices::graph_place(band.freq),
                        y: y(at.clamp(bottom, top)) / 100.0,
                        on: band.on,
                        gain: band.shape.has_gain(),
                    }
                })
                .collect();
        }
    }
    let graph = !row.curve.is_empty() && !eq;
    // A rack: its chains (or pads) beside its macros.
    let (switches, rack_width) = if let devices::Settings::Rack(r) = s {
        use rack::{Kind, BRANCH_PARAMS, MACROS};
        row.rack = match r.kind {
            Kind::Audio => 1,
            Kind::Instrument => 2,
            Kind::Drum => 3,
            Kind::Midi => 4,
        };
        let chains: Vec<ChainData> = r
            .branches
            .iter()
            .enumerate()
            .map(|(b, c)| ChainData {
                name: c.name.as_str().into(),
                volume: format!("{:+.1} dB", c.volume_db).into(),
                zone: match r.kind {
                    Kind::Instrument if c.keys != (0, 127) => format!(
                        "{}-{}",
                        simpler::key_name(c.keys.0),
                        simpler::key_name(c.keys.1)
                    )
                    .into(),
                    _ => "".into(),
                },
                on: c.on,
                solo: c.solo,
                index: (MACROS + b * BRANCH_PARAMS) as i32,
            })
            .collect();
        // Pads from C1 (36) up, as Push lays them out.
        let pads: Vec<PadData> = (36u8..52)
            .map(|note| {
                let b = r.pad(note).map(|i| &r.branches[i]);
                PadData {
                    note: note as i32,
                    name: b
                        .map_or_else(|| simpler::key_name(note), |b| b.name.clone())
                        .into(),
                    filled: b.is_some(),
                    chain: r.pad(note).map_or(-1, |i| i as i32),
                }
            })
            .collect();
        row.chains = reuse(old.map(|o| &o.chains), chains);
        row.pads = reuse(old.map(|o| &o.pads), pads);
        (Vec::new(), 200.0)
    } else {
        (switches, 0.0)
    };
    row.panel_width = if eq {
        560.0
    } else {
        (if switches.is_empty() { 0.0 } else { 96.0 }
            + cols as f32 * 58.0
            + if graph { 190.0 } else { 0.0 }
            + rack_width
            + 20.0)
            .max(150.0)
    };
    row.builtin = true;
    row.eq = eq;
    row.cols = cols as i32;
    row.rows = rows as i32;
    row.params = reuse(old.map(|o| &o.params), all);
    row.knobs = reuse(old.map(|o| &o.knobs), knobs);
    row.switches = reuse(old.map(|o| &o.switches), switches);
    row.dots = reuse(old.map(|o| &o.dots), dots);
    row
}

/// Browser items for scanned plug-ins have ids from here on (above the
/// studio's own devices).
const PLUGIN_ITEMS: i32 = 100_000;

/// The browser's Plug-ins list: instruments, then effects, each with its
/// format and maker.
fn plugin_items(found: &[clip::DeviceInfo]) -> Vec<BrowserItem> {
    let item = |i: usize, d: &clip::DeviceInfo| {
        let vendor = d.plugin.as_ref().map_or("", |p| p.vendor.as_str());
        BrowserItem {
            name: d.name.as_str().into(),
            kind: if control::is_instrument(d) { 0 } else { 1 },
            detail: if vendor.is_empty() {
                d.kind.clone()
            } else {
                format!("{} · {vendor}", d.kind)
            }
            .into(),
            id: PLUGIN_ITEMS + i as i32 + 1,
        }
    };
    let heading = |name: &str| BrowserItem {
        name: name.into(),
        kind: 3,
        detail: "".into(),
        id: 0,
    };
    let mut out = Vec::new();
    for (name, instruments) in [("Instruments", true), ("Effects", false)] {
        let items: Vec<BrowserItem> = found
            .iter()
            .enumerate()
            .filter(|(_, d)| control::is_instrument(d) == instruments)
            .map(|(i, d)| item(i, d))
            .collect();
        if !items.is_empty() {
            out.push(heading(name));
            out.extend(items);
        }
    }
    out
}

/// The browser's lists of the studio's own devices: instruments, audio
/// effects, and All (headings between). The built-in sounds can't be
/// dragged yet.
/// The browser's lists: instruments, audio effects, MIDI effects, and All.
fn browser_devices() -> (
    Vec<BrowserItem>,
    Vec<BrowserItem>,
    Vec<BrowserItem>,
    Vec<BrowserItem>,
) {
    let item = |name: &str, kind: i32, detail: &str, id: i32| BrowserItem {
        name: name.into(),
        kind,
        detail: detail.into(),
        id,
    };
    let mut instruments: Vec<BrowserItem> = ["Drum Kit", "Bass Synth", "Pad Synth", "Lead Synth"]
        .into_iter()
        .map(|n| item(n, 0, "built in", 0))
        .collect();
    let mut effects = Vec::new();
    let mut midi = Vec::new();
    for (i, (name, s)) in devices::catalog().into_iter().enumerate() {
        if s.is_instrument() {
            let detail = if s.plays_notes() {
                "sampler"
            } else {
                "hardware synth"
            };
            instruments.push(item(name, 0, detail, i as i32 + 1));
        } else if s.is_midi_effect() {
            midi.push(item(name, 2, "", i as i32 + 1));
        } else {
            effects.push(item(name, 1, "", i as i32 + 1));
        }
    }
    let mut all = vec![item("Instruments", 3, "", 0)];
    all.extend(instruments.iter().cloned());
    all.push(item("Audio Effects", 3, "", 0));
    all.extend(effects.iter().cloned());
    all.push(item("MIDI Effects", 3, "", 0));
    all.extend(midi.iter().cloned());
    all.push(item("Plug-ins", 3, "", 0));
    (instruments, effects, midi, all)
}

fn track_row(
    c: &Controls,
    plugins: &plugins::Plugins,
    t: usize,
    old: Option<&TrackData>,
) -> TrackData {
    let info = &c.tracks()[t];
    let devices = c.devices(t);
    // MIDI effects lead the chain; they show before the instrument.
    let midi_count = control::midi_effects(&devices);
    // The rack whose chain shows beside it.
    let open = rack_ui::open_chain(t, &devices);
    let rows: Vec<DeviceData> = devices
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let state = plugins.state(t, i);
            let running = state == Some(plugins::State::Running);
            let builtin = d.builtin.clone();
            let note = match &state {
                Some(plugins::State::Running) => {
                    if d.plugin.as_ref().is_some_and(|p| p.state.is_some()) {
                        "Playing, with the set's sound".to_string()
                    } else {
                        "Playing".to_string()
                    }
                }
                Some(s) => s.text(),
                None if d.plugin.is_some() => "Plug-in".to_string(),
                None => match builtin.as_ref().and_then(|b| b.file_label()) {
                    Some(file) => file,
                    None if builtin.is_some() => String::new(),
                    None if d.name.ends_with("Drum Rack)") || d.name == "Drum Rack" => {
                        "Its pads play as the track's kit".to_string()
                    }
                    None => "Live device: no built-in match yet".to_string(),
                },
            };
            let before = old.and_then(|o| {
                if i < o.midi_count as usize {
                    o.midi_chain.row_data(i)
                } else {
                    o.chain.row_data(i - o.midi_count as usize)
                }
            });
            let mut row = device_row(
                DeviceData {
                    name: d.name.as_str().into(),
                    kind: d.kind.as_str().into(),
                    note: note.into(),
                    on: d.on,
                    instrument: control::is_instrument(d),
                    midi: control::is_midi_effect(d),
                    // An Amp or Cab opens its file picker.
                    can_open: running || builtin.as_ref().is_some_and(|b| b.file_label().is_some()),
                    open_chain: open.filter(|o| o.0 == i).map_or(-1, |o| o.1 as i32),
                    mapping: rack_ui::mapping(t, i).map_or(-1, |m| m as i32),
                    ..DeviceData::default()
                },
                builtin.as_ref(),
                before.as_ref(),
            );
            if let (Some(m), Some(devices::Settings::Rack(r))) =
                (rack_ui::mapping(t, i), builtin.as_ref())
            {
                row.ranges = rack_ui::ranges(r, m);
            }
            row
        })
        .collect();
    let (inner, chain_name) = open
        .and_then(|(at, b)| match &devices[at].builtin {
            Some(devices::Settings::Rack(r)) => Some((
                rack_ui::inner_rows(r, b, old.map(|o| &o.inner), &|d| {
                    plugins.inner_state(t, at, b, d)
                }),
                r.branches
                    .get(b)
                    .map(|x| x.name.clone())
                    .unwrap_or_default(),
            )),
            _ => None,
        })
        .unwrap_or_default();
    let params: Vec<ParamData> = (0..sound::PARAMS)
        .map(|i| ParamData {
            name: c.param_name(t, i).into(),
            value: c.param(t, i),
            text: c.param_text(t, i).into(),
        })
        .collect();
    let volume = c.mix(t, Mix::Volume);
    let pan = c.mix(t, Mix::Pan);
    let io = c.io(t);
    TrackData {
        audio_from: if io.audio_in.is_some() {
            "Ext. In"
        } else {
            "No Input"
        }
        .into(),
        in_channel: io.in_channel_text().into(),
        midi_from: match &io.midi_from {
            MidiFrom::All => "All Ins".into(),
            MidiFrom::Port(p) => p.as_str().into(),
            MidiFrom::None => "No Input".into(),
        },
        midi_channel: match io.midi_channel {
            Some(c) => format!("Ch. {}", c + 1).into(),
            None => "All Channels".into(),
        },
        monitor: Monitoring::ALL
            .iter()
            .position(|&m| m == io.monitor)
            .unwrap_or(1) as i32,
        armed: io.armed,
        muted: c.muted(t),
        solo: c.soloed(t),
        audio_to: match io.audio_to {
            AudioTo::Main => "Main",
            AudioTo::Ext(_) => "Ext. Out",
            AudioTo::SendsOnly => "Sends Only",
        }
        .into(),
        out_channel: match io.audio_to {
            AudioTo::Ext(a) => format!("{}/{}", a + 1, a + 2).into(),
            _ => SharedString::new(),
        },
        midi_to: io
            .midi_to
            .as_ref()
            .map_or("No Output".into(), |(p, _)| p.as_str().into()),
        midi_to_channel: io
            .midi_to
            .as_ref()
            .map_or(SharedString::new(), |(_, ch)| format!("{}", ch + 1).into()),
        name: info.name.as_str().into(),
        color: color(info.color),
        progress: c.monitor.progress(t),
        stopping: c.monitor.stopping(t),
        device: if info.pads.is_empty() {
            device_name(info.sound)
        } else {
            format!("Drum Rack · {} pads", info.pads.len())
        }
        .into(),
        drums: info.drums(),
        audio: info.audio(),
        external: devices
            .iter()
            .any(|d| matches!(d.builtin, Some(devices::Settings::External(_)))),
        kind: if info.audio() { "AUDIO" } else { "MIDI" }.into(),
        input: io.input_text(info.audio()).into(),
        midi_chain: reuse_rows(old.map(|o| &o.midi_chain), rows[..midi_count].to_vec()),
        midi_count: midi_count as i32,
        chain: reuse_rows(old.map(|o| &o.chain), rows[midi_count..].to_vec()),
        rack_at: open.map_or(-1, |o| o.0 as i32),
        rack_chain: open.map_or(-1, |o| o.1 as i32),
        chain_name: chain_name.into(),
        inner: reuse_rows(old.map(|o| &o.inner), inner),
        plugin_instrument: devices.iter().any(|d| {
            d.plugin.as_ref().is_some_and(|p| p.instrument)
                || d.builtin
                    .as_ref()
                    .is_some_and(devices::Settings::plays_notes)
        }),
        level: 0.0,
        level_r: 0.0,
        peak: old.map_or(NO_PEAK, |o| o.peak),
        cue: old.is_some_and(|o| o.cue),
        volume,
        volume_text: control::fader_text(volume).into(),
        pan,
        pan_text: control::pan_text(pan).into(),
        send_a: c.mix(t, Mix::SendA),
        send_b: c.mix(t, Mix::SendB),
        params: ModelRc::new(VecModel::from(params)),
    }
}

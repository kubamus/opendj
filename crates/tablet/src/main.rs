//! openDJ for tablets, iPad first: a very small DJ app on openDJ's engine.
//!
//! Two decks laid out as the desktop's 2-Deck decks (the header with the
//! phrase counter, hot cue pads in two banks, beat loops, beat jumps and
//! loop rolls, the loop unit, the tempo fader with key lock and SYNC), the
//! tracks in one folder, a crossfader and waveforms, in the desktop app's
//! look; hot cues are kept between launches. Under the decks, panels for
//! the desktop's mixer, the effects, stems and the desktop's Automix. And, for now, two
//! controllers: the Pioneer DDJ-FLX4 and the Allen & Heath Xone:K2 (see
//! `controllers.txt`), whose browse knobs and LOAD buttons pick and load
//! tracks. Audio plugins (AUv3 on iPadOS) in the FX slots and on a Synth
//! channel. The desktop app's other parts (add-on programs,
//! stems with Python, the library database, HID controllers) are left out.
//!
//! It runs on the desktop too (`cargo run -p opendj-tablet`), to try
//! changes without an iPad. See `crates/tablet/README.md` for the iPad
//! build.

// The desktop's beat and phrase counter, shared as it is.
#[allow(dead_code)]
#[path = "../../app/src/beat_counter.rs"]
mod beat_counter;
// The desktop's Automix, shared as it is: it mixes decks A and B through
// the crossfader, from the tablet's own list (see `Queue`).
#[allow(dead_code)]
#[path = "../../app/src/automix.rs"]
mod automix;
#[allow(dead_code)]
#[path = "../../app/src/automix_phrases.rs"]
mod automix_phrases;
mod cues;
mod folder;
mod library;
mod models;
mod plugins;
mod session;
mod settings;
mod shared;
mod wave;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use opendj_control::{ControlHandle, ControlRegistry};
use opendj_engine::{deck_group, AudioEngine, AudioSetup, Role, Route, Track};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};

slint::include_modules!();

// Ableton Link and the time-stretcher bring C++ code; iOS links its C++
// library only when asked.
#[cfg(target_os = "ios")]
#[link(name = "c++")]
unsafe extern "C" {}

const DECKS: usize = 2;
/// Seconds of track across the scrolling waveforms.
const SPAN: f64 = 8.0;
/// How long an alert stays in the status line.
const ALERT_TIME: Duration = Duration::from_secs(6);

/// Where the tracks are: `OPENDJ_MUSIC` if set; on iPadOS the folder
/// picked with Folder, else the app's own Documents folder, which the Files
/// app shows as On My iPad › openDJ; elsewhere the user's Music folder.
fn music_folder() -> PathBuf {
    if let Some(dir) = std::env::var_os("OPENDJ_MUSIC").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(dir) = folder::restore() {
        return dir;
    }
    let home = opendj_engine::paths::home_dir().unwrap_or_default();
    if cfg!(target_os = "ios") {
        home.join("Documents")
    } else {
        opendj_engine::scan::default_music_dir().unwrap_or(home)
    }
}

/// `m:ss`.
fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The folder's name, for the track list's heading.
fn folder_name(folder: &std::path::Path) -> String {
    folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| n != "Documents" || !cfg!(target_os = "ios"))
        .unwrap_or_else(|| "On My iPad".into())
}

/// Takes the presses or steps a controller has left on `c`.
fn take(c: &ControlHandle) -> f64 {
    let v = c.get();
    if v != 0.0 {
        c.set(0.0);
    }
    v
}

/// The controller files the app uses, one per line (see `controllers.txt`;
/// an App Store build, `controllers-store.txt`).
#[cfg(not(feature = "store"))]
const CONTROLLER_FILES: &str = include_str!("../controllers.txt");
#[cfg(feature = "store")]
const CONTROLLER_FILES: &str = include_str!("../controllers-store.txt");

fn controller_files() -> impl Iterator<Item = &'static str> {
    CONTROLLER_FILES
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// A folder with only the supported controllers' files, copied from the
/// mappings folder (bundled beside the app on iPadOS, the repository's
/// `res/controllers` on the desktop), so no other mapping is picked.
fn controllers_dir() -> Option<PathBuf> {
    let from = opendj_controllers::default_mappings_dir()?;
    let to = opendj_engine::paths::cache_base()?
        .join(opendj_engine::paths::app_folder_name())
        .join("tablet-controllers");
    let _ = std::fs::remove_dir_all(&to);
    std::fs::create_dir_all(&to).ok()?;
    for file in controller_files() {
        if let Some(dir) = to.join(file).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::copy(from.join(file), to.join(file)) {
            eprintln!("controller file {file}: {e}");
        }
    }
    Some(to)
}

/// The CONTROLLER menu's rows: each MIDI device seen and what runs it.
fn controller_rows(controllers: Option<&opendj_controllers::Controllers>) -> Vec<ControllerRow> {
    let Some(c) = controllers else {
        return Vec::new();
    };
    c.ports()
        .into_iter()
        .map(|p| {
            let (status, ok) = match (&p.running, &p.problem, &p.mapping_file) {
                (Some(m), _, _) => (format!("Running {m}"), true),
                (None, Some(problem), _) => (problem.clone(), false),
                (None, None, Some(file)) => (format!("{file} didn't start"), false),
                (None, None, None) if p.keys => ("A keyboard: no mapping".to_string(), false),
                (None, None, None) => ("Not supported on the iPad yet".to_string(), false),
            };
            ControllerRow {
                name: p.name.into(),
                status: status.into(),
                ok,
            }
        })
        .collect()
}

/// The outputs for a device with `channels` channels, as picked in the
/// AUDIO menu: the master on its pair and the headphones on theirs (on a
/// controller's own four-channel sound card, 1-2 and 3-4 at first).
fn audio_setup(channels: u16) -> AudioSetup {
    let audio = settings::audio().fitted(channels);
    let mut setup = AudioSetup::default();
    setup.routes[0].pair = audio.master;
    if let Some(pair) = audio.phones {
        setup.routes.push(Route {
            role: Role::Headphones,
            device: String::new(),
            pair,
        });
    }
    setup.buffer_frames = Some(settings::BUFFERS[audio.buffer]);
    session::set_buffer(settings::BUFFERS[audio.buffer]);
    setup
}

/// What the AUDIO pill says for `channels`.
fn outputs_text(channels: u16) -> String {
    settings::audio().fitted(channels).text()
}

/// Shows the AUDIO menu's state: the output, its channels, the picks.
fn show_audio(w: &AppWindow, channels: u16) {
    let audio = settings::audio().fitted(channels);
    w.set_outputs(outputs_text(channels).into());
    w.set_phones(audio.phones.is_some());
    w.set_audio_device(session::output_name().into());
    w.set_audio_channels(channels as i32);
    w.set_audio_master(audio.master as i32);
    w.set_audio_phones(audio.phones.map_or(-1, i32::from));
    w.set_audio_buffer(audio.buffer as i32);
}

/// What the engine says about its output: the device, rate and buffer it
/// plays through, or why there is no sound; and any route's own trouble.
fn audio_status(engine: &AudioEngine) -> String {
    let mut lines = vec![engine.status()];
    for (route, note) in ["Master", "Headphones"].iter().zip(engine.route_status()) {
        if !note.is_empty() && note != lines[0] {
            lines.push(format!("{route}: {note}"));
        }
    }
    lines.retain(|l| !l.is_empty());
    lines.join("\n")
}

/// Up to two letters for a cover tile: the artist's initials, else the
/// title's.
fn initials(track: &Track) -> String {
    let from = if track.artist.trim().is_empty() {
        &track.title
    } else {
        &track.artist
    };
    from.split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .flat_map(char::to_uppercase)
        .take(2)
        .collect()
}

/// The controls one deck is played with.
struct DeckControls {
    play: ControlHandle,
    cue: ControlHandle,
    cue_lit: ControlHandle,
    position: ControlHandle,
    bpm: ControlHandle,
    rate: ControlHandle,
    rate_range: ControlHandle,
    rate_dir: ControlHandle,
    loop_size: ControlHandle,
    looping: ControlHandle,
    loop_start: ControlHandle,
    loop_end: ControlHandle,
    /// A controller's LOAD button for this deck.
    load: ControlHandle,
}

impl DeckControls {
    fn new(reg: &ControlRegistry, deck: usize) -> Self {
        let g = deck_group(deck);
        let get = |item: &str| {
            reg.get(&g, item)
                .unwrap_or_else(|| panic!("the engine has no {g},{item}"))
        };
        Self {
            play: get("play"),
            cue: get("cue_default"),
            cue_lit: get("cue_indicator"),
            position: get("playposition"),
            bpm: get("bpm"),
            rate: get("rate"),
            rate_range: get("rateRange"),
            rate_dir: get("rate_dir"),
            loop_size: get("beatloop_size"),
            looping: get("loop_enabled"),
            loop_start: get("loop_start_position"),
            loop_end: get("loop_end_position"),
            load: reg.free(&g, "LoadSelectedTrack"),
        }
    }
}

impl DeckControls {
    /// The tempo against the track's own, "+1.2%".
    fn tempo_text(&self) -> String {
        let dir = if self.rate_dir.get() < 0.0 { -1.0 } else { 1.0 };
        let percent = self.rate.get() * self.rate_range.get() * dir * 100.0;
        // No "-0.0%".
        let percent = if percent.abs() < 0.05 { 0.0 } else { percent };
        format!("{percent:+.1}%")
    }

    /// What the loop unit shows: the beat loop size, or while a loop made
    /// with IN and OUT plays, its own length.
    fn loop_text(&self, track: &Track) -> String {
        let size = self.loop_size.get();
        let beats = self
            .looping
            .get_bool()
            .then(|| track.beat_at(self.loop_end.get()) - track.beat_at(self.loop_start.get()))
            .filter(|beats| (beats - size).abs() > 0.01)
            .unwrap_or(size);
        loop_label(beats)
    }
}

/// "4", "1/2", "3.5": a loop length in beats.
fn loop_label(beats: f64) -> String {
    if beats >= 1.0 {
        format!("{}", (beats * 100.0).round() / 100.0)
    } else if beats > 0.0 {
        format!("1/{}", (1.0 / beats).round())
    } else {
        String::new()
    }
}

/// The header's beat and phrase counter for `track` at `seconds`.
fn beat_count(
    track: &Track,
    seconds: f64,
    playing: bool,
    phrases: &[(f64, opendj_waveform::PhraseKind)],
) -> BeatCount {
    let Some(c) = beat_counter::count(track, seconds, phrases) else {
        return BeatCount::default();
    };
    let color = |k| slint::Color::from_argb_encoded(0xff00_0000 | beat_counter::kind_color(k));
    BeatCount {
        shown: true,
        playing,
        beat: c.beat as i32,
        bar: c.bar_in_group as i32,
        last_bar: c.bars_left == 1,
        label: c.label().into(),
        countdown: c.countdown().into(),
        next_text: c.next_text().into(),
        next_color: c
            .next
            .map_or(slint::Color::from_rgb_u8(0x9e, 0x9e, 0xa3), color),
        kind_name: c.kind.map_or("BEAT", beat_counter::kind_name).into(),
        has_kind: c.kind.is_some(),
        kind_color: c.kind.map_or(slint::Color::default(), color),
        ..Default::default()
    }
}

/// Controls the desktop's parts find by name (see `Controls` in
/// crates/app/ui/controls.slint).
#[derive(Default)]
struct Resolved {
    handles: Vec<ControlHandle>,
    by_name: HashMap<(String, String), i32>,
}

/// Binds the `Controls` global to the engine's controls, as the desktop
/// app does. Returns a number that moves whenever any control the window
/// reads changes, to bump `Controls.tick` with.
fn bind_controls(window: &AppWindow, registry: Arc<ControlRegistry>) -> impl Fn() -> u64 {
    let handles: Rc<RefCell<Resolved>> = Default::default();
    let controls = window.global::<Controls>();
    let get = {
        let handles = handles.clone();
        move |i: i32| -> Option<ControlHandle> {
            usize::try_from(i)
                .ok()
                .and_then(|i| handles.borrow().handles.get(i).cloned())
        }
    };
    {
        let handles = handles.clone();
        controls.on_resolve(move |group, key| {
            let k = (group.to_string(), key.to_string());
            let mut h = handles.borrow_mut();
            if let Some(i) = h.by_name.get(&k) {
                return *i;
            }
            let Some(handle) = registry.get(&k.0, &k.1) else {
                eprintln!("the window refers to unknown control {},{}", k.0, k.1);
                return -1;
            };
            let i = h.handles.len() as i32;
            h.handles.push(handle);
            h.by_name.insert(k, i);
            i
        });
    }
    let g = get.clone();
    controls.on_parameter(move |i, _| g(i).map_or(0.0, |c| c.get_parameter() as f32));
    let g = get.clone();
    controls.on_value(move |i, _| g(i).map_or(0.0, |c| c.get() as f32));
    // Where a controller's fader is while it waits to pick the control up.
    let g = get.clone();
    controls.on_hardware(move |i, _| {
        g(i).and_then(|c| {
            let hw = opendj_controllers::pickup::hardware_position(c.key())?;
            ((hw - c.get_parameter()).abs() > opendj_controllers::pickup::THRESHOLD)
                .then_some(hw as f32)
        })
        .unwrap_or(-1.0)
    });
    let g = get.clone();
    controls.on_set_parameter(move |i, p| {
        if let Some(c) = g(i) {
            c.set_parameter(p as f64)
        }
    });
    let g = get.clone();
    controls.on_set_value(move |i, v| {
        if let Some(c) = g(i) {
            c.set(v as f64)
        }
    });
    let g = get.clone();
    controls.on_toggle(move |i| {
        if let Some(c) = g(i) {
            c.toggle()
        }
    });
    controls.on_reset(move |i| {
        if let Some(c) = get(i) {
            c.reset()
        }
    });
    move || {
        let h = handles.borrow();
        // Each version only goes up, so their sum moves when any one does;
        // a newly resolved control adds to it too.
        h.handles.iter().map(|c| c.version() as u64).sum::<u64>()
            + h.handles.len() as u64
            + opendj_controllers::pickup::version()
    }
}

/// A track's phrases, earliest first, as the beat counter takes them.
type Phrases = Vec<(f64, opendj_waveform::PhraseKind)>;

/// The built-in effects, then the plugin ones, for the FX panel and the
/// Pad FX pads: their names by `loaded_effect`, each one's second knob named, and the picker's
/// list in the desktop's order (by kind, then A to Z).
fn show_effects(window: &AppWindow, plugins: &[String]) {
    use opendj_engine::{parameter_names, AVAILABLE_EFFECTS, EFFECT_MENU_ORDER, PLUGIN_BASE};
    let list = window.global::<EffectList>();
    let names: Vec<SharedString> = AVAILABLE_EFFECTS
        .iter()
        .map(|&n| n.into())
        .chain(plugins.iter().map(|n| n.into()))
        .collect();
    list.set_names(ModelRc::new(VecModel::from(names)));
    list.set_builtin_count(AVAILABLE_EFFECTS.len() as i32);
    let params = list.get_slider_params();
    let labels: Vec<SharedString> = (0..AVAILABLE_EFFECTS.len())
        .map(|i| {
            let p = params.row_data(i).unwrap_or(-1);
            usize::try_from(p)
                .ok()
                .and_then(|p| parameter_names((i + 1) as f64).get(p).copied())
                .unwrap_or("")
                .into()
        })
        .collect();
    list.set_slider_labels(ModelRc::new(VecModel::from(labels)));
    let choices: Vec<FxChoice> = EFFECT_MENU_ORDER
        .iter()
        .filter_map(|&n| {
            Some(FxChoice {
                name: (*AVAILABLE_EFFECTS.get(n.checked_sub(1)?)?).into(),
                number: n as i32,
            })
        })
        .chain(plugins.iter().enumerate().map(|(i, n)| FxChoice {
            name: n.into(),
            number: (PLUGIN_BASE + i) as i32,
        }))
        .collect();
    window.set_effects(ModelRc::new(VecModel::from(choices)));
}

/// What the screen shows that isn't in a control.
struct State {
    tracks: Vec<Arc<Track>>,
    /// The tree's open folder and the tracks listed from it.
    listing: library::Listing,
    /// The tracks on the decks when the list was last shown, by path, to
    /// mark their rows.
    on_decks: Vec<Option<PathBuf>>,
    /// Each deck's overview, and what it was drawn from: the track (by
    /// address) and how much of its waveform there was.
    overviews: [(usize, usize, Image); DECKS],
    /// Each deck's cover, and the track (by address) it is for.
    covers: [(usize, Option<Image>); DECKS],
    status: Option<(String, Instant)>,
    /// The folder the tracks are in.
    folder: PathBuf,
    /// Tracks still in iCloud Drive, being downloaded.
    cloud: HashSet<PathBuf>,
    /// The Mac's crates and playlists, from its library's backup.
    lists: Option<library::Lists>,
    /// The tracks whose details come from the Mac's library, which a
    /// finished iCloud download mustn't read again from the file's tags.
    from_mac: HashSet<PathBuf>,
    /// Where the library came from, for the status line.
    mac_note: String,
    /// Each deck's phrases for the counter, and the track (by address) and
    /// how much of its waveform they were found from.
    phrases: [(usize, usize, Phrases); DECKS],
    /// The Automix list.
    queue: Queue,
}

/// The tracks Automix plays next. Each gets its own id when it is added,
/// so the same track can be on the list twice, and a rescan, which numbers
/// the folder's tracks again, doesn't mix them up.
#[derive(Default)]
struct Queue {
    tracks: Vec<Arc<Track>>,
    next_id: usize,
    /// Bumped on every change, to list it again.
    version: u64,
}

impl Queue {
    /// Ids well clear of the folder's (its file numbers).
    const FIRST_ID: usize = 1 << 40;

    fn add(&mut self, track: &Track) {
        let mut t = track.clone();
        t.id = Self::FIRST_ID + self.next_id;
        self.next_id += 1;
        self.tracks.push(Arc::new(t));
        self.version += 1;
    }

    fn remove_at(&mut self, index: usize) {
        if index < self.tracks.len() {
            self.tracks.remove(index);
            self.version += 1;
        }
    }

    /// Takes out rows `first` to `last`.
    fn remove_rows(&mut self, first: usize, last: usize) {
        if first < self.tracks.len() {
            self.tracks.drain(first..=last.min(self.tracks.len() - 1));
            self.version += 1;
        }
    }
}

/// Automix's view of the tablet: the list, and the engine to load with
/// (with the hot cues saved for the track, as LOAD does).
struct AutomixHost<'a> {
    queue: &'a mut Queue,
    engine: &'a AudioEngine,
    cues: &'a cues::CueStore,
}

impl automix::Host for AutomixHost<'_> {
    fn track_at(&self, index: usize) -> Option<Arc<Track>> {
        self.queue.tracks.get(index).cloned()
    }

    fn queued(&self) -> usize {
        self.queue.tracks.len()
    }

    fn remove(&mut self, id: usize) {
        if let Some(i) = self.queue.tracks.iter().position(|t| t.id == id) {
            self.queue.remove_at(i);
        }
    }

    fn requeue(&mut self, id: usize) {
        if let Some(i) = self.queue.tracks.iter().position(|t| t.id == id) {
            let t = self.queue.tracks.remove(i);
            self.queue.tracks.push(t);
            self.queue.version += 1;
        }
    }

    fn load(&mut self, deck: usize, track: Arc<Track>) {
        self.engine.load_track(deck, with_cues(&track, self.cues));
    }
}

/// The track with the hot cues saved for it, if there are any.
fn with_cues(track: &Arc<Track>, store: &cues::CueStore) -> Arc<Track> {
    let saved = path_of(track).map(|p| store.get(p));
    match saved.filter(|c| !c.is_empty()) {
        Some(hotcues) => {
            let mut t = (**track).clone();
            t.info.hotcues = hotcues;
            Arc::new(t)
        }
        None => track.clone(),
    }
}

/// The stems part of a deck's info, as the desktop fills it: the stems
/// playing, whether high-quality ones are being made, and how far along.
fn stem_info(track: &Track) -> DeckInfo {
    use opendj_engine::stems::{self, Quality, Separation};
    let stems = track.audio.as_ref().and_then(|a| a.stems());
    let hq = stems.is_some_and(|s| s.playing_quality() == Quality::High);
    let separation = path_of(track).and_then(stems::separation);
    let busy = matches!(
        separation,
        Some(Separation::Waiting | Separation::Running | Separation::Done)
    );
    let file = path_of(track).is_some();
    DeckInfo {
        loaded: true,
        stem_names: ModelRc::new(VecModel::from(stems.map_or(Vec::new(), |s| {
            s.info
                .iter()
                .map(|i| SharedString::from(i.name.as_str()))
                .collect()
        }))),
        stem_colors: ModelRc::new(VecModel::from(stems.map_or(Vec::new(), |s| {
            s.info
                .iter()
                .map(|i| slint::Color::from_argb_encoded(0xff00_0000 | i.color))
                .collect()
        }))),
        stem_status: match &separation {
            Some(Separation::Failed(e)) => e.as_str().into(),
            _ => SharedString::new(),
        },
        stem_hq: hq,
        stem_preparing: busy && !hq,
        stem_progress: path_of(track)
            .and_then(|path| {
                stems::separating()
                    .filter(|(p, _)| p == path)
                    .map(|(_, done)| done)
            })
            .unwrap_or(-1.0),
        can_prepare_hq: file && !hq && !busy,
        ..Default::default()
    }
}

fn path_of(track: &Track) -> Option<&std::path::Path> {
    match &track.source {
        opendj_engine::Source::File(p) => Some(p),
        _ => None,
    }
}

impl State {
    /// The track on list row `row`.
    fn picked(&self, row: i32) -> Option<&Arc<Track>> {
        let i = *self.listing.shown.get(usize::try_from(row).ok()?)?;
        self.tracks.get(i)
    }
}

/// Lists the open folder's tracks, and the tree beside them.
fn show_library(w: &AppWindow, s: &State) {
    w.set_folders(s.listing.tree());
    w.set_current_folder(s.listing.current);
    w.set_shared(s.lists.is_some());
    w.set_rows(s.listing.rows(&s.tracks, &s.cloud, &s.on_decks));
    w.set_folder(s.listing.name().into());
    w.set_duration(s.listing.duration(&s.tracks));
    let n = s.listing.shown.len() as i32;
    let at = w.get_selected();
    w.set_selected(if n == 0 { -1 } else { at.clamp(0, n - 1) });
}

/// What the status line says about the iCloud downloads, else where the
/// library came from.
fn status_text(n: usize, note: &str) -> SharedString {
    match n {
        0 => note.into(),
        1 => "1 track is downloading from iCloud".into(),
        n => format!("{n} tracks are downloading from iCloud").into(),
    }
}

/// The Mac's lists with their tracks as indices into the iPad's `tracks`
/// (sorted since `files` was read): a list keeps only the tracks here.
fn mac_lists(
    mac: &shared::Shared,
    files: &[PathBuf],
    found: &HashMap<usize, usize>,
    tracks: &[Arc<Track>],
) -> library::Lists {
    let at: HashMap<&std::path::Path, usize> = tracks
        .iter()
        .enumerate()
        .filter_map(|(i, t)| Some((path_of(t)?, i)))
        .collect();
    // Each Mac track's place among the iPad's tracks.
    let place: HashMap<usize, usize> = found
        .iter()
        .filter_map(|(&file, &t)| Some((t, *at.get(files[file].as_path())?)))
        .collect();
    let here =
        |of: &[usize]| -> Vec<usize> { of.iter().filter_map(|t| place.get(t).copied()).collect() };
    let mut lists = HashMap::new();
    for p in &mac.lists {
        let of = match p.kind {
            opendj_library::PlaylistKind::Smart => here(&mac.smart(p)),
            _ => mac.members.get(&p.id).map_or(Vec::new(), |m| here(m)),
        };
        lists.insert(p.id, of);
    }
    library::Lists {
        lists: mac.lists.clone(),
        tracks: lists,
    }
}

/// Reads the folder's tracks off the UI thread, then lists them. Tracks
/// still in iCloud are listed by name and asked for.
fn scan(window: slint::Weak<AppWindow>, state: Rc<RefCell<State>>) {
    let folder = state.borrow().folder.clone();
    if let Some(w) = window.upgrade() {
        w.set_status("Reading your tracks…".into());
        w.set_folder(folder_name(&folder).into());
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (files, cloud) = folder::audio_files(&folder);
        // The Mac's library, from the newest backup in the music folder
        // or the app's own folder.
        let documents = music_folder();
        let mac = shared::Shared::load(&[&folder, &documents]);
        let found = match &mac {
            Ok(Some(m)) => m.matches(&files),
            _ => HashMap::new(),
        };
        let mut tracks: Vec<Arc<Track>> = files
            .iter()
            .enumerate()
            .map(|(i, p)| {
                Arc::new(match (&mac, found.get(&i)) {
                    (Ok(Some(m)), Some(&t)) => shared::on_ipad(&m.tracks[t], i, p),
                    _ => opendj_engine::scan::read_track(i, p),
                })
            })
            .collect();
        tracks.sort_by(|a, b| {
            (a.artist.to_lowercase(), a.title.to_lowercase())
                .cmp(&(b.artist.to_lowercase(), b.title.to_lowercase()))
        });
        let from_mac: HashSet<PathBuf> = found.keys().map(|&i| files[i].clone()).collect();
        let (lists, note) = match mac {
            Ok(Some(m)) => {
                let lists = mac_lists(&m, &files, &found, &tracks);
                let note = format!(
                    "Library from your Mac ({}): {} of {} tracks here",
                    m.from,
                    found.len(),
                    m.tracks.len()
                );
                (Some(lists), note)
            }
            Ok(None) => (None, String::new()),
            Err(e) => (None, e),
        };
        let cloud: HashSet<PathBuf> = cloud.into_iter().collect();
        let _ = tx.send((tracks, cloud.clone(), lists, from_mac, note));
        for path in &cloud {
            folder::download(path);
        }
    });
    // Polled rather than sent across: the tracks stay on this thread.
    let timer = Rc::new(slint::Timer::default());
    let keep = timer.clone();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(100),
        move || {
            let Ok((tracks, cloud, lists, from_mac, note)) = rx.try_recv() else {
                return;
            };
            keep.stop();
            let Some(w) = window.upgrade() else {
                return;
            };
            let mut s = state.borrow_mut();
            w.set_status(if tracks.is_empty() {
                if folder::CAN_PICK {
                    "No tracks here: in Settings, choose your music folder, or copy music into openDJ's folder in the Files app"
                        .into()
                } else {
                    "No tracks yet: copy music into the folder, then Rescan".into()
                }
            } else {
                status_text(cloud.len(), &note)
            });
            w.set_track_count(tracks.len() as i32);
            w.set_mac_note(note.strip_prefix("Library from your Mac (").map_or(note.clone(), |n| n.replacen("): ", " · ", 1)).into());
            w.set_music_folder(folder_name(&s.folder).into());
            w.set_from_mac(lists.is_some());
            s.tracks = tracks;
            s.cloud = cloud;
            s.lists = lists;
            s.from_mac = from_mac;
            s.mac_note = note;
            let s = &mut *s;
            s.listing.refresh(&s.folder, &s.tracks, s.lists.as_ref());
            w.set_selected(0);
            show_library(&w, s);
        },
    );
}

/// Re-reads the iCloud tracks that have downloaded since the last look,
/// in place, so the list doesn't jump.
fn arrived(w: &AppWindow, s: &mut State) {
    if s.cloud.is_empty() {
        return;
    }
    let here: Vec<PathBuf> = s
        .cloud
        .iter()
        .filter(|p| folder::is_here(p))
        .cloned()
        .collect();
    if here.is_empty() {
        return;
    }
    for t in s.tracks.iter_mut() {
        let from_mac = path_of(t).is_some_and(|p| s.from_mac.contains(p));
        if !from_mac && path_of(t).is_some_and(|p| here.iter().any(|h| h == p)) {
            let path = path_of(t).map(|p| p.to_path_buf()).unwrap_or_default();
            *t = Arc::new(opendj_engine::scan::read_track(t.id, &path));
        }
    }
    for p in &here {
        s.cloud.remove(p);
    }
    // In place: the rows keep their order, so the list doesn't jump.
    w.set_rows(s.listing.rows(&s.tracks, &s.cloud, &s.on_decks));
    if s.status.is_none() {
        w.set_status(status_text(s.cloud.len(), &s.mac_note));
    }
}

/// Starts the engine on a thread of its own with room to build it: the
/// engine is a few hundred KB, built by value, and an unoptimised build
/// overflows iPadOS's 1 MB main-thread stack (EXC_BAD_ACCESS in
/// `Engine::new`). The desktop's main thread has 8 MB.
fn start_engine(registry: Arc<ControlRegistry>, setup: AudioSetup) -> AudioEngine {
    std::thread::Builder::new()
        .name("engine-start".into())
        .stack_size(64 * 1024 * 1024)
        .spawn(move || AudioEngine::start(registry, &setup))
        .expect("can't start a thread for the engine")
        .join()
        .unwrap_or_else(|e| std::panic::resume_unwind(e))
}

/// On iPadOS: no status bar over the top bar (the AUDIO and CONTROLLER
/// pills sit where the clock would), and a touch at the top or bottom edge
/// goes to the app first rather than to Control Center or the Home swipe.
#[cfg(target_os = "ios")]
fn full_screen() -> Result<(), slint::PlatformError> {
    use slint::winit_030::winit::platform::ios::{ScreenEdge, WindowAttributesExtIOS};
    slint::BackendSelector::new()
        .with_winit_window_attributes_hook(|a| {
            a.with_prefers_status_bar_hidden(true)
                .with_prefers_home_indicator_hidden(true)
                .with_preferred_screen_edges_deferring_system_gestures(
                    ScreenEdge::TOP | ScreenEdge::BOTTOM,
                )
        })
        .select()
}

#[cfg(not(target_os = "ios"))]
fn full_screen() -> Result<(), slint::PlatformError> {
    Ok(())
}

fn main() -> Result<(), slint::PlatformError> {
    session::start();
    models::install();
    // High-quality stems only when asked for (+ HQ on the Stems pads): on a
    // tablet they take minutes of GPU and memory the decks need.
    opendj_engine::separation::set_hq_auto(false);
    let mut channels = session::channels();
    let registry = ControlRegistry::new();
    let engine = Rc::new(start_engine(registry.clone(), audio_setup(channels)));

    // The browser's controls, before any controller mapping looks for them.
    let decks: [DeckControls; DECKS] = std::array::from_fn(|d| DeckControls::new(&registry, d));
    let decks = Rc::new(decks);
    let browse = [
        (registry.free("[Library]", "MoveVertical"), 1.0),
        (registry.free("[Library]", "ScrollVertical"), 1.0),
        (registry.free("[Library]", "MoveDown"), 1.0),
        (registry.free("[Library]", "MoveUp"), -1.0),
        (registry.free("[Playlist]", "SelectTrackKnob"), 1.0),
        (registry.free("[Playlist]", "SelectNextTrack"), 1.0),
        (registry.free("[Playlist]", "SelectPrevTrack"), -1.0),
    ];
    // There is only a track list: LOAD buttons load rather than open a
    // folder (the Xone:K2 mapping asks which pane has focus; 3 is tracks).
    registry.free("[Library]", "focused_widget").set(3.0);

    let controllers = Rc::new(match controllers_dir() {
        Some(dir) => Some(opendj_controllers::Controllers::start(
            registry.clone(),
            dir,
            Default::default(),
            Default::default(),
        )),
        None => {
            eprintln!("controller mappings not found; controllers are off");
            None
        }
    });

    full_screen()?;
    let window = AppWindow::new()?;
    library::setup(&window);
    let controls_version = bind_controls(&window, registry.clone());
    // Audio plugins: effects for the FX slots, instruments for the Synth
    // channel, which stays awake for those that play by themselves
    // (RemoteFM1 plays what the FM-1's own keys play).
    let plugin_list = Rc::new(RefCell::new(plugins::Plugins::start(&engine, &registry)));
    registry.free(plugins::SYNTH, "stay_awake").set(1.0);
    show_effects(&window, &plugin_list.borrow().effect_names());
    {
        let names: Vec<SharedString> = plugin_list
            .borrow()
            .instrument_names()
            .into_iter()
            .map(SharedString::from)
            .collect();
        window.set_synths(ModelRc::new(VecModel::from(names)));
        window.set_plugins_available(engine.plugins_available());
    }
    let mut last_version = u64::MAX;
    let mut last_rows: Vec<ControllerRow> = Vec::new();
    {
        let controllers = controllers.clone();
        window.on_reload_controllers(move || {
            if let Some(c) = (*controllers).as_ref() {
                c.reload_mappings();
            }
        });
    }
    window.set_can_pick_folder(folder::CAN_PICK);
    window.set_version(env!("CARGO_PKG_VERSION").into());
    // The welcome until Start playing is pressed once.
    window.set_welcome(!settings::welcome_done());
    window.on_welcome_done(settings::set_welcome_done);
    show_audio(&window, channels);
    {
        let (engine, window_weak) = (engine.clone(), window.as_weak());
        window.on_audio_pick(move |master, phones, buffer| {
            settings::set_audio(settings::Audio {
                master: master.max(0) as u16,
                phones: u16::try_from(phones).ok(),
                buffer: buffer.max(0) as usize,
            });
            let channels = session::channels();
            engine.set_outputs(&audio_setup(channels));
            if let Some(w) = window_weak.upgrade() {
                show_audio(&w, channels);
            }
        });
    }

    let state = Rc::new(RefCell::new(State {
        tracks: Vec::new(),
        listing: library::Listing::default(),
        on_decks: Vec::new(),
        overviews: Default::default(),
        covers: Default::default(),
        status: None,
        folder: music_folder(),
        cloud: HashSet::new(),
        lists: None,
        from_mac: HashSet::new(),
        mac_note: String::new(),
        phrases: Default::default(),
        queue: Queue::default(),
    }));
    let cue_store = Rc::new(RefCell::new(cues::CueStore::open()));
    // The waveforms' look, as the desktop's Wave panel.
    let look = Rc::new(Cell::new(wave::Look::saved()));
    {
        let (style, palette) = look.get().picks();
        window.set_wave_style(style);
        window.set_wave_palette(palette);
        let (look, state, window_weak) = (look.clone(), state.clone(), window.as_weak());
        window.on_wave_look(move |style, palette| {
            let picked = wave::Look::from_picks(style, palette);
            look.set(picked);
            picked.save();
            // The overviews are drawn again in it.
            state.borrow_mut().overviews = Default::default();
            if let Some(w) = window_weak.upgrade() {
                let (style, palette) = picked.picks();
                w.set_wave_style(style);
                w.set_wave_palette(palette);
            }
        });
    }
    let mut cue_keeper = cues::CueKeeper::new(&registry, DECKS);

    let load = {
        let (engine, state, window) = (engine.clone(), state.clone(), window.as_weak());
        let cue_store = cue_store.clone();
        move |deck: usize| {
            let s = state.borrow();
            let Some(w) = window.upgrade() else {
                return;
            };
            let Some(track) = s.picked(w.get_selected()) else {
                return;
            };
            if let Some(path) = path_of(track).filter(|p| s.cloud.contains(*p)) {
                folder::download(path);
                w.set_status("That track is still downloading from iCloud".into());
                return;
            }
            // With the hot cues saved for it.
            let track = with_cues(track, &cue_store.borrow());
            if !engine.load_track(deck, track) {
                w.set_status("That deck is playing: pause it first".into());
            }
        }
    };

    {
        let decks = decks.clone();
        window.on_play(move |d| {
            let c = &decks[d as usize].play;
            c.set(if c.get_bool() { 0.0 } else { 1.0 });
        });
    }
    {
        let decks = decks.clone();
        window.on_cue(move |d, down| decks[d as usize].cue.set_bool(down));
    }
    {
        let decks = decks.clone();
        window.on_seek(move |d, at| decks[d as usize].position.set(at.clamp(0.0, 1.0) as f64));
    }
    {
        let (state, window_weak) = (state.clone(), window.as_weak());
        window.on_select_folder(move |row| {
            let Some(w) = window_weak.upgrade() else {
                return;
            };
            let mut s = state.borrow_mut();
            let s = &mut *s;
            s.listing.open(row.max(0) as usize, &s.folder, &s.tracks);
            w.set_selected(0);
            show_library(&w, s);
        });
    }
    {
        let (state, window_weak) = (state.clone(), window.as_weak());
        window.on_toggle_folder(move |row| {
            let Some(w) = window_weak.upgrade() else {
                return;
            };
            let mut s = state.borrow_mut();
            s.listing.toggle(row.max(0) as usize);
            show_library(&w, &s);
        });
    }
    {
        // A double tap loads the track on a deck that isn't playing, A first.
        let (load, decks) = (load.clone(), decks.clone());
        window.on_activate(move |_| {
            if let Some(d) = (0..DECKS).find(|&d| !decks[d].play.get_bool()) {
                load(d);
            }
        });
    }
    {
        let load = load.clone();
        window.on_load(move |d| load(d as usize));
    }
    {
        let (window_weak, state) = (window.as_weak(), state.clone());
        window.on_rescan(move || scan(window_weak.clone(), state.clone()));
    }
    {
        // The tree's refresh button: the newest backup, and the folder, again.
        let (window_weak, state) = (window.as_weak(), state.clone());
        window
            .global::<LibraryEdit>()
            .on_update_collection(move || scan(window_weak.clone(), state.clone()));
    }
    window.on_pick_folder(folder::pick);

    // Automix: the desktop's, on the tablet's list.
    let automix = Rc::new(RefCell::new(automix::AutoMix::new(&registry)));
    {
        let a = automix.clone();
        window.on_automix_toggle(move || a.borrow_mut().toggle());
        let a = automix.clone();
        window.on_automix_mix_now(move || a.borrow_mut().mix_now());
        let a = automix.clone();
        window.on_automix_skip(move || a.borrow_mut().skip());
        let a = automix.clone();
        window.on_automix_set_length(move |i| a.borrow_mut().set_length(i.max(0) as usize));
        let a = automix.clone();
        window.on_automix_set_style(move |i| a.borrow_mut().set_style(i.max(0) as usize));
        let a = automix.clone();
        window.on_automix_set_repeat(move |on| a.borrow_mut().set_repeat(on));
    }
    {
        let (state, window_weak) = (state.clone(), window.as_weak());
        window.on_queue_add(move |row| {
            let mut s = state.borrow_mut();
            let s = &mut *s;
            let Some(track) = s.picked(row).cloned() else {
                return;
            };
            let track = &track;
            if let Some(path) = path_of(track).filter(|p| s.cloud.contains(*p)) {
                folder::download(path);
                if let Some(w) = window_weak.upgrade() {
                    w.set_status("That track is still downloading from iCloud".into());
                }
                return;
            }
            s.queue.add(track);
        });
    }
    {
        let state = state.clone();
        window.on_queue_remove(move |first, last| {
            state
                .borrow_mut()
                .queue
                .remove_rows(first.max(0) as usize, last.max(0) as usize)
        });
    }
    {
        let (engine, loaded) = (engine.clone(), engine.loaded_tracks());
        window.on_make_hq(move |d| {
            let track = loaded
                .read()
                .ok()
                .and_then(|t| t.get(d as usize).cloned().flatten());
            if let Some(track) = track {
                engine.prepare_hq_stems(&track);
            }
        });
    }
    scan(window.as_weak(), state.clone());

    // Every frame: the controller's browsing, the decks, the waveforms.
    let frame = slint::Timer::default();
    {
        let window_weak = window.as_weak();
        let plugin_list = plugin_list.clone();
        let visual = engine.visual_positions();
        let loaded = engine.loaded_tracks();
        let mut frames = 0u32;
        let mut last_frame = Instant::now();
        let mut shown_queue = u64::MAX;
        frame.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(16),
            move || {
                let Some(w) = window_weak.upgrade() else {
                    return;
                };
                frames = frames.wrapping_add(1);
                // Plugin views asked for, as sheets; the Synth pick kept.
                plugins::show_views();
                if frames.is_multiple_of(60) {
                    plugin_list.borrow_mut().keep();
                }
                let now = Instant::now();
                let dt = now.duration_since(last_frame).as_secs_f64();
                last_frame = now;
                // Automix carries on in the background too.
                {
                    let tracks = loaded.read().map(|t| t.clone()).unwrap_or_default();
                    let mut s = state.borrow_mut();
                    let mut host = AutomixHost {
                        queue: &mut s.queue,
                        engine: &engine,
                        cues: &cue_store.borrow(),
                    };
                    automix.borrow_mut().tick(&mut host, &tracks, dt.min(0.1));
                }
                // A call or Siri stopped the outputs and has ended.
                if frames.is_multiple_of(30) && session::take_resumed() {
                    engine.set_outputs(&audio_setup(channels));
                }
                // Hot cues set or cleared, from the screen or a controller.
                {
                    let tracks = loaded.read().map(|t| t.clone()).unwrap_or_default();
                    let mut store = cue_store.borrow_mut();
                    for (d, t) in tracks.iter().enumerate().take(DECKS) {
                        cue_keeper.keep(&mut store, d, t.as_deref().and_then(path_of));
                    }
                }
                // In the background (the music playing on), only follow
                // the audio route: iPadOS stops an app that draws there.
                if !session::on_screen() {
                    if frames.is_multiple_of(30) {
                        let now_channels = session::channels();
                        if now_channels != channels {
                            channels = now_channels;
                            engine.set_outputs(&audio_setup(channels));
                        }
                    }
                    return;
                }

                // The desktop parts redraw when a control they read changes.
                let version = controls_version();
                if version != last_version {
                    last_version = version;
                    let controls = w.global::<Controls>();
                    controls.set_tick(controls.get_tick().wrapping_add(1));
                }

                // A folder just picked: list its tracks.
                if let Some(picked) = folder::take_picked() {
                    state.borrow_mut().folder = picked;
                    scan(window_weak.clone(), state.clone());
                }
                // Every few seconds: the iCloud tracks that have arrived.
                if frames.is_multiple_of(240) {
                    arrived(&w, &mut state.borrow_mut());
                }

                // The browse knob and the LOAD buttons.
                let steps: f64 = browse.iter().map(|(c, sign)| take(c) * sign).sum();
                if steps != 0.0 {
                    let s = state.borrow();
                    if !s.listing.shown.is_empty() {
                        let last = s.listing.shown.len() as i64 - 1;
                        let at = w.get_selected().max(0) as i64 + steps.round() as i64;
                        let at = at.clamp(0, last) as i32;
                        w.set_selected(at);
                        w.invoke_show_row(at);
                    }
                }
                for (d, c) in decks.iter().enumerate() {
                    if take(&c.load) != 0.0 {
                        load(d);
                    }
                }

                // About twice a second: alerts, the controllers, and the
                // audio route (a controller's sound card plugged in or out).
                if frames.is_multiple_of(30) {
                    let mut s = state.borrow_mut();
                    if let Some(alert) = engine.take_alerts().pop() {
                        w.set_status(alert.clone().into());
                        s.status = Some((alert, now));
                    } else if s
                        .status
                        .as_ref()
                        .is_some_and(|(_, at)| now.duration_since(*at) > ALERT_TIME)
                    {
                        s.status = None;
                        w.set_status(SharedString::new());
                    }
                    let names: Vec<String> = (*controllers)
                        .as_ref()
                        .map(|c| c.connected().into_iter().map(|c| c.port).collect())
                        .unwrap_or_default();
                    w.set_controllers(names.join(", ").into());
                    let rows = controller_rows((*controllers).as_ref());
                    if rows != last_rows {
                        w.set_controller_rows(ModelRc::new(VecModel::from(rows.clone())));
                        last_rows = rows;
                    }
                    let now_channels = session::channels();
                    if now_channels != channels {
                        channels = now_channels;
                        engine.set_outputs(&audio_setup(channels));
                    }
                    show_audio(&w, channels);
                    w.set_audio_status(audio_status(&engine).into());
                    session::keep_awake();
                }

                // The decks, drawn at the window's real pixel size.
                let scale = w.window().scale_factor();
                let width = (w.window().size().width).clamp(256, 2800);
                let wave_height = (84.0 * scale) as u32;
                let overview_height = (36.0 * scale) as u32;
                let tracks = loaded.read().map(|t| t.clone()).unwrap_or_default();
                let mut views = Vec::with_capacity(DECKS);
                for (d, c) in decks.iter().enumerate() {
                    let Some(track) = &tracks[d] else {
                        views.push(DeckView::default());
                        continue;
                    };
                    let (seconds, _) = visual.position(d, now);
                    let mut guard = state.borrow_mut();
                    let s = &mut *guard;
                    let id = Arc::as_ptr(track) as usize;
                    let finest = track.waveform.levels.first().map_or(0, Vec::len);
                    let (drawn_id, drawn_len, image) = &mut s.overviews[d];
                    if *drawn_id != id || *drawn_len != finest {
                        let half = (width / 2).max(1);
                        *image = Image::from_rgba8(wave::overview(
                            track,
                            look.get(),
                            half,
                            overview_height,
                        ));
                        (*drawn_id, *drawn_len) = (id, finest);
                    }
                    let overview = image.clone();
                    let (cover_id, cover) = &mut s.covers[d];
                    if *cover_id != id {
                        *cover = track.cover.as_ref().map(|c| {
                            let mut px = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(
                                c.width, c.height,
                            );
                            px.make_mut_bytes().copy_from_slice(&c.rgba);
                            Image::from_rgba8(px)
                        });
                        *cover_id = id;
                    }
                    // The phrases, found again as the waveform fills in.
                    let (phrased_id, phrased_len, phrases) = &mut s.phrases[d];
                    if *phrased_id != id || (*phrased_len != finest && frames.is_multiple_of(60)) {
                        *phrases = beat_counter::track_phrases(track);
                        (*phrased_id, *phrased_len) = (id, finest);
                    }
                    let playing = c.play.get_bool();
                    let count = beat_count(track, seconds, playing, phrases);
                    let bpm = c.bpm.get();
                    views.push(DeckView {
                        loaded: true,
                        title: track.title.clone().into(),
                        artist: track.artist.clone().into(),
                        bpm: if bpm > 0.0 {
                            format!("{bpm:.1}").into()
                        } else {
                            SharedString::new()
                        },
                        key: track.key.clone().into(),
                        elapsed: clock(seconds).into(),
                        remaining: format!("-{}", clock(track.duration - seconds)).into(),
                        playing,
                        tempo: c.tempo_text().into(),
                        loop_size: c.loop_text(track).into(),
                        count,
                        cue_lit: c.cue_lit.get_bool(),
                        has_cover: cover.is_some(),
                        cover: cover.clone().unwrap_or_default(),
                        initials: initials(track).into(),
                        overview,
                        playhead: if track.duration > 0.0 {
                            (seconds / track.duration).clamp(0.0, 1.0) as f32
                        } else {
                            0.0
                        },
                        info: stem_info(track),
                        wave: Image::from_rgba8(wave::detail(
                            track,
                            look.get(),
                            seconds,
                            SPAN,
                            width,
                            wave_height,
                        )),
                    });
                }
                w.set_decks(ModelRc::new(VecModel::from(views)));
                automix.borrow().show(&w, &tracks);
                // The list marks the tracks on the decks.
                {
                    let on: Vec<Option<PathBuf>> = tracks
                        .iter()
                        .take(DECKS)
                        .map(|t| t.as_deref().and_then(path_of).map(|p| p.to_path_buf()))
                        .collect();
                    let mut s = state.borrow_mut();
                    if s.on_decks != on {
                        s.on_decks = on;
                        w.set_rows(s.listing.rows(&s.tracks, &s.cloud, &s.on_decks));
                    }
                }
                {
                    let s = state.borrow();
                    if s.queue.version != shown_queue {
                        shown_queue = s.queue.version;
                        let (rows, total) = library::side_rows(&s.queue.tracks);
                        w.set_automix_list(rows);
                        w.set_automix_total(total);
                    }
                }
            },
        );
    }

    window.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn clock_reads_minutes_and_seconds() {
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(61.4), "1:01");
        assert_eq!(clock(-3.0), "0:00");
    }

    #[test]
    fn music_folder_follows_the_environment() {
        // Only checks the override; the defaults depend on the machine.
        let dir = Path::new("/tmp/opendj-tablet-music");
        std::env::set_var("OPENDJ_MUSIC", dir);
        assert_eq!(music_folder(), dir);
        std::env::remove_var("OPENDJ_MUSIC");
    }

    #[test]
    fn initials_come_from_the_artist() {
        let mut t = opendj_engine::scan::read_track(0, Path::new("x.mp3"));
        t.artist = "coastline FM".into();
        assert_eq!(initials(&t), "CF");
        t.artist = String::new();
        t.title = "Midnight Circuit (Dub)".into();
        assert_eq!(initials(&t), "MC");
    }

    #[test]
    fn headphones_only_with_four_channels() {
        assert_eq!(audio_setup(2).routes.len(), 1);
        let four = audio_setup(4);
        assert_eq!(four.routes.len(), 2);
        assert_eq!(
            (four.routes[1].role, four.routes[1].pair),
            (Role::Headphones, 1)
        );
    }

    // The desktop list (an App Store build has its own, checked above).
    #[test]
    #[cfg(not(feature = "store"))]
    fn only_the_supported_controllers() {
        let files: Vec<_> = controller_files().collect();
        assert!(files.contains(&"Pioneer-DDJ-FLX4.opendj-mapping"));
        assert!(files.contains(&"Allen and Heath Xone K2 - 2 Decks.opendj-mapping"));
        let res = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../res/controllers");
        for f in files {
            assert!(res.join(f).is_file(), "{f} is in res/controllers");
        }
    }

    /// The Xone:K2's mapping (format 2) finds its device file where the
    /// app copies the files, as the iPad build bundles them.
    #[test]
    fn the_store_list_has_no_mixxx_code() {
        // Each file as the Xcode build picks it for an App Store build.
        let res = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../res");
        let source = |f: &str| {
            if f == "common-controller-scripts.js" {
                res.join("macos/lite-common-controller-scripts.js")
            } else if res.join("macos/lite").join(f).is_file() {
                res.join("macos/lite").join(f)
            } else {
                res.join("controllers").join(f)
            }
        };
        let files: Vec<&str> = include_str!("../controllers-store.txt")
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        assert!(files.contains(&"Pioneer-DDJ-FLX4-Lite.opendj-mapping"));
        let dir = std::env::temp_dir().join(format!("tablet-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in &files {
            let text = std::fs::read_to_string(source(f)).unwrap();
            // Mixxx mappings' credits and shared scripts (as Lite's test).
            for mark in [
                "Mixxx mapping",
                "Robert904",
                "Warker",
                "nschloe",
                "jusko",
                "dj3730",
                "lodash.mixxx",
                "midi-components",
            ] {
                assert!(!text.contains(mark), "{f} comes from Mixxx code ({mark})");
            }
            std::fs::write(dir.join(f), text).unwrap();
        }
        let failed: Vec<String> = files
            .iter()
            .filter(|f| f.ends_with(".opendj-mapping"))
            .filter_map(|f| {
                opendj_controllers::format::OpenDjMapping::read(&dir.join(f))
                    .err()
                    .map(|e| format!("{f}: {e:?}"))
            })
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(failed.is_empty(), "{failed:?}");
    }

    // The desktop list (an App Store build has its own, checked above).
    #[test]
    #[cfg(not(feature = "store"))]
    fn every_bundled_mapping_reads_with_its_files() {
        // A version 2 mapping needs its device file, found beside it or
        // among the bundled ones (all of res/controllers/devices, which the
        // Xcode build copies whole): without it the controller does nothing.
        let res = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../res/controllers");
        let dir = std::env::temp_dir().join(format!("tablet-controllers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for f in controller_files() {
            std::fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            std::fs::copy(res.join(f), dir.join(f)).unwrap();
        }
        let mappings: Vec<&str> = controller_files()
            .filter(|f| f.ends_with(".opendj-mapping"))
            .collect();
        assert!(mappings.len() >= 2);
        let failed: Vec<String> = mappings
            .iter()
            .filter_map(|f| {
                opendj_controllers::format::OpenDjMapping::read(&dir.join(f))
                    .err()
                    .map(|e| format!("{f}: {e:?}"))
            })
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(failed.is_empty(), "{failed:?}");
    }
}

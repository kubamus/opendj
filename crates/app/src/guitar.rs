//! A guitar on the instrument deck (`opendj_engine::guitar`): loaded from
//! the Jam list, its sound from the audio input picked in its setup, played
//! through the rig on the deck (gate, octave, input, amp, tone, cab, cuts,
//! output) with a tuner on its TUNE page.
//!
//! The amp is a `.nam` capture and the cab an impulse response, picked in
//! the title's picker from the folders added there (a loaded file's folder
//! joins them). A rig keeps an amp, a cab and the knobs under a name; the
//! title steps through the rigs. The setup (interface, input), the folders,
//! the files and the rig playing are kept in settings, and loaded again
//! with the guitar.

use opendj_i18n::{tr, tr_str};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use opendj_control::ControlRegistry;
use opendj_engine::guitar::Guitar;
use opendj_engine::{input_devices, AudioEngine, InputRole, InputRoute};
use serde_json::{json, Value};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::hardware_synths::{input_label, short_device};
use crate::{instruments, settings, AppWindow, GuitarUi};

/// Settings: the guitar's setup and the files it plays through.
const KEY: &str = "guitar";
/// Settings: the rigs saved.
const RIGS_KEY: &str = "guitar_rigs";

/// The controls a rig keeps.
const RIG_KEYS: &[&str] = &[
    "guitar_gate",
    "guitar_gate_threshold",
    "guitar_oct",
    "guitar_oct_shift",
    "guitar_oct_mix",
    "guitar_drive",
    "guitar_drive_on",
    "guitar_amp",
    "guitar_eq",
    "guitar_bass",
    "guitar_middle",
    "guitar_treble",
    "guitar_cab",
    "guitar_low_cut",
    "guitar_high_cut",
    "guitar_level",
];

const GROUP: &str = "[Instrument1]";

/// File kinds the amp and the cab pedals step through.
const AMP_EXTENSIONS: &[&str] = &["nam"];
const CAB_EXTENSIONS: &[&str] = &["wav", "wave", "flac", "aif", "aiff"];

/// What is kept in settings.
#[derive(Clone, Debug, Default, PartialEq)]
struct Setup {
    /// The audio interface and its input (from 0), empty for none.
    device: String,
    input: u16,
    amp: Option<PathBuf>,
    cab: Option<PathBuf>,
    /// The folders the picker lists amps and cabs from.
    amp_folders: Vec<PathBuf>,
    cab_folders: Vec<PathBuf>,
    /// The rig playing, "" none.
    rig: String,
}

fn path_text(p: &Option<PathBuf>) -> String {
    p.as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn read_path(v: &Value) -> Option<PathBuf> {
    v.as_str().filter(|p| !p.is_empty()).map(PathBuf::from)
}

fn read_paths(v: &Value) -> Vec<PathBuf> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(read_path)
        .collect()
}

impl Setup {
    fn read(v: &Value) -> Self {
        Self {
            device: v["device"].as_str().unwrap_or_default().to_string(),
            input: v["input"].as_u64().unwrap_or(0).min(u64::from(u16::MAX)) as u16,
            amp: read_path(&v["amp"]),
            cab: read_path(&v["cab"]),
            amp_folders: read_paths(&v["amp_folders"]),
            cab_folders: read_paths(&v["cab_folders"]),
            rig: v["rig"].as_str().unwrap_or_default().to_string(),
        }
    }

    fn write(&self) -> Value {
        let paths = |v: &[PathBuf]| {
            v.iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        json!({
            "device": self.device,
            "input": self.input,
            "amp": path_text(&self.amp),
            "cab": path_text(&self.cab),
            "amp_folders": paths(&self.amp_folders),
            "cab_folders": paths(&self.cab_folders),
            "rig": self.rig,
        })
    }

    fn folders(&mut self, pedal: Pedal) -> &mut Vec<PathBuf> {
        match pedal {
            Pedal::Amp => &mut self.amp_folders,
            Pedal::Cab => &mut self.cab_folders,
        }
    }

    fn file(&self, pedal: Pedal) -> Option<&PathBuf> {
        match pedal {
            Pedal::Amp => self.amp.as_ref(),
            Pedal::Cab => self.cab.as_ref(),
        }
    }
}

/// An amp, a cab and the knobs, saved under a name.
#[derive(Clone, Debug, Default, PartialEq)]
struct Rig {
    name: String,
    amp: Option<PathBuf>,
    cab: Option<PathBuf>,
    /// The `RIG_KEYS` controls' values.
    values: Vec<(String, f64)>,
}

impl Rig {
    fn read(v: &Value) -> Option<Self> {
        let name = v["name"].as_str().filter(|n| !n.is_empty())?.to_string();
        let values = v["values"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), v.as_f64()?)))
            .collect();
        Some(Self {
            name,
            amp: read_path(&v["amp"]),
            cab: read_path(&v["cab"]),
            values,
        })
    }

    fn write(&self) -> Value {
        let values: serde_json::Map<String, Value> = self
            .values
            .iter()
            .map(|(k, v)| (k.clone(), json!(v)))
            .collect();
        json!({
            "name": self.name,
            "amp": path_text(&self.amp),
            "cab": path_text(&self.cab),
            "values": values,
        })
    }

    /// The sound playing now, named `name`.
    fn capture(name: &str, setup: &Setup, reg: &ControlRegistry) -> Self {
        Self {
            name: name.to_string(),
            amp: setup.amp.clone(),
            cab: setup.cab.clone(),
            values: RIG_KEYS
                .iter()
                .filter_map(|k| Some((k.to_string(), reg.get(GROUP, k)?.get())))
                .collect(),
        }
    }

    /// Whether the sound playing differs from the rig.
    fn differs(&self, setup: &Setup, reg: &ControlRegistry) -> bool {
        self.amp != setup.amp
            || self.cab != setup.cab
            || self.values.iter().any(|(k, v)| {
                reg.get(GROUP, k)
                    .is_some_and(|c| (c.get() - v).abs() > 1e-6)
            })
    }
}

fn read_rigs(v: &Value) -> Vec<Rig> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Rig::read)
        .collect()
}

fn write_rigs(rigs: &[Rig]) -> Value {
    Value::Array(rigs.iter().map(Rig::write).collect())
}

/// Puts `rig` in `rigs` by name (over one of the same name), sorted;
/// returns where it went.
fn keep_rig(rigs: &mut Vec<Rig>, rig: Rig) -> usize {
    rigs.retain(|r| !r.name.eq_ignore_ascii_case(&rig.name));
    let name = rig.name.clone();
    rigs.push(rig);
    rigs.sort_by_key(|r| r.name.to_lowercase());
    rigs.iter().position(|r| r.name == name).unwrap_or(0)
}

/// What the title's picker lists.
#[derive(Default)]
struct Picker {
    /// 0 rigs, 1 amps, 2 cabs.
    tab: i32,
    /// The folder shown, in the kind's folder list.
    folder: usize,
    search: String,
    /// The rigs (indices in `rigs`) or files listed, in order.
    rigs: Vec<usize>,
    files: Vec<PathBuf>,
}

struct State {
    setup: Setup,
    /// The interfaces with inputs and how many each has, as the setup
    /// lists them.
    devices: Vec<(String, u16)>,
    rigs: Vec<Rig>,
    picker: Picker,
}

/// The files of `extensions` in `file`'s folder, sorted by name.
fn siblings(file: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    file.parent()
        .map(|dir| files_in(dir, extensions))
        .unwrap_or_default()
}

/// The files of `extensions` in `dir`, sorted by name.
fn files_in(dir: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| extensions.iter().any(|x| x.eq_ignore_ascii_case(e)))
        })
        .collect();
    found.sort_by_key(|p| p.file_name().map(|n| n.to_ascii_lowercase()));
    found
}

/// The file `delta` places from `file` among its folder's files of
/// `extensions`, wrapping round.
fn step(file: &Path, extensions: &[&str], delta: i32) -> Option<PathBuf> {
    let all = siblings(file, extensions);
    if all.is_empty() {
        return None;
    }
    let n = all.len() as i32;
    let at = all.iter().position(|p| p == file).map_or(0, |i| i as i32);
    Some(all[(at + delta).rem_euclid(n) as usize].clone())
}

fn stem(p: &Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn save(s: &State) {
    settings::set(KEY, s.setup.write());
}

/// Which pedal a file goes to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pedal {
    Amp,
    Cab,
}

impl Pedal {
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Pedal::Amp => AMP_EXTENSIONS,
            Pedal::Cab => CAB_EXTENSIONS,
        }
    }

    /// The picker's tab for it.
    fn of_tab(tab: i32) -> Option<Self> {
        match tab {
            1 => Some(Pedal::Amp),
            2 => Some(Pedal::Cab),
            _ => None,
        }
    }
}

fn strings(v: impl IntoIterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        v.into_iter().map(SharedString::from).collect::<Vec<_>>(),
    ))
}

fn folder_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

/// Shows the rigs in the title: their names, the one playing.
fn show_rigs(ui: &GuitarUi, s: &State) {
    ui.set_rigs(strings(s.rigs.iter().map(|r| r.name.clone())));
    let at = s.rigs.iter().position(|r| r.name == s.setup.rig);
    ui.set_rig(at.map_or(-1, |i| i as i32));
}

/// Fills the picker for its tab: the rigs, or the folders and the files of
/// the one picked (of every folder while searching).
fn show_picker(ui: &GuitarUi, s: &mut State) {
    let search = s.picker.search.to_lowercase();
    let matches = |name: &str| search.is_empty() || name.to_lowercase().contains(&search);
    ui.set_picker_tab(s.picker.tab);
    ui.set_search(s.picker.search.clone().into());
    match Pedal::of_tab(s.picker.tab) {
        None => {
            s.picker.rigs = (0..s.rigs.len())
                .filter(|&i| matches(&s.rigs[i].name))
                .collect();
            s.picker.files.clear();
            ui.set_folders(strings([]));
            ui.set_folder(-1);
            ui.set_files(strings(
                s.picker.rigs.iter().map(|&i| s.rigs[i].name.clone()),
            ));
            let at = s
                .picker
                .rigs
                .iter()
                .position(|&i| s.rigs[i].name == s.setup.rig);
            ui.set_file(at.map_or(-1, |i| i as i32));
        }
        Some(pedal) => {
            let folders = s.setup.folders(pedal).clone();
            if s.picker.folder >= folders.len() {
                s.picker.folder = 0;
            }
            let from: Vec<&PathBuf> = if search.is_empty() {
                folders.get(s.picker.folder).into_iter().collect()
            } else {
                folders.iter().collect()
            };
            s.picker.rigs.clear();
            s.picker.files = from
                .into_iter()
                .flat_map(|d| files_in(d, pedal.extensions()))
                .filter(|p| matches(&stem(p)))
                .collect();
            ui.set_folders(strings(folders.iter().map(|f| folder_name(f))));
            ui.set_folder(if folders.is_empty() || !search.is_empty() {
                -1
            } else {
                s.picker.folder as i32
            });
            ui.set_files(strings(s.picker.files.iter().map(|p| stem(p))));
            let current = s.setup.file(pedal);
            let at = s.picker.files.iter().position(|p| Some(p) == current);
            ui.set_file(at.map_or(-1, |i| i as i32));
        }
    }
}

/// Adds `folder` to `pedal`'s folders if it isn't there; returns where it is.
fn add_folder(setup: &mut Setup, pedal: Pedal, folder: &Path) -> usize {
    let list = setup.folders(pedal);
    match list.iter().position(|f| f == folder) {
        Some(i) => i,
        None => {
            list.push(folder.to_path_buf());
            list.len() - 1
        }
    }
}

/// Loads `path` on `pedal` in the background, then shows it (or why it
/// didn't load) and keeps it.
fn load_file(
    app: &slint::Weak<AppWindow>,
    guitar: &Guitar,
    state: &Rc<RefCell<State>>,
    pedal: Pedal,
    path: PathBuf,
) {
    let (weak, guitar) = (app.clone(), guitar.clone());
    let st = Rc::downgrade(state);
    // The state is the UI thread's; only the result comes back to it.
    let st = SendWeak(st);
    std::thread::spawn(move || {
        let result = check_kind(pedal, &path).and_then(|()| match pedal {
            Pedal::Amp => guitar.load_amp(&path).map(|i| i.name),
            Pedal::Cab => guitar.load_cab(&path).map(|i| i.name),
        });
        // The reason alone: the name is shown before it.
        let result = result.map_err(|e| reason(&e, &path));
        let _ = slint::invoke_from_event_loop(move || {
            let st = st;
            let Some(app) = weak.upgrade() else {
                return;
            };
            let ui = app.global::<GuitarUi>();
            match result {
                Ok(name) => {
                    let name = if name.is_empty() { stem(&path) } else { name };
                    match pedal {
                        Pedal::Amp => ui.set_amp_name(name.into()),
                        Pedal::Cab => ui.set_cab_name(name.into()),
                    }
                    ui.set_note("".into());
                    if let Some(state) = st.0.upgrade() {
                        let mut s = state.borrow_mut();
                        if let Some(dir) = path.parent() {
                            add_folder(&mut s.setup, pedal, dir);
                        }
                        match pedal {
                            Pedal::Amp => s.setup.amp = Some(path),
                            Pedal::Cab => s.setup.cab = Some(path),
                        }
                        save(&s);
                        show_picker(&ui, &mut s);
                    }
                }
                Err(e) => ui.set_note(format!("{} didn't load: {e}", stem(&path)).into()),
            }
        });
    });
}

/// Whether `path` is the kind of file `pedal` plays, by its extension: an
/// amp capture picked for the cab (or a sound file for the amp) says so
/// rather than failing to read.
fn check_kind(pedal: Pedal, path: &Path) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let is = |list: &[&str]| list.contains(&ext.as_str());
    match pedal {
        Pedal::Cab if is(AMP_EXTENSIONS) => Err(
            "it's an amp capture (.nam); load it on AMP. CAB takes an impulse response (.wav)"
                .into(),
        ),
        Pedal::Amp if is(CAB_EXTENSIONS) => Err(
            "it's a sound file; load an impulse response on CAB. AMP takes a .nam capture".into(),
        ),
        Pedal::Amp if !is(AMP_EXTENSIONS) => Err("AMP takes a .nam capture".into()),
        Pedal::Cab if !is(CAB_EXTENSIONS) => {
            Err("CAB takes an impulse response (.wav, .flac or .aiff)".into())
        }
        _ => Ok(()),
    }
}

/// An error without the file's path in front, which the note has no room
/// for.
fn reason(error: &str, path: &Path) -> String {
    let shown = path.display().to_string();
    error
        .strip_prefix(shown.as_str())
        .map(|r| r.trim_start_matches(':').trim_start())
        .unwrap_or(error)
        .to_string()
}

/// A weak handle carried through a thread and back to the UI thread,
/// where alone it is upgraded.
struct SendWeak(std::rc::Weak<RefCell<State>>);
// SAFETY: it is only created and upgraded on the UI thread; the worker
// thread only moves it back through `invoke_from_event_loop`.
unsafe impl Send for SendWeak {}

/// Routes the guitar's input as the instrument's (mono), or none.
fn route_input(app: &AppWindow, engine: &AudioEngine, s: &State) {
    let mut setup = settings::audio_setup();
    setup.inputs.retain(|r| r.role != InputRole::Instrument);
    if !s.setup.device.is_empty() {
        setup.inputs.push(InputRoute {
            role: InputRole::Instrument,
            device: s.setup.device.clone(),
            channel: s.setup.input,
            mono: true,
        });
    }
    settings::set_audio_setup(&setup);
    engine.set_inputs(&setup);
    instruments::show_routes(app, &engine.input_status(), &engine.status());
}

/// Fills the setup panel's lists and picks.
fn show_setup(app: &AppWindow, s: &mut State) {
    s.devices = input_devices()
        .into_iter()
        .map(|d| (d.name, d.channels))
        .collect();
    if !s.setup.device.is_empty() && !s.devices.iter().any(|(d, _)| *d == s.setup.device) {
        s.devices.push((s.setup.device.clone(), 0));
    }
    let device = s.devices.iter().position(|(d, _)| *d == s.setup.device);
    let channels = device.map_or(0, |i| s.devices[i].1);
    let input = (device.is_some() && s.setup.input < channels).then_some(s.setup.input);
    let model = |v: Vec<String>| {
        ModelRc::new(VecModel::from(
            v.into_iter().map(SharedString::from).collect::<Vec<_>>(),
        ))
    };
    let ui = app.global::<GuitarUi>();
    ui.set_devices(model(
        s.devices
            .iter()
            .map(|(d, n)| {
                if *n == 0 {
                    format!("{} (not found)", short_device(d))
                } else {
                    short_device(d).to_string()
                }
            })
            .collect(),
    ));
    ui.set_device(device.map_or(-1, |i| i as i32));
    ui.set_inputs(model(
        (0..channels).map(|c| format!("In {}", c + 1)).collect(),
    ));
    ui.set_input(input.map_or(-1, i32::from));
    ui.set_input_label(
        input
            .map(|c| input_label(&s.setup.device, c))
            .unwrap_or_default()
            .into(),
    );
}

/// Loads the amp and cab of the setup (or clears them).
fn load_pedals(app: &AppWindow, engine: &AudioEngine, state: &Rc<RefCell<State>>) {
    let (amp, cab) = {
        let s = state.borrow();
        (s.setup.amp.clone(), s.setup.cab.clone())
    };
    let ui = app.global::<GuitarUi>();
    let guitar = engine.guitar(0);
    let mut missing = Vec::new();
    for (pedal, path) in [(Pedal::Amp, amp), (Pedal::Cab, cab)] {
        match pedal {
            Pedal::Amp => ui.set_amp_name("".into()),
            Pedal::Cab => ui.set_cab_name("".into()),
        }
        match path {
            Some(path) if path.exists() => load_file(&app.as_weak(), &guitar, state, pedal, path),
            other => {
                if let Some(p) = other {
                    missing.push(stem(&p));
                }
                match pedal {
                    Pedal::Amp => guitar.clear_amp(),
                    Pedal::Cab => guitar.clear_cab(),
                }
            }
        }
    }
    ui.set_note(if missing.is_empty() {
        "".into()
    } else {
        format!("{} not found", missing.join(" and ")).into()
    });
}

/// Plays rig `index`: its knobs, its amp and its cab.
fn apply_rig(
    app: &AppWindow,
    engine: &AudioEngine,
    reg: &ControlRegistry,
    state: &Rc<RefCell<State>>,
    index: usize,
) {
    {
        let mut s = state.borrow_mut();
        let Some(rig) = s.rigs.get(index).cloned() else {
            return;
        };
        for (k, v) in &rig.values {
            if let Some(c) = reg.get(GROUP, k) {
                c.set(*v);
            }
        }
        s.setup.amp = rig.amp;
        s.setup.cab = rig.cab;
        s.setup.rig = rig.name;
        save(&s);
        let ui = app.global::<GuitarUi>();
        show_rigs(&ui, &s);
        ui.set_rig_changed(false);
    }
    load_pedals(app, engine, state);
}

/// The deck's pages.
const VIEW_LOOP: i32 = 1;
const VIEW_TUNE: i32 = 2;

/// Shows PLAY (0), LOOP (1) or TUNE (2): the tuner listens only on TUNE,
/// and the looper gets its memory the first time LOOP shows.
fn set_view(app: &AppWindow, engine: &AudioEngine, reg: &ControlRegistry, view: i32) {
    app.global::<GuitarUi>().set_view(view);
    if let Some(c) = reg.get(GROUP, "tuner") {
        c.set_bool(view == VIEW_TUNE);
    }
    if view == VIEW_LOOP {
        engine.guitar(0).enable_looper();
    }
}

/// Where a saved loop goes: a Loops folder beside the recordings, named
/// for the loop, its tempo and when.
fn loop_path(dir: &Path, which: i32, bpm: f64, now: &str) -> PathBuf {
    let letter = if which == 0 { "A" } else { "B" };
    dir.join(format!(
        "Guitar loop {letter} {} BPM {now}.wav",
        (bpm * 10.0).round() / 10.0
    ))
}

/// Puts the guitar on the instrument slot: the plugin and any hardware
/// synth come off, its input is routed, and its rig (or its amp and cab)
/// load again.
fn load(app: &AppWindow, engine: &AudioEngine, reg: &ControlRegistry, state: &Rc<RefCell<State>>) {
    if let Some(c) = reg.get(GROUP, "instrument") {
        c.set(0.0);
    }
    engine.hardware_synth(0).set(None);
    if let Some(c) = reg.get(GROUP, "guitar") {
        c.set_bool(true);
    }
    set_view(app, engine, reg, 0);
    let saved = settings::load();
    let first = saved[KEY].is_null();
    let (device, rig) = {
        let mut s = state.borrow_mut();
        s.setup = Setup::read(&saved[KEY]);
        s.rigs = read_rigs(&saved[RIGS_KEY]);
        show_setup(app, &mut s);
        route_input(app, engine, &s);
        show_rigs(&app.global::<GuitarUi>(), &s);
        let rig = s.rigs.iter().position(|r| r.name == s.setup.rig);
        (s.setup.device.clone(), rig)
    };
    match rig {
        Some(i) => apply_rig(app, engine, reg, state, i),
        None => load_pedals(app, engine, state),
    }
    if first || device.is_empty() {
        app.global::<GuitarUi>().set_setup_open(true);
    }
}

pub fn install(app: &AppWindow, engine: Rc<AudioEngine>, reg: Arc<ControlRegistry>) {
    let saved = settings::load();
    let state = Rc::new(RefCell::new(State {
        setup: Setup::read(&saved[KEY]),
        devices: Vec::new(),
        rigs: read_rigs(&saved[RIGS_KEY]),
        picker: Picker::default(),
    }));
    let ui = app.global::<GuitarUi>();
    show_rigs(&ui, &state.borrow());

    let (weak, st, e, r) = (app.as_weak(), state.clone(), engine.clone(), reg.clone());
    ui.on_load(move || {
        if let Some(app) = weak.upgrade() {
            load(&app, &e, &r, &st);
        }
    });

    for pedal in [Pedal::Amp, Pedal::Cab] {
        let (weak, st, e) = (app.as_weak(), state.clone(), engine.clone());
        let pick = move || {
            let (weak, st, guitar) = (weak.clone(), st.clone(), e.guitar(0));
            let prompt = match pedal {
                Pedal::Amp => tr_str!("Pick an amp capture (.nam)"),
                Pedal::Cab => tr_str!("Pick a cabinet impulse response"),
            };
            // The system's dialog waits for the user: off the UI thread.
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(crate::prefs::system_dialog(prompt, false));
            });
            let timer = Rc::new(slint::Timer::default());
            let t = timer.clone();
            timer.start(
                slint::TimerMode::Repeated,
                std::time::Duration::from_millis(100),
                move || match rx.try_recv() {
                    Ok(path) => {
                        t.stop();
                        if let Some(path) = path {
                            load_file(&weak, &guitar, &st, pedal, path);
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(_) => t.stop(),
                },
            );
        };
        match pedal {
            Pedal::Amp => ui.on_pick_amp(pick),
            Pedal::Cab => ui.on_pick_cab(pick),
        }

        let (weak, st, e) = (app.as_weak(), state.clone(), engine.clone());
        let step_by = move |delta: i32| {
            let current = {
                let s = st.borrow();
                match pedal {
                    Pedal::Amp => s.setup.amp.clone(),
                    Pedal::Cab => s.setup.cab.clone(),
                }
            };
            let extensions = match pedal {
                Pedal::Amp => AMP_EXTENSIONS,
                Pedal::Cab => CAB_EXTENSIONS,
            };
            if let Some(next) = current.and_then(|c| step(&c, extensions, delta)) {
                load_file(&weak, &e.guitar(0), &st, pedal, next);
            }
        };
        match pedal {
            Pedal::Amp => ui.on_step_amp(step_by),
            Pedal::Cab => ui.on_step_cab(step_by),
        }
    }

    let (weak, st, e) = (app.as_weak(), state.clone(), engine.clone());
    ui.on_clear_amp(move || {
        e.guitar(0).clear_amp();
        let mut s = st.borrow_mut();
        s.setup.amp = None;
        save(&s);
        if let Some(app) = weak.upgrade() {
            app.global::<GuitarUi>().set_amp_name("".into());
        }
    });
    let (weak, st, e) = (app.as_weak(), state.clone(), engine.clone());
    ui.on_clear_cab(move || {
        e.guitar(0).clear_cab();
        let mut s = st.borrow_mut();
        s.setup.cab = None;
        save(&s);
        if let Some(app) = weak.upgrade() {
            app.global::<GuitarUi>().set_cab_name("".into());
        }
    });

    let (weak, st) = (app.as_weak(), state.clone());
    ui.on_refresh_setup(move || {
        if let Some(app) = weak.upgrade() {
            show_setup(&app, &mut st.borrow_mut());
        }
    });
    let (weak, st, e) = (app.as_weak(), state.clone(), engine.clone());
    ui.on_set_device(move |i| {
        let Some(app) = weak.upgrade() else {
            return;
        };
        let mut s = st.borrow_mut();
        let Some((name, channels)) = s.devices.get(i.max(0) as usize).cloned() else {
            return;
        };
        s.setup.device = name;
        if s.setup.input >= channels {
            s.setup.input = 0;
        }
        save(&s);
        route_input(&app, &e, &s);
        show_setup(&app, &mut s);
    });
    let (weak, st, e) = (app.as_weak(), state.clone(), engine.clone());
    ui.on_set_input(move |i| {
        let Some(app) = weak.upgrade() else {
            return;
        };
        let mut s = st.borrow_mut();
        s.setup.input = i.max(0) as u16;
        save(&s);
        route_input(&app, &e, &s);
        show_setup(&app, &mut s);
    });

    let (weak, e, r) = (app.as_weak(), engine.clone(), reg.clone());
    ui.on_set_view(move |v| {
        if let Some(app) = weak.upgrade() {
            set_view(&app, &e, &r, v);
        }
    });

    // SAVE WAV: the loop as heard, written off the UI thread.
    let (weak, e, r) = (app.as_weak(), engine.clone(), reg.clone());
    ui.on_save_loop(move |which| {
        let guitar = e.guitar(0);
        let bpm = r.get(GROUP, "loop_bpm").map_or(120.0, |c| c.get());
        let dir = settings::recording()
            .dir
            .parent()
            .map(|d| d.join("Loops"))
            .unwrap_or_else(|| opendj_engine::recorder::default_dir().join("Loops"));
        let now = chrono::Local::now().format("%Y-%m-%d %H.%M.%S").to_string();
        let path = loop_path(&dir, which, bpm, &now);
        let weak = weak.clone();
        std::thread::spawn(move || {
            let note = match guitar.save_loop(which.max(0) as usize, &path) {
                Ok(_) => tr!("Saved {}", path.display()),
                Err(e) => tr!("The loop wasn't saved: {}", e),
            };
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(app) = weak.upgrade() {
                    app.global::<GuitarUi>().set_note(note.into());
                }
            });
        });
    });

    // Rigs.
    let (weak, st, e, r) = (app.as_weak(), state.clone(), engine.clone(), reg.clone());
    ui.on_step_rig(move |delta| {
        let Some(app) = weak.upgrade() else {
            return;
        };
        let next = {
            let s = st.borrow();
            let n = s.rigs.len() as i32;
            if n == 0 {
                return;
            }
            match s.rigs.iter().position(|r| r.name == s.setup.rig) {
                Some(at) => (at as i32 + delta).rem_euclid(n),
                None if delta < 0 => n - 1,
                None => 0,
            }
        };
        apply_rig(&app, &e, &r, &st, next as usize);
    });
    let (weak, st, e, r) = (app.as_weak(), state.clone(), engine.clone(), reg.clone());
    ui.on_pick_rig(move |i| {
        let Some(app) = weak.upgrade() else {
            return;
        };
        let rig = st.borrow().picker.rigs.get(i.max(0) as usize).copied();
        if let Some(rig) = rig {
            apply_rig(&app, &e, &r, &st, rig);
        }
    });
    let (weak, st, r) = (app.as_weak(), state.clone(), reg.clone());
    ui.on_save_rig(move |name| {
        let Some(app) = weak.upgrade() else {
            return;
        };
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let mut s = st.borrow_mut();
        let rig = Rig::capture(name, &s.setup, &r);
        keep_rig(&mut s.rigs, rig);
        s.setup.rig = name.to_string();
        settings::set(RIGS_KEY, write_rigs(&s.rigs));
        save(&s);
        let ui = app.global::<GuitarUi>();
        show_rigs(&ui, &s);
        ui.set_rig_changed(false);
        show_picker(&ui, &mut s);
    });
    let (weak, st) = (app.as_weak(), state.clone());
    ui.on_delete_rig(move |i| {
        let Some(app) = weak.upgrade() else {
            return;
        };
        let mut s = st.borrow_mut();
        let Some(rig) = s.picker.rigs.get(i.max(0) as usize).copied() else {
            return;
        };
        if rig >= s.rigs.len() {
            return;
        }
        let gone = s.rigs.remove(rig);
        if gone.name == s.setup.rig {
            s.setup.rig.clear();
            save(&s);
        }
        settings::set(RIGS_KEY, write_rigs(&s.rigs));
        let ui = app.global::<GuitarUi>();
        show_rigs(&ui, &s);
        show_picker(&ui, &mut s);
    });

    // The picker.
    let (weak, st) = (app.as_weak(), state.clone());
    ui.on_open_picker(move |tab| {
        let Some(app) = weak.upgrade() else {
            return;
        };
        let mut s = st.borrow_mut();
        s.picker.tab = tab.clamp(0, 2);
        s.picker.search.clear();
        if let Some(pedal) = Pedal::of_tab(s.picker.tab) {
            // The folder of the file playing, else the first.
            let current = s
                .setup
                .file(pedal)
                .and_then(|f| f.parent())
                .map(Path::to_path_buf);
            let folders = s.setup.folders(pedal);
            s.picker.folder = current
                .and_then(|c| folders.iter().position(|f| *f == c))
                .unwrap_or(0);
        }
        let ui = app.global::<GuitarUi>();
        show_picker(&ui, &mut s);
        ui.set_picker_ask(ui.get_picker_ask().wrapping_add(1));
    });
    let (weak, st) = (app.as_weak(), state.clone());
    ui.on_set_search(move |text| {
        if let Some(app) = weak.upgrade() {
            let mut s = st.borrow_mut();
            s.picker.search = text.to_string();
            show_picker(&app.global::<GuitarUi>(), &mut s);
        }
    });
    let (weak, st) = (app.as_weak(), state.clone());
    ui.on_pick_folder(move |i| {
        if let Some(app) = weak.upgrade() {
            let mut s = st.borrow_mut();
            s.picker.folder = i.max(0) as usize;
            s.picker.search.clear();
            show_picker(&app.global::<GuitarUi>(), &mut s);
        }
    });
    let (weak, st) = (app.as_weak(), state.clone());
    ui.on_remove_folder(move |i| {
        let Some(app) = weak.upgrade() else {
            return;
        };
        let mut s = st.borrow_mut();
        let Some(pedal) = Pedal::of_tab(s.picker.tab) else {
            return;
        };
        let list = s.setup.folders(pedal);
        if (i as usize) < list.len() && i >= 0 {
            list.remove(i as usize);
            save(&s);
            show_picker(&app.global::<GuitarUi>(), &mut s);
        }
    });
    let (weak, st) = (app.as_weak(), state.clone());
    ui.on_add_folder(move || {
        let Some(pedal) = Pedal::of_tab(st.borrow().picker.tab) else {
            return;
        };
        let (weak, st) = (weak.clone(), st.clone());
        let prompt = match pedal {
            Pedal::Amp => tr_str!("Pick a folder of amp captures"),
            Pedal::Cab => tr_str!("Pick a folder of impulse responses"),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::prefs::system_dialog(prompt, true));
        });
        let timer = Rc::new(slint::Timer::default());
        let t = timer.clone();
        timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(100),
            move || match rx.try_recv() {
                Ok(dir) => {
                    t.stop();
                    let (Some(dir), Some(app)) = (dir, weak.upgrade()) else {
                        return;
                    };
                    let mut s = st.borrow_mut();
                    s.picker.folder = add_folder(&mut s.setup, pedal, &dir);
                    s.picker.search.clear();
                    save(&s);
                    let ui = app.global::<GuitarUi>();
                    show_picker(&ui, &mut s);
                    // The dialog closed the picker: show it again.
                    ui.set_picker_ask(ui.get_picker_ask().wrapping_add(1));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(_) => t.stop(),
            },
        );
    });
    let (weak, st, e) = (app.as_weak(), state.clone(), engine.clone());
    ui.on_pick_file(move |i| {
        let (pedal, path) = {
            let s = st.borrow();
            let Some(pedal) = Pedal::of_tab(s.picker.tab) else {
                return;
            };
            let Some(path) = s.picker.files.get(i.max(0) as usize).cloned() else {
                return;
            };
            (pedal, path)
        };
        load_file(&weak, &e.guitar(0), &st, pedal, path);
    });

    // A knob or a file moved off the rig: its name shows it.
    let (weak, st, r) = (app.as_weak(), state.clone(), reg.clone());
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(300),
        move || {
            let Some(app) = weak.upgrade() else {
                return;
            };
            let ui = app.global::<GuitarUi>();
            if !ui.invoke_playing() {
                return;
            }
            let s = st.borrow();
            let changed = s
                .rigs
                .iter()
                .find(|rig| rig.name == s.setup.rig)
                .is_some_and(|rig| rig.differs(&s.setup, &r));
            if ui.get_rig_changed() != changed {
                ui.set_rig_changed(changed);
            }
        },
    );
    std::mem::forget(timer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setup_reads_back_as_written() {
        let setup = Setup {
            device: "MOTU M4".into(),
            input: 2,
            amp: Some(PathBuf::from("/caps/Plexi.nam")),
            cab: None,
            amp_folders: vec![PathBuf::from("/caps")],
            cab_folders: Vec::new(),
            rig: "Clean".into(),
        };
        assert_eq!(Setup::read(&setup.write()), setup);
        assert_eq!(Setup::read(&Value::Null), Setup::default());
    }

    #[test]
    fn the_pedals_step_through_their_folder_and_wrap() {
        let dir = std::env::temp_dir().join(format!("opendj-guitar-app-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["b.nam", "A.nam", "c.NAM", "cab.wav", "notes.txt"] {
            std::fs::write(dir.join(f), "").unwrap();
        }
        let names = |v: Vec<PathBuf>| v.iter().map(|p| stem(p)).collect::<Vec<_>>();
        assert_eq!(
            names(siblings(&dir.join("b.nam"), AMP_EXTENSIONS)),
            ["A", "b", "c"]
        );
        assert_eq!(
            stem(&step(&dir.join("c.NAM"), AMP_EXTENSIONS, 1).unwrap()),
            "A"
        );
        assert_eq!(
            stem(&step(&dir.join("A.nam"), AMP_EXTENSIONS, -1).unwrap()),
            "c"
        );
        assert_eq!(
            names(siblings(&dir.join("cab.wav"), CAB_EXTENSIONS)),
            ["cab"]
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_saved_loop_is_named_for_its_loop_and_tempo() {
        let p = loop_path(Path::new("/m/Loops"), 1, 119.96, "2026-12-08 11.30.00");
        assert_eq!(
            p,
            Path::new("/m/Loops/Guitar loop B 120 BPM 2026-12-08 11.30.00.wav")
        );
    }

    #[test]
    fn rigs_read_back_and_keep_one_per_name_sorted() {
        let rig = |name: &str, drive: f64| Rig {
            name: name.into(),
            amp: Some(PathBuf::from("/caps/Plexi.nam")),
            cab: None,
            values: vec![("guitar_drive".into(), drive)],
        };
        let mut rigs = Vec::new();
        assert_eq!(keep_rig(&mut rigs, rig("Lead", 6.0)), 0);
        assert_eq!(keep_rig(&mut rigs, rig("clean", 0.0)), 0);
        assert_eq!(keep_rig(&mut rigs, rig("LEAD", 9.0)), 1);
        assert_eq!(rigs.len(), 2);
        assert_eq!(rigs[1].values, [("guitar_drive".to_string(), 9.0)]);
        assert_eq!(read_rigs(&write_rigs(&rigs)), rigs);
        assert!(read_rigs(&json!([{ "name": "" }, 3])).is_empty());
    }

    #[test]
    fn a_rig_differs_once_a_knob_or_a_file_moves() {
        let reg = ControlRegistry::new();
        let drive = reg.create(
            GROUP,
            "guitar_drive",
            0.0,
            -24.0,
            24.0,
            opendj_control::Behavior::Linear,
        );
        let setup = Setup {
            amp: Some(PathBuf::from("/caps/Plexi.nam")),
            ..Setup::default()
        };
        let rig = Rig::capture("Lead", &setup, &reg);
        assert!(!rig.differs(&setup, &reg));
        drive.set(3.0);
        assert!(rig.differs(&setup, &reg));
        drive.set(0.0);
        assert!(rig.differs(&Setup::default(), &reg));
    }
}

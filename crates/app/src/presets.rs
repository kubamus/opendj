//! Instrument presets: a sound kept under a name, to find and play again.
//! One JSON file per preset in `Instruments/Presets/<instrument>/` under
//! the config folder. A plugin's preset holds its whole state (from the
//! plugin host); a Groove Box's holds its kit, patterns, swing and tracks'
//! sound settings (its controls).
//!
//! On a deck, ‹ › step through the playing instrument's presets in name
//! order and SAVE keeps, saves as new or renames (`PresetUi`); the
//! Instruments browser lists them (see `crate::instruments`).
//!
//! A plugin's own presets are listed too, after the user's: VST3
//! `.vstpreset` and AU `.aupreset` files from the folders those formats
//! keep them in, what a CLAP plugin's preset discovery lists, and an Audio
//! Unit's factory presets (those two asked in a throwaway helper in the
//! background, and kept in `Instruments/Plugin presets.json` to show at
//! once next time). They are read only: SAVE on one keeps a copy as the
//! user's.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use opendj_control::ControlRegistry;
use opendj_engine::groove::groove_group;
use opendj_engine::plugins::{own_presets, plugin_presets, Plugin, SoundChange};
use opendj_engine::AudioEngine;
use serde_json::{json, Map, Value};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::{groove_box, settings, AppWindow, PresetItem, PresetUi, TagGroup, TagLine};

/// The instrument key of the Groove Box's presets.
pub const GROOVE: &str = "groove";

/// The Groove Box's controls a preset leaves alone: whether it plays, its
/// tempo and ducking belong to the mix, not the sound.
const GROOVE_SKIPPED: [&str; 6] = [
    "enabled",
    "bpm",
    "follow",
    "tempo_scale",
    "duck_deck",
    "duck_amount",
];

/// Tags a preset can have, as Arturia's library names them: what kind of
/// sound it is (with a sub-type under each), its genres, its style and its
/// character. The browser's menus narrow the list to presets with them.
pub const TYPES: [&str; 15] = [
    "Bass",
    "Keys",
    "Lead",
    "Pad",
    "Piano",
    "Electric Piano",
    "Organ",
    "Strings",
    "Brass & Winds",
    "Drums",
    "Sequence",
    "Vocal",
    "Sound Effects",
    "Custom",
    "Template",
];

/// Each type's sub-types, in the types' order ("Custom" has the user's).
pub const SUBTYPES: [(&str, &[&str]); 13] = [
    (
        "Bass",
        &[
            "Bass Line",
            "Hard Bass",
            "Plucked Bass",
            "Soft Bass",
            "Sub Bass",
        ],
    ),
    (
        "Keys",
        &[
            "Bells",
            "Classic Synth Keys",
            "Evolving Keys",
            "Lofi Keys",
            "Mallets",
            "Percussive Keys",
            "Plucked Keys",
        ],
    ),
    (
        "Lead",
        &[
            "Big Lead",
            "Dirty Lead",
            "Hard Lead",
            "Percussive Lead",
            "Plucked Lead",
            "Poly Lead",
            "Soft Lead",
            "Solo Lead",
            "Synced Lead",
        ],
    ),
    (
        "Pad",
        &[
            "Atmosphere",
            "Bright Pad",
            "Choir",
            "Classic Synth Pad",
            "Evolving Pad",
            "Strings Pad",
        ],
    ),
    (
        "Piano",
        &[
            "Acoustic Grand",
            "Acoustic Upright",
            "Grand Piano",
            "Hybrid",
            "Percussive",
        ],
    ),
    (
        "Electric Piano",
        &["Classic EP", "Clavinet", "Creative EP", "Digital Piano"],
    ),
    (
        "Organ",
        &[
            "Combo Organ",
            "Pipe Organ",
            "Synth Organ",
            "Tonewheel Organ",
        ],
    ),
    (
        "Strings",
        &[
            "Bowed Strings",
            "Guitar",
            "Plucked Strings",
            "String Ensemble",
        ],
    ),
    (
        "Brass & Winds",
        &[
            "Brass Acoustic",
            "Brass Hybrid",
            "Brass Synth",
            "Winds Acoustic",
            "Winds Hybrid",
            "Winds Synth",
            "Woodwind",
        ],
    ),
    (
        "Drums",
        &[
            "Clap",
            "Cowbell",
            "Creative Drums",
            "Cymbal",
            "Drum Kit",
            "Drum Loop",
            "High Hat",
            "Kick",
            "Percussion",
            "Snare",
            "Tom",
        ],
    ),
    (
        "Sequence",
        &[
            "Arpeggio",
            "Melodic Sequence",
            "Noise Sequence",
            "Rhythmic Sequence",
        ],
    ),
    ("Vocal", &["Real Choir", "Synth Choir", "Vocoder"]),
    (
        "Sound Effects",
        &[
            "Ambient SFX",
            "Creative SFX",
            "Drone",
            "Hit",
            "Machines",
            "Nature Sounds",
            "Noise",
            "Soundtrack",
            "Sweeps",
        ],
    ),
];

/// Every sub-type, in [`SUBTYPES`]' order.
pub fn subtypes() -> impl Iterator<Item = &'static str> {
    SUBTYPES.iter().flat_map(|(_, s)| s.iter().copied())
}

pub const GENRES: [&str; 51] = [
    "60s",
    "70s",
    "80s",
    "90s",
    "Ambient",
    "Bass Music",
    "Berlin",
    "Breakbeat",
    "Chiptune",
    "Cinematic",
    "Classical",
    "Detroit",
    "Disco",
    "Downtempo",
    "Drum & Bass",
    "Dub / Reggae",
    "Dubstep",
    "Electro",
    "Experimental",
    "Footwork",
    "Funk",
    "Fusion",
    "Future Bass",
    "Game Audio",
    "Grime",
    "Hard Techno",
    "Heavy Metal",
    "Hip Hop / Trap",
    "House",
    "IDM",
    "Indie Dance",
    "Industrial",
    "Jazz / Blues",
    "Jungle",
    "Latin",
    "Lofi",
    "Minimal",
    "Modern",
    "Pop",
    "Psytrance",
    "Reggaeton",
    "Rock",
    "Soul / R&B",
    "Soundtrack",
    "Synthwave",
    "Techno",
    "Trance",
    "Trip Hop",
    "Tropical House",
    "UK Garage",
    "World",
];

pub const STYLES: [&str; 25] = [
    "Acid",
    "Airy",
    "Atmospheric",
    "Bizarre",
    "Bright",
    "Classic",
    "Clean",
    "Complex",
    "Dark",
    "Deep",
    "Dirty",
    "Funky",
    "Hard",
    "Harsh",
    "Huge",
    "Mellow",
    "Melodic",
    "Punchy",
    "Sad",
    "Sharp",
    "Simple",
    "Soft",
    "Soundscape",
    "Thin",
    "Warm",
];

/// Arturia's characteristics; ones it adds later are kept as it writes
/// them, after these.
pub const CHARACTERS: [&str; 40] = [
    "Ad Libs",
    "Acoustic",
    "Additive",
    "Amp",
    "Analog",
    "Arpeggiated",
    "Chord",
    "Delay",
    "Digital",
    "Distorted",
    "Dry",
    "Ensemble",
    "Evolving",
    "Filtered",
    "FM",
    "Gated",
    "Glide",
    "Glitch",
    "Granular",
    "Hoover",
    "Hybrid",
    "Layered",
    "Leslie",
    "Long",
    "Multi / Split",
    "Natural",
    "Noise",
    "Phrases",
    "Processed",
    "Random",
    "Reese",
    "Reverb",
    "Reversed",
    "Rise",
    "Sample-based",
    "Sequence / Loop",
    "Short",
    "Slow Attack",
    "Solo",
    "Stab",
];

/// The tag groups a preset can be tagged with by hand, as the tagger
/// shows them.
pub const TAG_GROUPS: [(&str, &[&str]); 4] = [
    ("TYPE", &TYPES),
    ("GENRE", &GENRES),
    ("STYLE", &STYLES),
    ("CHARACTER", &CHARACTERS),
];

/// Every tag, types first, as the screens number them.
pub fn tags() -> impl Iterator<Item = &'static str> {
    TAG_GROUPS.iter().flat_map(|(_, t)| t.iter().copied())
}

/// An older tag (before the tags followed Arturia's) as it is named now;
/// none for one that went.
pub fn current_tag(tag: &str) -> Option<&str> {
    match tag {
        "Arp" => Some("Sequence"),
        "FX" => Some("Sound Effects"),
        "Brass" => Some("Brass & Winds"),
        "Pluck" => None,
        t => Some(t),
    }
}

/// A preset as listed: what the browser and ‹ › need, without its sound.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preset {
    pub name: String,
    /// [`GROOVE`] or the plugin's key.
    pub instrument: String,
    /// The instrument's name when saved ("Jun-6 V", "Groove Box").
    pub instrument_name: String,
    pub path: PathBuf,
    /// Its tags, from [`TAG_GROUPS`] (others kept as written).
    pub tags: Vec<String>,
    /// One of the plugin's own, not one of the user's: a `.vstpreset` or
    /// `.aupreset` file at `path`, or one a CLAP plugin listed.
    pub from_plugin: bool,
    /// A preset the plugin listed itself (CLAP, AU factory), as it gave it
    /// (`path` is then this too, to tell presets apart); empty for a file.
    pub reference: String,
    /// Genres and styles its maker's library gives it (Arturia's).
    pub genres: Vec<String>,
    pub styles: Vec<String>,
    /// Liked in its maker's library.
    pub liked: bool,
    /// Arturia's own type and sub-type for one of its presets ("Keys",
    /// "Bells"); empty for every other preset.
    pub arturia_type: String,
    pub arturia_subtype: String,
}

/// An instrument plugin the Instrument input lists.
#[derive(Clone, Debug, Default)]
pub struct Instrument {
    pub key: String,
    /// As its picker shows it.
    pub name: String,
    /// As the plugin names itself and its maker: its presets' folders.
    pub plugin_name: String,
    pub maker: String,
}

fn root() -> Option<PathBuf> {
    settings::config_dir().map(|d| d.join("Instruments").join("Presets"))
}

/// A name made safe for a file or folder name.
fn file_safe(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| {
            if r#"/\:*?"<>|"#.contains(c) || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim_matches(['.', ' ']).to_string();
    if s.is_empty() {
        "Preset".into()
    } else {
        s
    }
}

/// Every preset under `root`, by instrument then name.
fn list_in(root: &Path) -> Vec<Preset> {
    let mut out = Vec::new();
    let Ok(folders) = std::fs::read_dir(root) else {
        return out;
    };
    for folder in folders.flatten() {
        let Ok(files) = std::fs::read_dir(folder.path()) else {
            continue;
        };
        for f in files.flatten() {
            let path = f.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let Some(v) = std::fs::read(&path)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            else {
                continue;
            };
            let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
            if text("instrument").is_empty() {
                continue;
            }
            out.push(Preset {
                name: text("name"),
                instrument: text("instrument"),
                instrument_name: text("instrument_name"),
                path,
                tags: v["tags"]
                    .as_array()
                    .map(|a| {
                        let mut tags: Vec<String> = Vec::new();
                        for t in a.iter().filter_map(|t| t.as_str()).filter_map(current_tag) {
                            if !tags.iter().any(|x| x == t) {
                                tags.push(t.to_string());
                            }
                        }
                        tags
                    })
                    .unwrap_or_default(),
                from_plugin: false,
                ..Preset::default()
            });
        }
    }
    sort(&mut out);
    out
}

/// The plugin's own presets of each of `plugins`: files where its format
/// keeps them, or what it listed itself (`listed`, by key).
fn plugins_own(
    plugins: &[Instrument],
    listed: &HashMap<String, Vec<(String, String)>>,
    arturia: &[crate::arturia::Found],
    nks: &[crate::nks::Found],
) -> Vec<Preset> {
    let mut out = Vec::new();
    for p in plugins {
        for (name, reference) in listed.get(&p.key).into_iter().flatten() {
            out.push(Preset {
                name: name.clone(),
                instrument: p.key.clone(),
                instrument_name: p.name.clone(),
                path: PathBuf::from(reference),
                // openDJ FM's factory presets say what sound they are.
                tags: opendj_engine::plugins::fm::preset_type(reference)
                    .filter(|_| p.key.starts_with("builtin:"))
                    .map(|t| vec![t.to_string()])
                    .unwrap_or_default(),
                from_plugin: true,
                reference: reference.clone(),
                ..Preset::default()
            });
        }
        let Some((format, class)) = format_of(&p.key) else {
            continue;
        };
        for f in plugin_presets::find(format, &p.maker, &p.plugin_name, class) {
            out.push(Preset {
                name: f.name,
                instrument: p.key.clone(),
                instrument_name: p.name.clone(),
                path: f.path,
                tags: Vec::new(),
                from_plugin: true,
                ..Preset::default()
            });
        }
        if is_arturia(p) {
            for f in arturia.iter().filter(|f| arturia_plays(p, f)) {
                out.push(Preset {
                    name: f.name.clone(),
                    instrument: p.key.clone(),
                    instrument_name: p.name.clone(),
                    path: f.path.clone(),
                    tags: f.types.iter().chain(&f.characters).cloned().collect(),
                    from_plugin: true,
                    genres: f.genres.clone(),
                    styles: f.styles.clone(),
                    liked: f.liked,
                    arturia_type: f.arturia_type.clone(),
                    arturia_subtype: f.arturia_subtype.clone(),
                    ..Preset::default()
                });
            }
        }
        let own_name = if p.plugin_name.trim().is_empty() {
            &p.name
        } else {
            &p.plugin_name
        };
        for f in nks
            .iter()
            .filter(|f| crate::nks::is_for(f, &p.key, own_name) && crate::nks::loads(f, &p.key))
        {
            out.push(Preset {
                name: f.name.clone(),
                instrument: p.key.clone(),
                instrument_name: p.name.clone(),
                path: f.path.clone(),
                tags: f.types.iter().chain(&f.characters).cloned().collect(),
                from_plugin: true,
                styles: f.styles.clone(),
                arturia_subtype: f.subtype.clone(),
                ..Preset::default()
            });
        }
    }
    out
}

/// Whether `p` is one of Arturia's, whose presets its library lists.
fn is_arturia(p: &Instrument) -> bool {
    p.maker.to_lowercase().contains("arturia")
}

/// Whether Arturia instrument `p` plays library preset `f`: only those in
/// its own folder. A preset file is one instrument's saved sound, so it
/// loads as that instrument's state and no other's. Analog Lab lists the
/// other instruments' sounds too ("made for Analog Lab"), but its own
/// state wraps each sound with the engine it plays on; handed another
/// instrument's file as is, it keeps playing its last sound while openDJ
/// shows the new name. Those sounds show under their own instrument.
fn arturia_plays(p: &Instrument, f: &crate::arturia::Found) -> bool {
    f.folder.eq_ignore_ascii_case(p.plugin_name.trim())
}

/// Reads Arturia's library in the background when an Arturia instrument
/// is listed and the library changed since it was last read; its presets
/// show once read.
fn read_arturia(app: &AppWindow, plugins: &[Instrument]) {
    if !plugins.iter().any(is_arturia) {
        return;
    }
    let Some(dir) = crate::arturia::library() else {
        return;
    };
    let changed = crate::arturia::changed(&dir);
    let stale = STATE.with_borrow_mut(|s| {
        let stale = changed.is_none() || s.arturia_read != changed;
        s.arturia_read = changed;
        stale
    });
    if !stale {
        return;
    }
    let weak = app.as_weak();
    let _ = std::thread::Builder::new()
        .name("arturia presets".into())
        .spawn(move || {
            let found = match crate::arturia::read(&dir) {
                Ok(found) => found,
                Err(e) => {
                    eprintln!("Arturia presets: {e}");
                    return;
                }
            };
            let _ = slint::invoke_from_event_loop(move || {
                STATE.with_borrow_mut(|s| s.arturia = std::rc::Rc::new(found));
                if let Some(app) = weak.upgrade() {
                    rescan();
                    crate::instruments::presets_changed(&app);
                }
            });
        });
}

/// Reads the keyboard-standard preset files (`crate::nks`) in the
/// background when a plugin other than Arturia's is listed and what lists
/// them changed since they were last read; their presets show once read.
fn read_nks(app: &AppWindow, plugins: &[Instrument]) {
    if !plugins
        .iter()
        .any(|p| !is_arturia(p) && (p.key.starts_with("vst3:") || p.key.starts_with("au:")))
    {
        return;
    }
    let changed = crate::nks::changed();
    let stale = STATE.with_borrow_mut(|s| {
        let stale = changed.is_none() || s.nks_read != changed;
        s.nks_read = changed;
        stale
    });
    if !stale || changed.is_none() {
        return;
    }
    let weak = app.as_weak();
    let _ = std::thread::Builder::new()
        .name("nks presets".into())
        .spawn(move || {
            let found = crate::nks::read();
            let _ = slint::invoke_from_event_loop(move || {
                STATE.with_borrow_mut(|s| s.nks = std::rc::Rc::new(found));
                if let Some(app) = weak.upgrade() {
                    rescan();
                    crate::instruments::presets_changed(&app);
                }
            });
        });
}

/// The plugin a key names, for the formats that list their own presets:
/// a CLAP plugin (its file and id) or an Audio Unit.
fn listing_plugin(key: &str) -> Option<Plugin> {
    if let Some(id) = key.strip_prefix("builtin:") {
        return Some(Plugin::Builtin { id: id.to_string() });
    }
    if let Some(id) = key.strip_prefix("au:") {
        return Some(Plugin::Au { id: id.to_string() });
    }
    let (file, id) = key.strip_prefix("clap:")?.rsplit_once('#')?;
    Some(Plugin::Clap {
        file: PathBuf::from(file),
        id: id.to_string(),
    })
}

/// Where the plugins' own lists are kept between runs.
fn listed_file() -> Option<PathBuf> {
    settings::config_dir().map(|d| d.join("Instruments").join("Plugin presets.json"))
}

fn read_listed() -> HashMap<String, Vec<(String, String)>> {
    listed_file()
        .and_then(|f| std::fs::read(f).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn write_listed(listed: &HashMap<String, Vec<(String, String)>>) {
    let Some(file) = listed_file() else {
        return;
    };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_vec_pretty(listed) {
        let _ = std::fs::write(file, text);
    }
}

/// How long one CLAP plugin may take to list its presets.
const LIST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Asks each CLAP plugin and Audio Unit of `plugins` not asked yet this
/// run for its own presets, one after another in the background; each answer is kept and
/// shown as it comes.
fn ask_plugins(app: &AppWindow, plugins: &[Instrument]) {
    let Some(helper) = opendj_engine::plugin_helper() else {
        return;
    };
    let todo: Vec<(String, Plugin)> = STATE.with_borrow_mut(|s| {
        plugins
            .iter()
            .filter(|p| s.asked.insert(p.key.clone()))
            .filter_map(|p| listing_plugin(&p.key).map(|plugin| (p.key.clone(), plugin)))
            .collect()
    });
    if todo.is_empty() {
        return;
    }
    let weak = app.as_weak();
    let _ = std::thread::Builder::new()
        .name("plugin presets".into())
        .spawn(move || {
            for (key, plugin) in todo {
                let found = match own_presets(&helper, &plugin, LIST_TIMEOUT) {
                    Ok(found) => found,
                    Err(e) => {
                        eprintln!("presets of {key}: {e}");
                        continue;
                    }
                };
                let weak = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    let changed = STATE.with_borrow_mut(|s| {
                        let changed = s.listed.get(&key) != Some(&found);
                        if found.is_empty() {
                            s.listed.remove(&key);
                        } else {
                            s.listed.insert(key, found);
                        }
                        if changed {
                            write_listed(&s.listed);
                        }
                        changed
                    });
                    if let (true, Some(app)) = (changed, weak.upgrade()) {
                        rescan();
                        crate::instruments::presets_changed(&app);
                    }
                });
            }
        });
}

/// A plugin key's format ("vst3" or "au"), and its VST3 class id, for the
/// formats whose presets are files.
fn format_of(key: &str) -> Option<(&'static str, &str)> {
    if let Some(rest) = key.strip_prefix("vst3:") {
        Some(("vst3", rest.rsplit_once('#').map_or("", |(_, id)| id)))
    } else if key.starts_with("au:") {
        Some(("au", ""))
    } else {
        None
    }
}

/// The sound a plugin's own preset file holds, as the plugin host takes it.
fn file_state(preset: &Preset) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(&preset.path).map_err(|e| format!("can't read it ({e})"))?;
    // An Arturia preset is the instrument's own saved sound.
    if crate::arturia::is_preset(&bytes) {
        return crate::arturia::plugin_state(&preset.instrument, &bytes, &preset.name);
    }
    if crate::nks::is_preset(&bytes) {
        return crate::nks::plugin_state(&preset.instrument, &bytes, &preset.name);
    }
    match format_of(&preset.instrument) {
        Some(("vst3", _)) => plugin_presets::vst3_state(&bytes),
        // An `.aupreset` is the unit's class info, as the AU helper keeps it.
        Some(("au", _)) => Ok(bytes),
        _ => Err("its format has no preset files".into()),
    }
}

/// By instrument, the user's before the plugin's own, then by name.
fn sort(presets: &mut [Preset]) {
    presets.sort_by_cached_key(|p| {
        (
            p.instrument_name.to_lowercase(),
            p.from_plugin,
            p.name.to_lowercase(),
        )
    });
}

/// Writes a new preset file under `root` and returns its path; a name
/// already taken for the instrument gets " 2", " 3"...
fn write_new(root: &Path, mut body: Map<String, Value>, name: &str) -> Result<PathBuf, String> {
    let instrument_name = body["instrument_name"].as_str().unwrap_or("Instrument");
    let folder = root.join(file_safe(instrument_name));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let base = name.trim();
    let base = if base.is_empty() { "Preset" } else { base };
    let mut n = 1;
    let (name, path) = loop {
        let name = if n == 1 {
            base.to_string()
        } else {
            format!("{base} {n}")
        };
        let path = folder.join(format!("{}.json", file_safe(&name)));
        if !path.exists() {
            break (name, path);
        }
        n += 1;
    };
    body.insert("name".into(), json!(name));
    write(&path, &body)?;
    Ok(path)
}

/// Writes `body` to `path` through a temporary file.
fn write(path: &Path, body: &Map<String, Value>) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    let text = serde_json::to_vec_pretty(body).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn read(path: &Path) -> Result<Map<String, Value>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    match serde_json::from_slice(&bytes) {
        Ok(Value::Object(m)) => Ok(m),
        _ => Err("the preset file is damaged".into()),
    }
}

/// Renames the preset at `path`; returns its new path.
/// Gives the preset at `path` tag `tag`, or takes it away if it has it.
fn toggle_tag(path: &Path, tag: &str) -> Result<(), String> {
    let mut body = read(path)?;
    let mut tags: Vec<Value> = body
        .get("tags")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    // An older name for it counts as it (see [`current_tag`]).
    let is = |t: &Value| t.as_str().and_then(current_tag) == Some(tag);
    if tags.iter().any(is) {
        tags.retain(|t| !is(t));
    } else {
        tags.push(json!(tag));
    }
    body.insert("tags".into(), Value::Array(tags));
    write(path, &body)
}

fn rename_file(path: &Path, name: &str) -> Result<PathBuf, String> {
    let mut body = read(path)?;
    let name = name.trim();
    if name.is_empty() {
        return Err("a preset needs a name".into());
    }
    let folder = path.parent().ok_or("no folder")?;
    let new = folder.join(format!("{}.json", file_safe(name)));
    if new != path && new.exists() {
        return Err(format!("there is already a preset called {name}"));
    }
    body.insert("name".into(), json!(name));
    write(&new, &body)?;
    if new != path {
        let _ = std::fs::remove_file(path);
    }
    Ok(new)
}

/// A preset's file body, before its name.
fn body(instrument: &str, instrument_name: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("format".into(), json!(1));
    m.insert("instrument".into(), json!(instrument));
    m.insert("instrument_name".into(), json!(instrument_name));
    m.insert("tags".into(), json!([]));
    m
}

/// The plugin sound `preset` holds, as the plugin host loads it, for a
/// Session track. None for a Groove Box preset or one the plugin lists
/// itself (loaded by its reference, which a track can't take yet).
pub(crate) fn sound_of(preset: &Preset) -> Option<Vec<u8>> {
    if preset.instrument == GROOVE || !preset.reference.is_empty() {
        return None;
    }
    if preset.from_plugin {
        return file_state(preset).ok();
    }
    plugin_state(&read(&preset.path).ok()?).ok()
}

/// The sound a plugin preset's body holds.
fn plugin_state(body: &Map<String, Value>) -> Result<Vec<u8>, String> {
    let text = body["state"].as_str().ok_or("the preset holds no sound")?;
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .map_err(|_| "the preset's sound is damaged".to_string())
}

/// The step sequencer's controls kept in a plugin preset (see
/// `opendj_engine::seq::pattern_keys`): only those it knows, so a preset
/// can't set anything else.
fn sequencer_values(body: &Map<String, Value>) -> Vec<(String, f64)> {
    let Some(saved) = body.get("sequencer").and_then(Value::as_object) else {
        return Vec::new();
    };
    opendj_engine::seq::pattern_keys()
        .into_iter()
        .filter_map(|k| saved.get(&k).and_then(Value::as_f64).map(|v| (k, v)))
        .collect()
}

/// A plugin preset's knob picks, (knob, parameter id); none in a preset
/// saved before knobs could be picked.
fn knob_picks(body: &Map<String, Value>) -> Option<Vec<(usize, u32)>> {
    let list = body.get("knobs")?.as_array()?;
    Some(
        list.iter()
            .filter_map(|p| {
                let knob = p.get(0)?.as_u64()?;
                let id = p.get(1)?.as_u64()?;
                Some((usize::try_from(knob).ok()?, u32::try_from(id).ok()?))
            })
            .collect(),
    )
}

/// What a deck plays that can have presets.
#[derive(Clone, Debug, PartialEq)]
enum Playing {
    Groove,
    /// The instrument plugin's place in the Instrument input's list.
    Plugin(usize),
    Nothing,
}

#[derive(Default)]
struct State {
    presets: Vec<Preset>,
    /// The instrument plugins the Instrument input lists.
    plugins: Vec<Instrument>,
    /// The presets plugins listed themselves, by key.
    listed: HashMap<String, Vec<(String, String)>>,
    /// The plugins asked for their list this run.
    asked: HashSet<String>,
    /// Arturia's library, as last read, and when it had last changed then.
    arturia: std::rc::Rc<Vec<crate::arturia::Found>>,
    arturia_read: Option<std::time::SystemTime>,
    /// The keyboard-standard preset files, as last read, and when what
    /// lists them had last changed then.
    nks: std::rc::Rc<Vec<crate::nks::Found>>,
    nks_read: Option<std::time::SystemTime>,
    /// Each deck's Groove Box preset.
    groove: Vec<Option<PathBuf>>,
    /// Each instrument slot's preset.
    instrument: Vec<Option<PathBuf>>,
    /// The preset of the Session track each deck plays on its own.
    session: Vec<Option<PathBuf>>,
    /// The names shown, by deck, to skip setting them when unchanged, and
    /// their tags (see [`show`]).
    shown: Vec<String>,
    shown_tags: Vec<bool>,
    shown_changed: Vec<bool>,
    shown_own: Vec<bool>,
    /// The preset picker: the deck it was opened for, its group (see
    /// [`in_group`]; empty for all) and its search.
    picker_deck: usize,
    picker_group: String,
    picker_search: String,
    /// The picker's groups as shown, by row.
    picker_groups: Vec<String>,
    /// Where a controller's knob is in the presets (see [`browse`]).
    cursor: Option<Cursor>,
    /// Each deck's knob values when its preset was loaded or saved, to
    /// tell when the sound changed (see [`Baseline`]).
    baselines: Vec<Option<Baseline>>,
}

/// A preset's knob values as loaded or saved. A plugin reports its values
/// back a little after a sound is loaded, so for [`SETTLE`] the values
/// are taken again rather than compared.
struct Baseline {
    path: PathBuf,
    since: Instant,
    values: Vec<f64>,
}

/// The first instrument slot's control group: the one a hardware synth
/// plays in.
const INSTRUMENT: &str = "[Instrument1]";

/// Instrument slot `n`'s control group, `[Instrument1]` to `[Instrument4]`.
fn slot_group(n: usize) -> String {
    format!("[Instrument{}]", n + 1)
}

/// The `[ChannelN],live_input` that plays instrument slot `n`.
fn slot_live(n: usize) -> f64 {
    [3.0, 12.0, 13.0, 14.0][n.min(3)]
}

/// A controller's place in the instrument deck's presets while its knob
/// turns: in the groups column or the presets column, and the preset it
/// is on (an index in [`all`]). Only `enter` or `load` loads it.
#[derive(Clone)]
struct Cursor {
    deck: usize,
    on_groups: bool,
    preset: Option<usize>,
    since: Instant,
}

/// How long a cursor nobody moves stays shown.
const CURSOR_IDLE: Duration = Duration::from_secs(6);

/// How long after a preset is loaded or saved its knobs may still move to
/// the loaded sound without counting as a change.
const SETTLE: Duration = Duration::from_millis(1500);

/// How far a knob moves before the preset counts as changed.
const MOVED: f64 = 0.002;

/// Whether `now` differs from `before` by more than [`MOVED`] anywhere.
fn moved(before: &[f64], now: &[f64]) -> bool {
    before.len() != now.len() || before.iter().zip(now).any(|(a, b)| (a - b).abs() > MOVED)
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// The presets found, as last listed.
pub fn all() -> Vec<Preset> {
    STATE.with_borrow(|s| s.presets.clone())
}

/// Lists the presets again from the folder.
fn rescan() {
    let mut presets = root().map(|r| list_in(&r)).unwrap_or_default();
    presets.extend(STATE.with_borrow(|s| plugins_own(&s.plugins, &s.listed, &s.arturia, &s.nks)));
    sort(&mut presets);
    STATE.with_borrow_mut(|s| s.presets = presets);
}

/// The instrument plugins the Instrument input lists, in its order; their
/// own presets are listed again, and CLAP plugins asked for theirs.
pub fn set_plugins(app: &AppWindow, plugins: Vec<Instrument>) {
    ask_plugins(app, &plugins);
    read_arturia(app, &plugins);
    read_nks(app, &plugins);
    STATE.with_borrow_mut(|s| s.plugins = plugins);
    rescan();
}

struct Ctx {
    engine: Rc<AudioEngine>,
    registry: std::sync::Arc<ControlRegistry>,
}

impl Ctx {
    fn value(&self, group: &str, key: &str) -> f64 {
        self.registry.get(group, key).map_or(0.0, |c| c.get())
    }

    fn set(&self, group: &str, key: &str, v: f64) {
        if let Some(c) = self.registry.get(group, key) {
            c.set(v);
        }
    }

    /// The instrument slot deck `deck` shows, if any.
    fn slot(&self, deck: usize) -> Option<usize> {
        crate::instrument_slot(self.value(&format!("[Channel{}]", deck + 1), "live_input"))
    }

    /// Deck `deck` plays a Session track on its own.
    fn is_session(&self, deck: usize) -> bool {
        self.value(&format!("[Channel{}]", deck + 1), "live_input")
            .round() as usize
            == opendj_engine::inputs::SESSION_TRACK_LIVE
    }

    /// Where in the Instrument input's list the plug-in instrument of the
    /// Session track deck `deck` plays sits: by its key, else its name.
    fn session_plugin(&self, deck: usize) -> Option<usize> {
        if !self.is_session(deck) {
            return None;
        }
        let (_, _, p) = crate::session::deck_plugin(deck)?;
        use opendj_studio_engine::clip::PluginFormat;
        let key = match &p.format {
            PluginFormat::Clap { file, id } => {
                Some(format!("clap:{}#{id}", file.to_string_lossy()))
            }
            PluginFormat::Vst3File { file, id } => {
                Some(format!("vst3:{}#{id}", file.to_string_lossy()))
            }
            PluginFormat::Au(codes) => Some(format!("au:{codes}")),
            _ => None,
        };
        STATE.with_borrow(|s| {
            key.as_ref()
                .and_then(|k| s.plugins.iter().position(|x| &x.key == k))
                .or_else(|| {
                    s.plugins
                        .iter()
                        .position(|x| x.plugin_name == p.name || x.name == p.name)
                })
        })
    }

    /// The first instrument slot holding nothing (no plugin, hardware synth
    /// or guitar) that no deck shows.
    fn free_slot(&self) -> Option<usize> {
        (0..crate::instrument_slots::SLOTS).find(|&n| {
            let g = slot_group(n);
            self.value(&g, "instrument") == 0.0
                && self.value(&g, "hardware") == 0.0
                && self.value(&g, "guitar") == 0.0
                && !(0..opendj_engine::NUM_DECKS).any(|d| self.slot(d) == Some(n))
        })
    }

    /// The slot an instrument loaded on deck `deck` takes: the deck's own,
    /// else the first free one.
    fn slot_for(&self, deck: usize) -> Result<usize, String> {
        self.slot(deck)
            .or_else(|| self.free_slot())
            .ok_or_else(|| "all four instrument slots are busy: eject one first".into())
    }

    fn playing(&self, deck: usize) -> Playing {
        if self.is_session(deck) {
            return self
                .session_plugin(deck)
                .map_or(Playing::Nothing, Playing::Plugin);
        }
        if self.value(&groove_group(deck), "enabled") > 0.0 {
            Playing::Groove
        } else if let Some(n) = self.slot(deck) {
            match self.value(&slot_group(n), "instrument").round() as usize {
                0 => Playing::Nothing,
                i => Playing::Plugin(i - 1),
            }
        } else {
            Playing::Nothing
        }
    }

    /// The instrument key and name of what deck `deck` plays.
    fn instrument(&self, deck: usize) -> Option<(String, String)> {
        match self.playing(deck) {
            Playing::Groove => Some((GROOVE.into(), "Groove Box".into())),
            Playing::Plugin(i) => {
                STATE.with_borrow(|s| s.plugins.get(i).map(|p| (p.key.clone(), p.name.clone())))
            }
            Playing::Nothing => None,
        }
    }

    /// The preset deck `deck` plays, if it still matches what it plays.
    fn current(&self, deck: usize) -> Option<Preset> {
        let (key, _) = self.instrument(deck)?;
        STATE.with_borrow(|s| {
            let path = if self.is_session(deck) {
                s.session.get(deck).cloned().flatten()
            } else if key == GROOVE {
                s.groove.get(deck).cloned().flatten()
            } else {
                s.instrument.get(self.slot(deck)?).cloned().flatten()
            }?;
            s.presets
                .iter()
                .find(|p| p.path == path && p.instrument == key)
                .cloned()
        })
    }

    /// The knob values, 0 to 1, of the instrument deck `deck` shows, as
    /// many as it has.
    fn knob_values(&self, deck: usize) -> Vec<f64> {
        let g = if self.is_session(deck) {
            opendj_engine::inputs::session_face_group(deck)
        } else if let Some(g) = self.slot(deck).map(slot_group) {
            g
        } else {
            return Vec::new();
        };
        let count = (self.value(&g, "num_parameters").max(0.0) as usize)
            .min(opendj_engine::inputs::INSTRUMENT_PARAMETERS);
        (1..=count)
            .map(|k| self.value(&g, &format!("parameter{k}")))
            .collect()
    }

    fn set_current(&self, deck: usize, key: &str, path: Option<PathBuf>) {
        STATE.with_borrow_mut(|s| {
            // Loaded or saved: the sound is the preset again.
            if let Some(b) = s.baselines.get_mut(deck) {
                *b = None;
            }
            if self.is_session(deck) {
                if s.session.len() <= deck {
                    s.session.resize(deck + 1, None);
                }
                s.session[deck] = path;
            } else if key == GROOVE {
                if s.groove.len() <= deck {
                    s.groove.resize(deck + 1, None);
                }
                s.groove[deck] = path;
            } else if let Some(n) = self.slot(deck) {
                if s.instrument.len() <= n {
                    s.instrument.resize(n + 1, None);
                }
                s.instrument[n] = path;
            }
        });
    }

    /// Plays `preset` on deck `deck`: a Groove Box takes its controls; a
    /// plugin its sound, in the deck's instrument slot (else the first free
    /// one), which the deck then plays.
    fn load(&self, deck: usize, preset: &Preset) -> Result<(), String> {
        // A Session track's plug-in takes the sound where it runs.
        if self.is_session(deck) {
            let index = self.plugin_index(preset)?;
            if self.session_plugin(deck) != Some(index) {
                return Err(format!(
                    "the deck's Session track plays another instrument: drop {} on it first",
                    preset.instrument_name
                ));
            }
            if preset.from_plugin && !preset.reference.is_empty() {
                crate::session::load_deck_sound(deck, &[], Some(&preset.reference))?;
            } else {
                let sound = if preset.from_plugin {
                    file_state(preset)?
                } else {
                    plugin_state(&read(&preset.path)?)?
                };
                crate::session::load_deck_sound(deck, &sound, None)?;
            }
            self.set_current(deck, &preset.instrument, Some(preset.path.clone()));
            return Ok(());
        }
        if preset.from_plugin {
            let index = self.plugin_index(preset)?;
            let n = self.slot_for(deck)?;
            // Handed over without waiting: the plugin host may be busy
            // starting a plugin for seconds, and the UI must not freeze.
            let change = if preset.reference.is_empty() {
                SoundChange::Load(preset.instrument.clone(), file_state(preset)?)
            } else {
                SoundChange::Preset(preset.instrument.clone(), preset.reference.clone())
            };
            self.engine.tell_instrument(n, vec![change], "Preset");
            self.set(&slot_group(n), "instrument", (index + 1) as f64);
            self.set(
                &format!("[Channel{}]", deck + 1),
                "live_input",
                slot_live(n),
            );
            self.set_current(deck, &preset.instrument, Some(preset.path.clone()));
            return Ok(());
        }
        let body = read(&preset.path)?;
        if preset.instrument == GROOVE {
            let g = groove_group(deck);
            let mut values = body["controls"]
                .as_object()
                .cloned()
                .ok_or("the preset holds no groove")?;
            groove_box::upgrade(&mut values);
            for key in groove_box::kept_keys() {
                if GROOVE_SKIPPED.contains(&key.as_str()) {
                    continue;
                }
                if let Some(v) = values.get(&key).and_then(Value::as_f64) {
                    self.set(&g, &key, v);
                }
            }
            self.set(&g, "enabled", 1.0);
        } else {
            let index = self.plugin_index(preset)?;
            let n = self.slot_for(deck)?;
            let g = slot_group(n);
            // Its knob picks first, so a restart to take them starts from
            // the sound below. A preset from before picks leaves them be.
            // Handed over in this order without waiting (see above).
            let mut changes = Vec::new();
            if let Some(picks) = knob_picks(&body) {
                changes.push(SoundChange::Picks(preset.instrument.clone(), picks));
            }
            changes.push(SoundChange::Load(
                preset.instrument.clone(),
                plugin_state(&body)?,
            ));
            self.engine.tell_instrument(n, changes, "Preset");
            // Its patterns; a preset saved before the sequencer leaves them be.
            for (k, v) in sequencer_values(&body) {
                self.set(&g, &k, v);
            }
            self.set(&g, "instrument", (index + 1) as f64);
            self.set(
                &format!("[Channel{}]", deck + 1),
                "live_input",
                slot_live(n),
            );
        }
        self.set_current(deck, &preset.instrument, Some(preset.path.clone()));
        Ok(())
    }

    /// The place in the Instrument input's list of `preset`'s plugin.
    fn plugin_index(&self, preset: &Preset) -> Result<usize, String> {
        STATE
            .with_borrow(|s| s.plugins.iter().position(|p| p.key == preset.instrument))
            .ok_or_else(|| {
                format!(
                    "{} isn't ticked in Settings › Instruments & plugins, so its preset can't play",
                    preset.instrument_name
                )
            })
    }

    /// A new preset of what deck `deck` plays now, named `name`.
    fn save_new(&self, deck: usize, name: &str) -> Result<PathBuf, String> {
        let (key, instrument_name) = self.instrument(deck).ok_or("nothing to save")?;
        let mut body = body(&key, &instrument_name);
        self.fill(deck, &key, &mut body)?;
        let root = root().ok_or("no folder for presets")?;
        let path = write_new(&root, body, name)?;
        self.set_current(deck, &key, Some(path.clone()));
        Ok(path)
    }

    /// Saves what deck `deck` plays over its preset.
    /// The plugin's own presets stay as they are: a copy is kept as the
    /// user's, under the same name.
    fn save_over(&self, deck: usize) -> Result<(), String> {
        let preset = self.current(deck).ok_or("no preset to save over")?;
        if preset.from_plugin {
            return self.save_new(deck, &preset.name).map(|_| ());
        }
        let mut body = read(&preset.path)?;
        self.fill(deck, &preset.instrument, &mut body)?;
        write(&preset.path, &body)?;
        // The sound is the preset again: no asterisk.
        self.set_current(deck, &preset.instrument, Some(preset.path));
        Ok(())
    }

    /// Puts what deck `deck` plays now into a preset's body.
    fn fill(&self, deck: usize, key: &str, body: &mut Map<String, Value>) -> Result<(), String> {
        if key == GROOVE {
            let g = groove_group(deck);
            let mut controls = Map::new();
            for k in groove_box::kept_keys() {
                if !GROOVE_SKIPPED.contains(&k.as_str()) {
                    controls.insert(k.clone(), json!(self.value(&g, &k)));
                }
            }
            controls.insert("layout".into(), json!(groove_box::LAYOUT));
            body.insert("controls".into(), Value::Object(controls));
        } else if self.is_session(deck) {
            let data = crate::session::save_deck_sound(deck)?;
            body.insert(
                "state".into(),
                json!(base64::engine::general_purpose::STANDARD.encode(data)),
            );
        } else {
            let n = self.slot(deck).ok_or("no instrument on the deck")?;
            let (playing, data) = self.engine.instrument_sound(n)?;
            if playing != key {
                return Err("the instrument changed while saving".into());
            }
            body.insert(
                "state".into(),
                json!(base64::engine::general_purpose::STANDARD.encode(data)),
            );
            body.insert("knobs".into(), json!(self.engine.instrument_picks(n)));
            // The step sequencer's patterns travel with the sound.
            let pattern: Map<String, Value> = opendj_engine::seq::pattern_keys()
                .into_iter()
                .map(|k| {
                    let v = self.value(&slot_group(n), &k);
                    (k, json!(v))
                })
                .collect();
            body.insert("sequencer".into(), Value::Object(pattern));
        }
        Ok(())
    }

    /// Steps deck `deck` to the next (`by` 1) or previous (-1) preset of
    /// what it plays, in name order, round the ends.
    fn step(&self, deck: usize, by: i32) -> Result<(), String> {
        let (key, name) = self.instrument(deck).ok_or("nothing to step through")?;
        let mine: Vec<Preset> = all().into_iter().filter(|p| p.instrument == key).collect();
        if mine.is_empty() {
            return Err(format!("{name} has no presets yet: SAVE makes one"));
        }
        // Within the picker's group, while it has any of these.
        let group = STATE.with_borrow(|s| s.picker_group.clone());
        let starred = crate::instruments::starred_presets();
        let grouped: Vec<Preset> = mine
            .iter()
            .filter(|p| in_group(p, &group, &starred))
            .cloned()
            .collect();
        let mine = if grouped.is_empty() { mine } else { grouped };
        let n = mine.len() as i32;
        let next = match self
            .current(deck)
            .and_then(|c| mine.iter().position(|p| *p == c))
        {
            Some(i) => (i as i32 + by).rem_euclid(n),
            None if by > 0 => 0,
            None => n - 1,
        };
        self.load(deck, &mine[next as usize])
    }
}

/// The picker's groups before the sound types.
const ALL: &str = "";
const STARRED: &str = "Starred";
const MINE: &str = "Mine";

/// Whether `p` is in the picker's group `group`: every preset for
/// [`ALL`], the starred ones (`starred` holds their paths), the user's, or
/// those with a sound type.
fn in_group(p: &Preset, group: &str, starred: &HashSet<PathBuf>) -> bool {
    match group {
        ALL => true,
        STARRED => starred.contains(&p.path),
        MINE => !p.from_plugin,
        t => p.tags.iter().any(|x| x == t),
    }
}

/// The picker's groups for presets `of`, with how many each holds: All,
/// Starred and Mine, then the sound types any of them has.
fn groups(of: &[Preset], starred: &HashSet<PathBuf>) -> Vec<(String, usize)> {
    [ALL, STARRED, MINE]
        .into_iter()
        .chain(TYPES)
        .map(|g| {
            let n = of.iter().filter(|p| in_group(p, g, starred)).count();
            (g.to_string(), n)
        })
        .filter(|(g, n)| g.is_empty() || *n > 0)
        .collect()
}

/// Fills the preset picker for its deck's instrument: its groups, and the
/// presets in the picked one (or, while searching, every one matching).
fn show_picker(app: &AppWindow) {
    let Some(ctx) = ctx() else {
        return;
    };
    let (deck, mut group, search) = STATE.with_borrow(|s| {
        (
            s.picker_deck,
            s.picker_group.clone(),
            s.picker_search.clone(),
        )
    });
    let key = ctx.instrument(deck).map(|(k, _)| k).unwrap_or_default();
    let found = all();
    let mine: Vec<(usize, &Preset)> = found
        .iter()
        .enumerate()
        .filter(|(_, p)| p.instrument == key)
        .collect();
    let starred = crate::instruments::starred_presets();
    let list: Vec<Preset> = mine.iter().map(|(_, p)| (*p).clone()).collect();
    let groups = groups(&list, &starred);
    if !groups.iter().any(|(g, _)| *g == group) {
        group = ALL.to_string();
        STATE.with_borrow_mut(|s| s.picker_group = group.clone());
    }
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    let items: Vec<PresetItem> = mine
        .iter()
        .filter(|(_, p)| {
            if words.is_empty() {
                in_group(p, &group, &starred)
            } else {
                let name = p.name.to_lowercase();
                words.iter().all(|w| name.contains(w.as_str()))
            }
        })
        .map(|(i, p)| PresetItem {
            name: p.name.as_str().into(),
            index: *i as i32,
        })
        .collect();
    let current = ctx
        .current(deck)
        .and_then(|c| found.iter().position(|p| *p == c))
        .map_or(-1, |i| i as i32);
    let labels: Vec<SharedString> = groups
        .iter()
        .map(|(g, n)| {
            let name = if g.is_empty() { "All" } else { g.as_str() };
            format!("{name}  {n}").into()
        })
        .collect();
    let ui = app.global::<PresetUi>();
    ui.set_picker_groups(ModelRc::new(VecModel::from(labels)));
    ui.set_picker_group(groups.iter().position(|(g, _)| *g == group).unwrap_or(0) as i32);
    ui.set_picker_list(ModelRc::new(VecModel::from(items)));
    ui.set_picker_search(search.as_str().into());
    ui.set_picker_current(current);
    // The group's key by row, to pick one by its row.
    STATE.with_borrow_mut(|s| s.picker_groups = groups.into_iter().map(|(g, _)| g).collect());
}

/// How wide a line of the tagger's chips may run: its width less padding
/// and scroll bar.
const TAGGER_LINE: f32 = 276.0;

/// The tagger's groups, each broken into lines of chips that fit it (11 px
/// text, 8 px each side, 4 px apart; an estimate that breaks early).
fn tag_groups() -> Vec<TagGroup> {
    let mut index = 0;
    TAG_GROUPS
        .iter()
        .map(|(name, tags)| {
            let mut lines: Vec<Vec<i32>> = Vec::new();
            let mut width = TAGGER_LINE;
            for tag in tags.iter() {
                let w = tag.chars().count() as f32 * 6.2 + 20.0;
                if width + w > TAGGER_LINE {
                    lines.push(Vec::new());
                    width = 0.0;
                }
                width += w;
                if let Some(line) = lines.last_mut() {
                    line.push(index);
                }
                index += 1;
            }
            TagGroup {
                name: (*name).into(),
                lines: ModelRc::new(VecModel::from(
                    lines
                        .into_iter()
                        .map(|tags| TagLine {
                            tags: ModelRc::new(VecModel::from(tags)),
                        })
                        .collect::<Vec<_>>(),
                )),
            }
        })
        .collect()
}

thread_local! {
    static CTX: RefCell<Option<Rc<Ctx>>> = const { RefCell::new(None) };
}

fn ctx() -> Option<Rc<Ctx>> {
    CTX.with_borrow(|c| c.clone())
}

pub fn install(
    app: &AppWindow,
    engine: Rc<AudioEngine>,
    registry: std::sync::Arc<ControlRegistry>,
) {
    CTX.with_borrow_mut(|c| *c = Some(Rc::new(Ctx { engine, registry })));
    STATE.with_borrow_mut(|s| s.listed = read_listed());
    rescan();
    let ui = app.global::<PresetUi>();
    let names: Vec<SharedString> = tags().map(SharedString::from).collect();
    ui.set_tag_names(ModelRc::new(VecModel::from(names)));
    ui.set_tag_groups(ModelRc::new(VecModel::from(tag_groups())));
    let weak = app.as_weak();
    let act = move |what: &dyn Fn(&Ctx) -> Result<(), String>| {
        let Some(ctx) = ctx() else {
            return;
        };
        if let Err(e) = what(&ctx) {
            ctx.engine.alert(format!("Preset: {e}."));
        }
        rescan();
        if let Some(app) = weak.upgrade() {
            show_list(&app);
            show(&app);
            show_picker(&app);
            crate::instruments::presets_changed(&app);
        }
    };
    let a = act.clone();
    ui.on_step(move |deck, by| {
        a(&|c| {
            focus_presets(c);
            c.step(deck as usize, by)
        })
    });
    let a = act.clone();
    ui.on_save(move |deck| a(&|c| c.save_over(deck as usize)));
    let a = act.clone();
    ui.on_save_as(move |deck, name| a(&|c| c.save_new(deck as usize, &name).map(|_| ())));
    let a = act.clone();
    ui.on_rename(move |deck, name| {
        a(&|c| {
            let preset = c.current(deck as usize).ok_or("no preset to rename")?;
            if preset.from_plugin {
                return Err(format!(
                    "{} is {}'s own preset: SAVE keeps a copy you can rename",
                    preset.name, preset.instrument_name
                ));
            }
            let path = rename_file(&preset.path, &name)?;
            c.set_current(deck as usize, &preset.instrument, Some(path));
            Ok(())
        })
    });
    let a = act.clone();
    ui.on_toggle_tag(move |deck, tag| {
        a(&|c| {
            let preset = c
                .current(deck as usize)
                .ok_or("save a preset first, then tag it")?;
            if preset.from_plugin {
                return Err(format!(
                    "{} is {}'s own preset: SAVE keeps a copy you can tag",
                    preset.name, preset.instrument_name
                ));
            }
            let tag = tags().nth(tag as usize).ok_or("no such tag")?;
            toggle_tag(&preset.path, tag)
        })
    });
    let weak = app.as_weak();
    ui.on_picker_open(move |deck| {
        if let Some(ctx) = ctx() {
            focus_presets(&ctx);
        }
        STATE.with_borrow_mut(|s| {
            s.picker_deck = deck.max(0) as usize;
            s.picker_search.clear();
        });
        if let Some(app) = weak.upgrade() {
            show_picker(&app);
        }
    });
    let weak = app.as_weak();
    ui.on_picker_set_group(move |row| {
        STATE.with_borrow_mut(|s| {
            if let Some(g) = s.picker_groups.get(row.max(0) as usize).cloned() {
                s.picker_group = g;
            }
            s.picker_search.clear();
        });
        if let Some(app) = weak.upgrade() {
            show_picker(&app);
        }
    });
    let weak = app.as_weak();
    ui.on_picker_set_search(move |text| {
        STATE.with_borrow_mut(|s| s.picker_search = text.to_string());
        if let Some(app) = weak.upgrade() {
            show_picker(&app);
        }
    });
    // Lighter than `act`: arrowing through a long list loads at each step,
    // so only the deck's preset bar shows again, not the whole list.
    let weak = app.as_weak();
    ui.on_audition(move |index| {
        let Some(c) = ctx() else {
            return;
        };
        let Some(preset) = STATE.with_borrow(|s| s.presets.get(index as usize).cloned()) else {
            return;
        };
        let Some(deck) = audition_deck(&c, &preset) else {
            return;
        };
        if let Err(e) = c.load(deck, &preset) {
            c.engine.alert(format!("Preset: {e}."));
        }
        if let Some(app) = weak.upgrade() {
            show(&app);
        }
    });
    let a = act;
    ui.on_load(move |deck, index| {
        a(&|c| {
            let preset = all().get(index as usize).cloned().ok_or("it's gone")?;
            c.load(deck as usize, &preset)
        })
    });
    show_list(app);
    show(app);
}

/// The deck a preset selected in the Jam list loads on straight away:
/// one already playing its instrument and not already on it. Another
/// instrument takes a double-click or a drag.
fn audition_deck(ctx: &Ctx, preset: &Preset) -> Option<usize> {
    (0..opendj_engine::NUM_DECKS).find(|&d| {
        ctx.instrument(d)
            .is_some_and(|(key, _)| key == preset.instrument)
            && ctx.current(d).is_none_or(|p| p.path != preset.path)
    })
}

/// The first deck playing an instrument, if one does.
fn instrument_deck(ctx: &Ctx) -> Option<usize> {
    (0..opendj_engine::NUM_DECKS).find(|&d| ctx.slot(d).is_some())
}

/// The deck showing instrument slot `n`, if one does.
fn slot_deck(ctx: &Ctx, n: usize) -> Option<usize> {
    (0..opendj_engine::NUM_DECKS).find(|&d| ctx.slot(d) == Some(n))
}

/// Where an instrument picked on a controller for slot `n` plays: the deck
/// showing that slot, else the first deck with nothing loaded and not
/// playing.
fn deck_for_instrument(ctx: &Ctx, n: usize) -> Option<usize> {
    slot_deck(ctx, n).or_else(|| {
        (0..opendj_engine::NUM_DECKS).find(|d| {
            let g = format!("[Channel{}]", d + 1);
            ctx.value(&g, "track_loaded") == 0.0
                && ctx.value(&g, "play") == 0.0
                && ctx.value(&groove_group(*d), "enabled") == 0.0
                && ctx.value(&g, "live_input") == 0.0
        })
    })
}

/// The presets of what `deck` plays in the picker's group (all of them
/// when the group has none), as `(index in all(), preset)`: the order the
/// controller's ‹ › and knob go through.
fn group_presets(ctx: &Ctx, deck: usize) -> Vec<(usize, Preset)> {
    let Some((key, _)) = ctx.instrument(deck) else {
        return Vec::new();
    };
    let mine: Vec<(usize, Preset)> = all()
        .into_iter()
        .enumerate()
        .filter(|(_, p)| p.instrument == key)
        .collect();
    let group = STATE.with_borrow(|s| s.picker_group.clone());
    let starred = crate::instruments::starred_presets();
    let grouped: Vec<(usize, Preset)> = mine
        .iter()
        .filter(|(_, p)| in_group(p, &group, &starred))
        .cloned()
        .collect();
    if grouped.is_empty() {
        mine
    } else {
        grouped
    }
}

/// One browse target's actions, read and set back to 0.
#[derive(Default, Debug, PartialEq)]
struct BrowseInput {
    moves: i64,
    steps: i64,
    columns: i64,
    enter: bool,
    back: bool,
    load: bool,
}

impl BrowseInput {
    fn take(ctx: &Ctx, group: &str) -> Self {
        let take = |key: &str| {
            let v = ctx.value(group, key).round();
            if v != 0.0 {
                ctx.set(group, key, 0.0);
            }
            v as i64
        };
        Self {
            moves: take("move") + take("move_down") - take("move_up"),
            steps: take("step") + take("step_next") - take("step_prev"),
            columns: take("column") + take("column_next") - take("column_prev"),
            enter: take("enter") > 0,
            back: take("back") > 0,
            load: take("load") > 0 || (1..=4).any(|d| take(&format!("load_deck{d}")) > 0),
        }
    }

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Acts on browse actions for the instrument deck's presets: `step` (the
/// ‹ › buttons) loads the next or previous preset at once; turning
/// (`move`) walks a cursor through the group's presets, showing names
/// only, until `enter` or `load` loads the one it is on; `back` and the
/// columns go between the groups and the presets. Returns whether
/// anything changed.
fn browse(ctx: &Ctx, app: &AppWindow, input: &BrowseInput) -> Result<bool, String> {
    if input.is_empty() {
        return Ok(false);
    }
    // A hardware synth steps its own presets, which load as they go.
    if ctx.value(INSTRUMENT, "hardware") > 0.5 {
        let by = input.steps + input.moves;
        if by != 0 {
            app.global::<crate::HardwareUi>()
                .invoke_step_preset(by.signum() as i32);
        }
        return Ok(false);
    }
    let deck = instrument_deck(ctx).ok_or("no deck plays an instrument")?;
    if input.steps != 0 {
        STATE.with_borrow_mut(|s| s.cursor = None);
        for _ in 0..input.steps.unsigned_abs() {
            ctx.step(deck, input.steps.signum() as i32)?;
        }
        return Ok(true);
    }
    let mut cursor = STATE
        .with_borrow(|s| s.cursor.clone())
        .filter(|c| c.deck == deck)
        .unwrap_or(Cursor {
            deck,
            on_groups: false,
            preset: None,
            since: Instant::now(),
        });
    cursor.since = Instant::now();
    if input.back || input.columns < 0 {
        cursor.on_groups = true;
    } else if input.columns > 0 {
        cursor.on_groups = false;
    } else if (input.enter || input.load) && cursor.on_groups {
        // A press on a group opens it, as clicking it does.
        cursor.on_groups = false;
        cursor.preset = None;
    } else if input.enter || input.load {
        let list = group_presets(ctx, deck);
        let preset = cursor
            .preset
            .and_then(|i| list.iter().find(|(j, _)| *j == i))
            .map(|(_, p)| p.clone());
        STATE.with_borrow_mut(|s| s.cursor = None);
        return match preset {
            Some(p) => ctx.load(deck, &p).map(|_| true),
            None => Ok(true),
        };
    }
    if input.moves != 0 {
        if cursor.on_groups {
            STATE.with_borrow_mut(|s| {
                let at = s
                    .picker_groups
                    .iter()
                    .position(|g| *g == s.picker_group)
                    .unwrap_or(0) as i64;
                let last = s.picker_groups.len() as i64 - 1;
                if last >= 0 {
                    let row = (at + input.moves).clamp(0, last) as usize;
                    s.picker_group = s.picker_groups[row].clone();
                }
            });
            cursor.preset = None;
        } else {
            let list = group_presets(ctx, deck);
            if !list.is_empty() {
                let n = list.len() as i64;
                let from = cursor
                    .preset
                    .and_then(|i| list.iter().position(|(j, _)| *j == i))
                    .or_else(|| {
                        let current = ctx.current(deck)?;
                        list.iter().position(|(_, p)| *p == current)
                    });
                let at = match from {
                    Some(i) => (i as i64 + input.moves).rem_euclid(n),
                    None if input.moves > 0 => input.moves - 1,
                    None => n + input.moves,
                }
                .clamp(0, n - 1);
                cursor.preset = Some(list[at as usize].0);
            }
        }
    }
    STATE.with_borrow_mut(|s| s.cursor = Some(cursor));
    Ok(true)
}

/// Set on `[BrowseFocus]` while the preset picker has the focus, so
/// controllers following the focus browse presets (the browser clears it
/// when the DJ goes back to the library).
pub const FOCUS_ON_PRESETS: &str = "presets";

/// Gives the focus to the presets, for controllers following it.
fn focus_presets(ctx: &Ctx) {
    use opendj_controllers::browse::Target;
    ctx.registry
        .free(Target::Focus.group(), FOCUS_ON_PRESETS)
        .set(1.0);
}

/// Shows a controller's preset cursor in the deck's preset box and the
/// picker.
fn show_cursor(app: &AppWindow) {
    let ui = app.global::<PresetUi>();
    let (deck, on_groups, preset) = STATE.with_borrow(|s| match &s.cursor {
        Some(c) => (
            c.deck as i32,
            c.on_groups,
            c.preset.map_or(-1, |i| i as i32),
        ),
        None => (-1, false, -1),
    });
    let text = cursor_text().map(|(_, t)| t).unwrap_or_default();
    ui.set_cursor_deck(deck);
    ui.set_cursor_name(text.into());
    ui.set_cursor_on_groups(on_groups);
    ui.set_picker_cursor(if on_groups { -1 } else { preset });
}

/// What a controller's preset cursor is on, for screens and the deck's
/// preset box: a group's name in the groups column, else a preset's.
fn cursor_text() -> Option<(usize, String)> {
    STATE.with_borrow(|s| {
        let c = s.cursor.as_ref()?;
        let text = if c.on_groups {
            let g = s.picker_group.as_str();
            if g.is_empty() { "All" } else { g }.to_string()
        } else {
            s.presets.get(c.preset?)?.name.clone()
        };
        Some((c.deck, text))
    })
}

/// Lets controllers with a keyboard (see `crates/controllers/src/texts.rs`)
/// step through and load presets and instruments, and gives their screens
/// the names: each instrument slot's `[InstrumentN],preset_next`,
/// `preset_prev`, `preset_load` and `instrument_load` are acted on and set
/// back to 0. (A controller's mapping names `[Instrument1]`; it reaches the
/// instrument it plays.)
pub fn follow_controllers(app: &AppWindow) -> slint::Timer {
    let timer = slint::Timer::default();
    let weak = app.as_weak();
    let mut shown: Vec<Vec<(String, String)>> = vec![Vec::new(); crate::instrument_slots::SLOTS];
    let mut tick = 0u32;
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(50),
        move || {
            let Some(ctx) = ctx() else {
                return;
            };
            let mut acted = false;
            for n in 0..crate::instrument_slots::SLOTS {
                acted |= act_for_slot(&ctx, &weak, n);
            }
            // Controllers browsing presets: those set to them, and those
            // following the focus while the preset picker has it.
            {
                use opendj_controllers::browse::Target;
                let mut input = BrowseInput::take(&ctx, Target::Instrument.group());
                if ctx.value(Target::Focus.group(), FOCUS_ON_PRESETS) > 0.5 {
                    let focus = BrowseInput::take(&ctx, Target::Focus.group());
                    input.moves += focus.moves;
                    input.steps += focus.steps;
                    input.columns += focus.columns;
                    input.enter |= focus.enter;
                    input.back |= focus.back;
                    input.load |= focus.load;
                }
                if let Some(app) = weak.upgrade() {
                    match browse(&ctx, &app, &input) {
                        Ok(changed) => acted |= changed,
                        Err(e) => ctx.engine.alert(format!("Preset: {e}.")),
                    }
                }
                let idle = STATE.with_borrow(|s| {
                    s.cursor
                        .as_ref()
                        .is_some_and(|c| c.since.elapsed() > CURSOR_IDLE)
                });
                if idle {
                    STATE.with_borrow_mut(|s| s.cursor = None);
                    acted = true;
                }
            }
            if acted {
                if let Some(app) = weak.upgrade() {
                    show(&app);
                    show_picker(&app);
                    show_cursor(&app);
                    crate::instruments::presets_changed(&app);
                }
            }
            // The names, a few times a second.
            tick = tick.wrapping_add(1);
            if !acted && !tick.is_multiple_of(5) {
                return;
            }
            for (n, shown) in shown.iter_mut().enumerate() {
                show_slot_texts(&ctx, &weak, n, shown);
            }
        },
    );
    timer
}

/// Acts on what controllers asked of instrument slot `n`: the next or
/// previous preset, a preset or an instrument by number. Returns whether
/// anything changed.
fn act_for_slot(ctx: &Ctx, weak: &slint::Weak<AppWindow>, n: usize) -> bool {
    let g = slot_group(n);
    let take = |key: &str| {
        let v = ctx.value(&g, key).round();
        if v != 0.0 {
            ctx.set(&g, key, 0.0);
        }
        v as i64
    };
    let (next, prev) = (take("preset_next"), take("preset_prev"));
    let (load, instrument) = (take("preset_load"), take("instrument_load"));
    let mut acted = false;
    // A hardware synth steps its own presets.
    let hardware = ctx.value(&g, "hardware") > 0.5;
    let result = if hardware && (next > 0 || prev > 0) {
        if let Some(app) = weak.upgrade() {
            app.global::<crate::HardwareUi>()
                .invoke_step_preset(if next > 0 { 1 } else { -1 });
        }
        Ok(())
    } else if next > 0 || prev > 0 {
        acted = true;
        slot_deck(ctx, n)
            .ok_or_else(|| "no deck plays the instrument".to_string())
            .and_then(|d| ctx.step(d, if next > 0 { 1 } else { -1 }))
    } else if load > 0 {
        acted = true;
        let presets = slot_presets(ctx, n);
        match (slot_deck(ctx, n), presets.get(load as usize - 1)) {
            (Some(d), Some(p)) => ctx.load(d, p),
            _ => Err("that preset is gone".into()),
        }
    } else if instrument > 0 {
        acted = true;
        let count = STATE.with_borrow(|s| s.plugins.len()) as i64;
        match deck_for_instrument(ctx, n) {
            _ if instrument > count => Err("that instrument is gone".into()),
            Some(d) => {
                ctx.set(&g, "instrument", instrument as f64);
                ctx.set(&format!("[Channel{}]", d + 1), "live_input", slot_live(n));
                Ok(())
            }
            None => Err("every deck is busy: free one for the instrument".into()),
        }
    } else {
        Ok(())
    };
    if let Err(e) = result {
        ctx.engine.alert(format!("Preset: {e}."));
    }
    acted
}

/// Instrument slot `n`'s presets, in the order PRESET ▲/▼ step through
/// them.
fn slot_presets(ctx: &Ctx, n: usize) -> Vec<Preset> {
    let Some((key, _)) = slot_deck(ctx, n).and_then(|d| ctx.instrument(d)) else {
        return Vec::new();
    };
    all().into_iter().filter(|p| p.instrument == key).collect()
}

/// Gives controllers' screens instrument slot `n`'s names (see
/// `crates/controllers/src/texts.rs`), when they changed from `shown`.
fn show_slot_texts(
    ctx: &Ctx,
    weak: &slint::Weak<AppWindow>,
    n: usize,
    shown: &mut Vec<(String, String)>,
) {
    use opendj_controllers::texts::set_text;
    let g = slot_group(n);
    let deck = slot_deck(ctx, n);
    let hardware = ctx.value(&g, "hardware") > 0.5;
    let hw = weak.upgrade().filter(|_| hardware).map(|app| {
        let ui = app.global::<crate::HardwareUi>();
        (ui.get_name().to_string(), ui.get_preset_name().to_string())
    });
    let name = match &hw {
        Some((n, _)) => n.clone(),
        None => deck
            .and_then(|d| ctx.instrument(d))
            .map(|(_, n)| n)
            .unwrap_or_default(),
    };
    let preset = match &hw {
        Some((_, p)) => p.clone(),
        None => deck
            .and_then(|d| ctx.current(d))
            .map(|p| p.name)
            .unwrap_or_default(),
    };
    let mut texts = vec![
        ("name".to_string(), name),
        ("preset".to_string(), preset.clone()),
        (
            "instruments".to_string(),
            STATE.with_borrow(|s| {
                s.plugins
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            }),
        ),
        (
            "presets".to_string(),
            slot_presets(ctx, n)
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        ),
    ];
    // The item under the cursor of controllers browsing presets (the
    // first instrument deck's).
    let browsed = instrument_deck(ctx).and_then(|d| ctx.slot(d)) == Some(n);
    let item = cursor_text()
        .filter(|_| browsed)
        .map(|(_, t)| t)
        .unwrap_or_else(|| preset.clone());
    texts.push(("item".into(), item));
    let params = ctx.engine.instrument_parameters(n);
    for k in 0..opendj_engine::inputs::INSTRUMENT_PARAMETERS {
        texts.push((
            format!("parameter{}_name", k + 1),
            params.get(k).cloned().unwrap_or_default(),
        ));
    }
    if texts != *shown {
        use opendj_controllers::browse::Target;
        for (key, text) in &texts {
            if key == "item" {
                if browsed {
                    set_text(Target::Instrument.group(), key, text);
                    if ctx.value(Target::Focus.group(), FOCUS_ON_PRESETS) > 0.5 {
                        set_text(Target::Focus.group(), key, text);
                    }
                }
            } else {
                set_text(&g, key, text);
            }
        }
        *shown = texts;
    }
}

/// Shows the Groove Box's presets in its menu.
fn show_list(app: &AppWindow) {
    let items: Vec<PresetItem> = all()
        .iter()
        .enumerate()
        .filter(|(_, p)| p.instrument == GROOVE)
        .map(|(i, p)| PresetItem {
            name: p.name.as_str().into(),
            index: i as i32,
        })
        .collect();
    app.global::<PresetUi>()
        .set_groove(ModelRc::new(VecModel::from(items)));
}

/// Shows each deck's preset name ("" for none). Cheap when nothing
/// changed: called often, as decks change what they play.
pub fn show(app: &AppWindow) {
    let Some(ctx) = ctx() else {
        return;
    };
    let current: Vec<Option<Preset>> = (0..opendj_engine::NUM_DECKS)
        .map(|d| ctx.current(d))
        .collect();
    let names: Vec<String> = current
        .iter()
        .map(|p| p.as_ref().map(|p| p.name.clone()).unwrap_or_default())
        .collect();
    // Each deck's preset's tags, a flag per tag, deck after deck.
    let flags: Vec<bool> = current
        .iter()
        .flat_map(|p| {
            tags().map(move |t| p.as_ref().is_some_and(|p| p.tags.iter().any(|x| x == t)))
        })
        .collect();
    let own: Vec<bool> = current
        .iter()
        .map(|p| p.as_ref().is_some_and(|p| !p.from_plugin))
        .collect();
    let values: Vec<Vec<f64>> = (0..current.len()).map(|d| ctx.knob_values(d)).collect();
    let now = Instant::now();
    let edited: Vec<bool> = STATE.with_borrow_mut(|s| {
        s.baselines.resize_with(current.len(), || None);
        current
            .iter()
            .zip(s.baselines.iter_mut())
            .zip(&values)
            .map(|((p, base), values)| {
                // The Groove Box keeps no knob values here.
                let Some(p) = p.as_ref().filter(|p| p.instrument != GROOVE) else {
                    *base = None;
                    return false;
                };
                match base {
                    Some(b) if b.path == p.path && now.duration_since(b.since) >= SETTLE => {
                        moved(&b.values, values)
                    }
                    Some(b) if b.path == p.path => {
                        b.values = values.clone();
                        false
                    }
                    _ => {
                        *base = Some(Baseline {
                            path: p.path.clone(),
                            since: now,
                            values: values.clone(),
                        });
                        false
                    }
                }
            })
            .collect()
    });
    let changed = STATE.with_borrow_mut(|s| {
        let changed = s.shown != names
            || s.shown_tags != flags
            || s.shown_changed != edited
            || s.shown_own != own;
        s.shown = names.clone();
        s.shown_tags = flags.clone();
        s.shown_changed = edited.clone();
        s.shown_own = own.clone();
        changed
    });
    if changed {
        let names: Vec<SharedString> = names.iter().map(|n| n.as_str().into()).collect();
        let ui = app.global::<PresetUi>();
        ui.set_current(ModelRc::new(VecModel::from(names)));
        ui.set_deck_tags(ModelRc::new(VecModel::from(flags)));
        ui.set_changed(ModelRc::new(VecModel::from(edited)));
        ui.set_own(ModelRc::new(VecModel::from(own)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("opendj-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_presets_patterns_read_back_and_nothing_else() {
        let body = |v: Value| v.as_object().unwrap().clone();
        let b = body(
            json!({"sequencer": {"seq1_pitch_3": 4.0, "seq_rate": 2.0, "seq": 1.0, "volume": 0.0}}),
        );
        let mut got = sequencer_values(&b);
        got.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            got,
            [("seq1_pitch_3".into(), 4.0), ("seq_rate".into(), 2.0)]
        );
        assert!(sequencer_values(&body(json!({"state": ""}))).is_empty());
    }

    #[test]
    fn a_presets_knob_picks_read_back() {
        let body = |v: Value| v.as_object().unwrap().clone();
        assert_eq!(
            knob_picks(&body(json!({"knobs": [[0, 42], [3, 7]]}))),
            Some(vec![(0, 42), (3, 7)])
        );
        assert_eq!(knob_picks(&body(json!({"knobs": []}))), Some(vec![]));
        assert_eq!(knob_picks(&body(json!({"state": ""}))), None);
    }

    #[test]
    fn presets_are_written_listed_and_renamed() {
        let root = temp("presets");
        let mut b = body("clap:/x/Jun.clap:jun6", "Jun-6 V");
        b.insert(
            "state".into(),
            json!(base64::engine::general_purpose::STANDARD.encode(b"abc")),
        );
        let first = write_new(&root, b.clone(), "Ambient Ebow").unwrap();
        // The same name again gets a number.
        let second = write_new(&root, b, "Ambient Ebow").unwrap();
        assert_ne!(first, second);
        write_new(&root, body(GROOVE, "Groove Box"), "house: 4/4").unwrap();
        let names: Vec<(String, String)> = list_in(&root)
            .into_iter()
            .map(|p| (p.instrument_name, p.name))
            .collect();
        assert_eq!(
            names,
            [
                ("Groove Box".into(), "house: 4/4".into()),
                ("Jun-6 V".into(), "Ambient Ebow".into()),
                ("Jun-6 V".into(), "Ambient Ebow 2".into()),
            ]
        );
        assert_eq!(plugin_state(&read(&first).unwrap()).unwrap(), b"abc");
        // Renaming keeps the sound; a taken name is refused.
        assert!(rename_file(&second, "Ambient Ebow").is_err());
        let renamed = rename_file(&second, "Dark Strings").unwrap();
        assert!(!second.exists());
        assert_eq!(read(&renamed).unwrap()["name"], json!("Dark Strings"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_plugins_own_presets_follow_the_users_and_read_by_format() {
        let preset = |name: &str, from_plugin: bool| Preset {
            name: name.into(),
            instrument: "vst3:/x/Jun.vst3#ABC".into(),
            instrument_name: "Jun-6 V".into(),
            path: PathBuf::new(),
            tags: Vec::new(),
            from_plugin,
            ..Preset::default()
        };
        let mut list = vec![
            preset("Airy", true),
            preset("Zed", false),
            preset("Bass", true),
        ];
        sort(&mut list);
        let names: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Zed", "Airy", "Bass"]);
        assert_eq!(format_of("vst3:/x/Jun.vst3#ABC"), Some(("vst3", "ABC")));
        assert_eq!(format_of("au:aumu:jun6:Artu"), Some(("au", "")));
        assert_eq!(format_of("clap:/x/Jun.clap#jun6"), None);
        assert_eq!(
            listing_plugin("clap:/x/Jun 6.clap#com.x.jun6"),
            Some(Plugin::Clap {
                file: PathBuf::from("/x/Jun 6.clap"),
                id: "com.x.jun6".into()
            })
        );
        assert_eq!(
            listing_plugin("au:aumu:jun6:Artu"),
            Some(Plugin::Au {
                id: "aumu:jun6:Artu".into()
            })
        );
        assert_eq!(listing_plugin("vst3:/x/Jun.vst3#ABC"), None);
        // An AU preset file is the sound as it is.
        let root = temp("aupreset");
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("Warm.aupreset");
        std::fs::write(&path, b"<plist/>").unwrap();
        let au = Preset {
            instrument: "au:aumu:jun6:Artu".into(),
            path,
            ..preset("Warm", true)
        };
        assert_eq!(file_state(&au).unwrap(), b"<plist/>");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn keyboard_standard_presets_list_under_plugins_that_take_them() {
        let lady = crate::nks::Found {
            name: "Lady".into(),
            path: PathBuf::from("/nks/Lady.nksf"),
            product: "Lounge Lizard EP-4".into(),
            types: vec!["Electric Piano".into()],
            subtype: "Classic EP".into(),
            styles: vec!["Warm".into()],
            characters: vec!["Physical Model".into()],
            magic: u32::from_be_bytes(*b"LLZ4"),
            ..crate::nks::Found::default()
        };
        let massive = crate::nks::Found {
            name: "Init".into(),
            magic: u32::from_be_bytes(*b"Ni$H"),
            ..crate::nks::Found::default()
        };
        let plugin = |key: &str, name: &str| Instrument {
            key: key.into(),
            name: name.into(),
            plugin_name: name.into(),
            maker: String::new(),
        };
        let plugins = [
            plugin("au:aumu:LLZ4:AAS ", "Lounge Lizard EP-4"),
            plugin("au:aumu:Ni$H:-NI-", "Massive X"),
        ];
        let listed = plugins_own(&plugins, &HashMap::new(), &[], &[lady, massive]);
        assert_eq!(listed.len(), 1, "Massive X can't take its presets yet");
        let p = &listed[0];
        assert_eq!(
            (p.name.as_str(), p.instrument.as_str()),
            ("Lady", "au:aumu:LLZ4:AAS ")
        );
        assert_eq!(p.tags, ["Electric Piano", "Physical Model"]);
        assert_eq!(p.arturia_subtype, "Classic EP");
        assert_eq!(p.styles, ["Warm"]);
        assert!(p.from_plugin);
    }

    #[test]
    fn arturia_instruments_list_their_library_presets() {
        let found = |name: &str, folder: &str| crate::arturia::Found {
            name: name.into(),
            path: PathBuf::from(format!("/lib/{folder}/Factory/{name}")),
            folder: folder.into(),
            types: vec!["Bass".into()],
            genres: vec!["Techno".into()],
            styles: vec!["Warm".into()],
            characters: vec!["Analog".into()],
            liked: true,
            arturia_type: "Bass".into(),
            arturia_subtype: "Bass Line".into(),
        };
        let library = [
            found("Kick", "Mini V4"),
            // Made for Analog Lab too, but a Stage-73 V2 sound: Analog
            // Lab can't take its file as its state.
            found("Tines", "Stage-73 V2"),
            found("Harsch Bass", "Analog Lab V"),
        ];
        let plugin = |key: &str, name: &str, maker: &str| Instrument {
            key: key.into(),
            name: name.into(),
            plugin_name: name.into(),
            maker: maker.into(),
        };
        let plugins = [
            plugin("au:aumu:MIN4:Artu", "Mini V4", "Arturia"),
            plugin("vst3:/x/Analog Lab V.vst3#A", "Analog Lab V", "Arturia"),
            plugin("vst3:/x/Mini V4.vst3#B", "Mini V4", "Someone else"),
        ];
        let listed = plugins_own(&plugins, &HashMap::new(), &library, &[]);
        let names: Vec<(&str, &str)> = listed
            .iter()
            .map(|p| (p.instrument_name.as_str(), p.name.as_str()))
            .collect();
        assert_eq!(
            names,
            [("Mini V4", "Kick"), ("Analog Lab V", "Harsch Bass")]
        );
        let kick = &listed[0];
        assert!(kick.from_plugin && kick.liked);
        assert_eq!(kick.arturia_subtype, "Bass Line");
        assert_eq!(kick.tags, ["Bass", "Analog"]);
        assert_eq!(
            (kick.genres.as_slice(), kick.styles.as_slice()),
            (&["Techno".to_string()][..], &["Warm".to_string()][..])
        );
        // Its file loads as the plugin's sound.
        let root = temp("arturia-load");
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("Kick");
        std::fs::write(&path, b"22 serialization::archive 10 0 7").unwrap();
        let vst3 = Preset {
            instrument: "vst3:/x/Mini V4.vst3#B".into(),
            path,
            ..kick.clone()
        };
        let state = file_state(&vst3).unwrap();
        let (a, b) = plugin_presets::unpack_states(&state).unwrap();
        assert_eq!(a, b"22 serialization::archive 10 0 7");
        assert_eq!(a, b);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_picker_groups_by_starred_mine_and_sound_type() {
        let preset = |name: &str, from_plugin: bool, tags: &[&str]| Preset {
            name: name.into(),
            instrument: "vst3:/x/Mini V4.vst3#B".into(),
            path: PathBuf::from(format!("/p/{name}")),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            from_plugin,
            ..Preset::default()
        };
        let list = [
            preset("Mine", false, &[]),
            preset("Kick", true, &["Drums"]),
            preset("Wash", true, &["Pad", "Warm"]),
            preset("Glass", true, &["Pad"]),
        ];
        let starred: HashSet<PathBuf> = [PathBuf::from("/p/Glass")].into();
        let shown: Vec<(String, usize)> = groups(&list, &starred);
        let names: Vec<(&str, usize)> = shown.iter().map(|(g, n)| (g.as_str(), *n)).collect();
        assert_eq!(
            names,
            [
                ("", 4),
                ("Starred", 1),
                ("Mine", 1),
                ("Pad", 2),
                ("Drums", 1)
            ],
            "All first, then only the groups with presets, in the types' order"
        );
        let pads: Vec<&str> = list
            .iter()
            .filter(|p| in_group(p, "Pad", &starred))
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(pads, ["Wash", "Glass"]);
        assert!(in_group(&list[3], STARRED, &starred) && !in_group(&list[2], STARRED, &starred));
        assert!(in_group(&list[0], MINE, &starred) && !in_group(&list[1], MINE, &starred));
    }

    #[test]
    fn tags_are_given_and_taken_away() {
        let root = temp("preset-tags");
        let path = write_new(&root, body(GROOVE, "Groove Box"), "Tight").unwrap();
        assert!(list_in(&root)[0].tags.is_empty());
        toggle_tag(&path, "Drums").unwrap();
        toggle_tag(&path, "Dirty").unwrap();
        assert_eq!(list_in(&root)[0].tags, ["Drums", "Dirty"]);
        toggle_tag(&path, "Drums").unwrap();
        assert_eq!(list_in(&root)[0].tags, ["Dirty"]);
        // Older tags read as they are named now, and go as those.
        let mut body = read(&path).unwrap();
        body.insert("tags".into(), json!(["Arp", "Pluck", "Dirty"]));
        write(&path, &body).unwrap();
        assert_eq!(list_in(&root)[0].tags, ["Sequence", "Dirty"]);
        toggle_tag(&path, "Sequence").unwrap();
        assert_eq!(list_in(&root)[0].tags, ["Dirty"]);
        assert_eq!(
            tags().count(),
            TYPES.len() + GENRES.len() + STYLES.len() + CHARACTERS.len()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_preset_counts_as_changed_once_a_knob_moves() {
        let saved = [0.5, 0.25, 1.0];
        assert!(!moved(&saved, &[0.5, 0.25, 1.0]));
        // A plugin's read-back rounding isn't a change.
        assert!(!moved(&saved, &[0.5005, 0.25, 1.0]));
        assert!(moved(&saved, &[0.5, 0.3, 1.0]));
        // Another plugin with more knobs is a change too.
        assert!(moved(&saved, &[0.5, 0.25, 1.0, 0.0]));
    }

    #[test]
    fn names_are_made_safe_for_files() {
        assert_eq!(file_safe("house: 4/4"), "house- 4-4");
        assert_eq!(file_safe("  ..  "), "Preset");
        assert_eq!(file_safe("Jun-6 V"), "Jun-6 V");
    }
}

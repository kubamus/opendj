//! The Jam source (formerly Instruments) in the library rail (`ui/instruments.slint`):
//! one column (a Presets / Instruments switch, search, a star, filter menus
//! of chips and the rows they leave) and the rows again as a wide list,
//! dragged onto a deck to play through its channel. Dropping is handled on
//! the screen (`InstrumentsUi.drop`), which sets the deck's controls; the
//! engine does the rest (`[ChannelN],live_input`, `[GrooveN],enabled`).

use opendj_i18n::{tr, tr_static, tr_static_in, tr_str, translate_here, translate_str, trn};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use slint::{ComponentHandle, DataTransfer, ModelRc, SharedString, VecModel};

use opendj_engine::{inputs, remix};
use opendj_studio_engine::clip::{DeviceInfo, PluginFormat, PluginRef};

use crate::audio_plugins::Found;
use crate::presets::{self, Preset, GROOVE};
use crate::tree_navigation::Direction;
use crate::{
    settings, AppWindow, InstrumentsUi, JamChip, JamFacet, JamLine, JamMenuLine, LiveItem,
    MixerStripInfo, Preferences, RemixUi,
};
use crate::{BrowserFocus, BrowserPane};

/// What dragging an item carries: `opendj-live:<kind>:<index>`.
const LIVE_PAYLOAD: &str = "opendj-live:";

/// Kinds of item, as `LiveItem.kind`.
const KIT: i32 = 1;
const PLUGIN: i32 = 2;
const MIC: i32 = 3;
// 4 was an aux input on its own, before the Mixer.
/// A preset, by its place in `crate::presets::all`.
const PRESET: i32 = 5;
/// The Looper (`[LooperN],enabled`).
const LOOPER: i32 = 6;
/// The Mixer: the aux inputs as strips, summed into one deck.
const MIXER: i32 = 7;
/// The Remix deck (`[RemixN],enabled`): another deck played through
/// band effects and scenes.
const REMIX: i32 = 8;
/// A hardware synth (see `crate::hardware_synths`), by its place in the
/// bundled profiles.
const HARDWARE: i32 = 9;
/// The last kind a deck takes; the ones after go onto Session tracks.
const LAST_KIND: i32 = 9;
/// One of the Session's built-in audio effects, by its place in
/// [`session_effects`].
const FX: i32 = 10;
/// An effect plugin ticked in Settings › Instruments & plugins (or a Pd effect), by its
/// place in `State::effects`.
const FX_PLUGIN: i32 = 11;
/// One of the Session's MIDI effects, by its place in [`midi_effects`].
const MIDI_FX: i32 = 12;

/// Deck items (see `parse` and `InstrumentsUi.drop`): `kind * ITEM +
/// index`. Preset libraries run to thousands, so not `* 1000`.
const ITEM: i32 = 100_000;

/// Session track items: `kind * TRACK_ITEM + index` (see the Session's
/// `TrackDrop`, which reads the kind back the same way).
const TRACK_ITEM: i32 = 100_000;
/// The guitar (see `crate::guitar`): an audio input played through the
/// deck's rig. A deck kind, numbered after the Session's.
const GUITAR: i32 = 13;

/// A Session track dragged from its header onto a deck, by its number.
const SESSION_TRACK: i32 = 14;

/// The whole Session, its Main dragged onto a deck.
const SESSION_MIX: i32 = 15;

/// What dragging Session track `t` by its header carries.
pub(crate) fn session_track_payload(t: i32) -> DataTransfer {
    DataTransfer::from(SharedString::from(payload(SESSION_TRACK, t)))
}

/// What dragging the Session's Main by its header carries.
pub(crate) fn session_mix_payload() -> DataTransfer {
    DataTransfer::from(SharedString::from(payload(SESSION_MIX, 0)))
}

fn payload(kind: i32, index: i32) -> String {
    format!("{LIVE_PAYLOAD}{kind}:{index}")
}

/// The item a drag's text names, as `kind * ITEM + index`.
fn parse(text: &str) -> Option<i32> {
    let (kind, index) = text.strip_prefix(LIVE_PAYLOAD)?.split_once(':')?;
    let (kind, index): (i32, i32) = (kind.parse().ok()?, index.parse().ok()?);
    (((1..=LAST_KIND).contains(&kind)
        || kind == GUITAR
        || kind == SESSION_TRACK
        || kind == SESSION_MIX)
        && (0..ITEM).contains(&index))
    .then_some(kind * ITEM + index)
}

/// The item a drag's text names that a Session track takes (an instrument
/// plugin, a plugin preset, or an audio or MIDI effect), as
/// `kind * TRACK_ITEM + index` (preset libraries run to thousands).
pub(crate) fn parse_for_track(text: &str) -> Option<i32> {
    let (kind, index) = text.strip_prefix(LIVE_PAYLOAD)?.split_once(':')?;
    let (kind, index): (i32, i32) = (kind.parse().ok()?, index.parse().ok()?);
    if !(0..TRACK_ITEM).contains(&index) {
        return None;
    }
    // A preset: only a plugin's sound a track can load (not a Groove Box's).
    let preset_ok = || {
        STATE.with_borrow(|s| {
            s.presets.get(index as usize).is_some_and(|p| {
                p.instrument != GROOVE
                    && p.reference.is_empty()
                    && s.plugins.iter().any(|x| x.key == p.instrument)
            })
        })
    };
    let ok = [PLUGIN, FX, FX_PLUGIN, MIDI_FX].contains(&kind) || kind == PRESET && preset_ok();
    ok.then_some(kind * TRACK_ITEM + index)
}

/// The `loaded_effect` number a Jam tree effect a drag's text names loads
/// into a deck FX slot: a ticked effect plugin (or Pd effect), listed after
/// the built-in effects in the same order, or a Session effect the decks
/// have too (Reverb, Chorus...).
pub(crate) fn deck_effect(text: &str) -> Option<i32> {
    let (kind, index) = text.strip_prefix(LIVE_PAYLOAD)?.split_once(':')?;
    let (kind, index): (i32, usize) = (kind.parse().ok()?, index.parse().ok()?);
    let builtin = opendj_engine::AVAILABLE_EFFECTS;
    let n = match kind {
        FX_PLUGIN => {
            STATE.with_borrow(|s| (index < s.effects.len()).then_some(builtin.len() + index))?
        }
        FX => {
            let name = *session_effects().get(index)?;
            builtin.iter().position(|b| *b == name)?
        }
        _ => return None,
    };
    i32::try_from(n + 1).ok()
}

/// The device item `kind * TRACK_ITEM + index` puts on a Session track: a
/// plug-in (run in its helper) or one of the Session's built-in devices.
/// None for an item a track doesn't take (a Pd effect, say).
pub fn track_device(item: i32) -> Option<DeviceInfo> {
    let (kind, index) = (item / TRACK_ITEM, usize::try_from(item % TRACK_ITEM).ok()?);
    let built_in = |name: &str| {
        let (name, settings) = opendj_studio_engine::devices::catalog()
            .into_iter()
            .find(|(n, _)| *n == name)?;
        Some(DeviceInfo {
            name: name.into(),
            kind: "Built-in".into(),
            on: true,
            plugin: None,
            builtin: Some(settings),
        })
    };
    STATE.with_borrow(|s| match kind {
        PLUGIN => {
            let p = s.plugins.get(index)?;
            plugin_device(&p.key, &p.base, &p.maker, p.format, true)
        }
        FX_PLUGIN => {
            let f = s.effects.get(index)?;
            plugin_device(&f.key, &f.name, &f.maker, &f.format, false)
        }
        // Its plugin, starting with the preset's sound.
        PRESET => {
            let preset = s.presets.get(index)?;
            let p = s.plugins.iter().find(|p| p.key == preset.instrument)?;
            let mut device = plugin_device(&p.key, &p.base, &p.maker, p.format, true)?;
            let sound = presets::sound_of(preset)?;
            if let Some(plugin) = device.plugin.as_mut() {
                plugin.state = Some(std::sync::Arc::new(sound));
            }
            Some(device)
        }
        FX => built_in(session_effects().get(index)?),
        MIDI_FX => built_in(midi_effects().get(index)?),
        _ => None,
    })
}

/// A scanned plug-in (by its key: `clap:<file>#<id>`, `vst3:<file>#<id>`
/// or `au:<codes>`) as a track device.
fn plugin_device(
    key: &str,
    name: &str,
    maker: &str,
    format: &str,
    instrument: bool,
) -> Option<DeviceInfo> {
    let (scheme, rest) = key.split_once(':')?;
    let file_and_id = || {
        let (file, id) = rest.rsplit_once('#')?;
        Some((std::path::PathBuf::from(file), id.to_string()))
    };
    let format_ref = match scheme {
        "clap" => {
            let (file, id) = file_and_id()?;
            PluginFormat::Clap { file, id }
        }
        "vst3" => {
            let (file, id) = file_and_id()?;
            PluginFormat::Vst3File { file, id }
        }
        "au" => PluginFormat::Au(rest.into()),
        _ => return None,
    };
    Some(DeviceInfo {
        name: name.into(),
        kind: format.into(),
        on: true,
        plugin: Some(PluginRef {
            name: name.into(),
            vendor: maker.into(),
            format: format_ref,
            instrument,
            state: None,
        }),
        builtin: None,
    })
}

/// What the tree and the list were built from, kept to rebuild them when a
/// node is opened or selected, the search changes, or plugins and inputs do.
#[derive(Default)]
struct State {
    /// The ticked instrument plugins: picker name, maker, format, kind.
    plugins: Vec<Plugin>,
    /// Each input's device and channels, by the engine's input index.
    routes: Vec<String>,
    /// The category the column shows (`CAT_…`).
    category: i32,
    search: String,
    /// The presets, as `crate::presets::all` lists them.
    presets: Vec<Preset>,
    /// The values picked in each of the side's filter menus.
    picks: Vec<HashSet<String>>,
    /// The language the Kind picks were made in: its values are shown
    /// translated, so a pick doesn't outlive a change of language.
    lang: &'static str,
    /// The filter menus open.
    open_facets: HashSet<usize>,
    /// The rows opened (or, while a search or preset pick opens them all,
    /// closed) to show their presets, by `Entry::open_key`.
    expanded: HashSet<String>,
    /// The effect plugins ticked in Settings › Instruments & plugins, and Pd effects.
    effects: Vec<Effect>,
    /// Starred items, by [`recent_key`], kept in settings.
    starred: HashSet<String>,
    /// What went onto a deck lately, newest first (see [`recent_key`]).
    recent: Vec<String>,
    /// The hardware synths: id, name, maker, and whether its MIDI port is
    /// there now.
    synths: Vec<Synth>,
    /// The format the Jam column shows a plugin ticked in two or more
    /// formats in, by its name, when picked on its row (else
    /// [`PREFERRED_FORMAT`]'s).
    formats: HashMap<String, String>,
}

/// A hardware synth as the Jam list shows it.
pub struct Synth {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub plugged_in: bool,
}

/// How many items Recently played keeps.
const RECENT: usize = 20;

/// What an item is, kept across restarts for Recently played: `groove`,
/// `plugin:<key>`, `preset:<path>` or `input:<engine input>`.
fn recent_key(s: &State, kind: i32, index: i32) -> Option<String> {
    let i = usize::try_from(index).ok()?;
    match kind {
        KIT => Some("groove".into()),
        LOOPER => Some("looper".into()),
        REMIX => Some("remix".into()),
        GUITAR => Some("guitar".into()),
        PLUGIN => s.plugins.get(i).map(|p| format!("plugin:{}", p.key)),
        HARDWARE => s.synths.get(i).map(|h| hardware_key(&h.id)),
        FX => session_effects().get(i).map(|n| format!("fx:{n}")),
        FX_PLUGIN => s.effects.get(i).map(|f| format!("fx-plugin:{}", f.key)),
        MIDI_FX => midi_effects().get(i).map(|n| format!("midi-fx:{n}")),
        PRESET => s
            .presets
            .get(i)
            .map(|p| format!("preset:{}", p.path.display())),
        MIC | MIXER => INPUTS
            .iter()
            .find(|(k, x, _, _)| *k == kind && *x == index)
            .map(|(_, _, input, _)| format!("input:{input}")),
        _ => None,
    }
}

/// Puts `key` first in Recently played.
fn remember(recent: &mut Vec<String>, key: String) {
    recent.retain(|k| *k != key);
    recent.insert(0, key);
    recent.truncate(RECENT);
}

/// An effect plugin as the Audio FX list shows it.
pub struct Effect {
    pub key: String,
    pub name: String,
    pub maker: String,
    /// "CLAP", "VST3", "AU" or "Pd".
    pub format: String,
}

struct Plugin {
    key: String,
    /// Its own name (a picker adds the format when two are ticked; the
    /// column shows one row instead).
    base: String,
    maker: String,
    format: &'static str,
    kind: &'static str,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        starred: initial_starred(),
        formats: crate::settings::load()[ROW_FORMATS]
            .as_object()
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default(),
        recent: crate::settings::load()["instruments_recent"]
            .as_array()
            .map(|a| a.iter().filter_map(|k| k.as_str().map(String::from)).collect())
            .unwrap_or_default(),
        // Opens on the instruments (Favorites once anything is starred).
        category: CAT_INSTRUMENTS,
        ..State::default()
    });
}

/// Settings keys: the plugin format the Jam column prefers (Settings ›
/// Plugins › Instruments), and the formats picked on its rows.
pub const PREFERRED_FORMAT: &str = "plugin_format";
const ROW_FORMATS: &str = "jam_plugin_formats";
/// The formats to prefer, in Settings' order; VST3 unless one is set.
pub const FORMATS: [&str; 3] = ["CLAP", "VST3", "AU"];
const DEFAULT_FORMAT: &str = "VST3";

/// The preferred format, from settings.
pub fn preferred_format() -> String {
    crate::settings::load()[PREFERRED_FORMAT]
        .as_str()
        .filter(|f| FORMATS.contains(f))
        .unwrap_or(DEFAULT_FORMAT)
        .to_string()
}

/// The ticked plugins by plugin: indexes into `State::plugins` of one
/// plugin ticked in several formats, in the list's order.
fn plugin_groups(s: &State) -> Vec<Vec<usize>> {
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, p) in s.plugins.iter().enumerate() {
        let id = format!("{}\u{0}{}", p.base.to_lowercase(), p.maker.to_lowercase());
        match groups.iter_mut().find(|(g, _)| *g == id) {
            Some((_, list)) => list.push(i),
            None => groups.push((id, vec![i])),
        }
    }
    groups.into_iter().map(|(_, list)| list).collect()
}

/// The one of `group` the column shows: the format picked on its row, else
/// the preferred one, else the first.
fn shown_of(s: &State, group: &[usize], preferred: &str) -> usize {
    let has = |format: &str| {
        group
            .iter()
            .copied()
            .find(|&i| s.plugins[i].format == format)
    };
    let picked = s.plugins.get(group[0]).and_then(|p| s.formats.get(&p.base));
    picked
        .and_then(|f| has(f))
        .or_else(|| has(preferred))
        .unwrap_or(group[0])
}

/// The plugins the column hides: the other formats of one it shows.
fn hidden_plugins(s: &State) -> HashSet<usize> {
    let preferred = preferred_format();
    plugin_groups(s)
        .iter()
        .filter(|g| g.len() > 1)
        .flat_map(|g| {
            let shown = shown_of(s, g, &preferred);
            g.iter().copied().filter(move |&i| i != shown)
        })
        .collect()
}

/// Where the Mixer's line sits in `State::routes`: one past the engine's
/// inputs, so a deck's `live_input` less one finds it as it finds an input's.
const MIXER_ROUTE: usize = inputs::MIXER - 1;

/// The microphone and the Mixer, with where their lines sit in
/// `State::routes` (the engine's input index for the microphone) and their
/// names. The aux inputs play as the Mixer's strips, not one by one.
const INPUTS: [(i32, i32, usize, &str); 2] =
    [(MIC, 0, 0, "Microphone"), (MIXER, 0, MIXER_ROUTE, "Mixer")];

/// ← in the column goes back to the rail.
/// ↑ and ↓ move through its rows (see `browser::navigation`).
pub(crate) fn navigate_column(app: &AppWindow, code: i32) {
    if let Some(Direction::Left) = Direction::from_code(code) {
        app.global::<BrowserFocus>()
            .invoke_focus(BrowserPane::Sources);
    }
}

/// Changes the state, then shows it.
fn update(app: &slint::Weak<AppWindow>, change: impl FnOnce(&mut State)) {
    STATE.with_borrow_mut(change);
    if let Some(app) = app.upgrade() {
        app.global::<InstrumentsUi>().set_current_item(-1);
        refresh(&app);
    }
}

pub fn install(app: &AppWindow) {
    // The Remix deck's effect and scene names, by its controls' values.
    let names = |n: &[&str]| -> ModelRc<SharedString> {
        ModelRc::new(VecModel::from(
            n.iter().map(|&n| SharedString::from(n)).collect::<Vec<_>>(),
        ))
    };
    let remix_ui = app.global::<RemixUi>();
    remix_ui.set_isolate_effects(names(&remix::ISOLATE_EFFECTS));
    remix_ui.set_lever_effects(names(&remix::LEVER_EFFECTS));
    remix_ui.set_scenes_up(names(&remix::SCENES_UP));
    remix_ui.set_scenes_down(names(&remix::SCENES_DOWN));
    remix_ui.set_pad_names(names(&remix::PAD_NAMES));
    remix_ui.set_roll_rates(names(&remix::ROLL_RATES));
    let kits: Vec<&str> = remix::KITS.iter().map(|k| k.name).collect();
    remix_ui.set_kits(names(&kits));
    let ui = app.global::<InstrumentsUi>();
    ui.set_audio_page(crate::prefs::AUDIO_PAGE);
    ui.set_plugins_page(crate::prefs::PLUGINS_PAGE);
    ui.set_instruments_page(crate::prefs::INSTRUMENTS_PAGE);
    // Favorites opens first once anything is starred.
    STATE.with_borrow_mut(|s| {
        if !s.starred.is_empty() {
            s.category = CAT_FAVORITES;
        }
    });
    ui.on_payload(|kind, index| DataTransfer::from(SharedString::from(payload(kind, index))));
    ui.on_item(|data| data.plain_text().ok().and_then(|t| parse(&t)).unwrap_or(-1));
    app.global::<crate::EffectList>().on_dragged_effect(|data| {
        data.plain_text()
            .ok()
            .and_then(|t| deck_effect(&t))
            .unwrap_or(0)
    });
    let weak = app.as_weak();
    ui.on_open_settings(move |page, tab| {
        if let Some(app) = weak.upgrade() {
            app.global::<Preferences>().invoke_show_tab(page, tab);
        }
    });
    let weak = app.as_weak();
    ui.on_played(move |item| {
        STATE.with_borrow_mut(|s| {
            if let Some(key) = recent_key(s, item / ITEM, item % ITEM) {
                remember(&mut s.recent, key);
                crate::settings::set("instruments_recent", serde_json::json!(s.recent));
            }
        });
        if let Some(app) = weak.upgrade() {
            refresh(&app);
        }
    });
    let weak = app.as_weak();
    ui.on_search(move |text| update(&weak, |s| s.search = text.to_string()));
    let weak = app.as_weak();
    ui.on_set_category(move |category| {
        update(&weak, |s| {
            if s.category != category {
                s.category = category;
                s.picks.clear();
                s.expanded.clear();
            }
        })
    });
    let weak = app.as_weak();
    ui.on_toggle_expand(move |kind, index| {
        // The row stays selected where it is.
        let current = weak
            .upgrade()
            .map(|a| a.global::<InstrumentsUi>().get_current_item());
        STATE.with_borrow_mut(|s| {
            let key = match kind {
                KIT => Some(GROOVE.to_string()),
                PLUGIN => usize::try_from(index)
                    .ok()
                    .and_then(|i| s.plugins.get(i))
                    .map(|p| p.key.clone()),
                _ => None,
            };
            if let Some(key) = key {
                if !s.expanded.remove(&key) {
                    s.expanded.insert(key);
                }
            }
        });
        if let Some(app) = weak.upgrade() {
            refresh(&app);
            if let Some(c) = current {
                app.global::<InstrumentsUi>().set_current_item(c);
            }
        }
    });
    let weak = app.as_weak();
    ui.on_reset_favorites(move || {
        update(&weak, |s| {
            s.starred = default_starred();
            keep_starred(s);
        })
    });
    let weak = app.as_weak();
    ui.on_toggle_facet(move |facet| {
        update(&weak, |s| {
            // One open at a time: its chips show under the menu buttons.
            let f = facet as usize;
            let was_open = s.open_facets.contains(&f);
            s.open_facets.clear();
            if !was_open {
                s.open_facets.insert(f);
            }
        })
    });
    let weak = app.as_weak();
    ui.on_toggle_value(move |facet, value| {
        update(&weak, |s| {
            s.picks.resize(FACETS.len(), HashSet::new());
            if let Some(p) = s.picks.get_mut(facet as usize) {
                if !p.remove(value.as_str()) {
                    p.insert(value.to_string());
                }
            }
            if facet as usize == F_TYPE {
                keep_subtypes(s);
            }
        })
    });
    let weak = app.as_weak();
    ui.on_pick_format(move |index, format| {
        // The row stays where it is, and selected.
        STATE.with_borrow_mut(|s| {
            if let Some(p) = usize::try_from(index).ok().and_then(|i| s.plugins.get(i)) {
                s.formats.insert(p.base.clone(), format.to_string());
                let map: serde_json::Map<String, serde_json::Value> = s
                    .formats
                    .iter()
                    .map(|(k, v)| (k.clone(), serde_json::json!(v)))
                    .collect();
                crate::settings::set(ROW_FORMATS, serde_json::Value::Object(map));
            }
        });
        if let Some(app) = weak.upgrade() {
            refresh(&app);
        }
    });
    let weak = app.as_weak();
    ui.on_clear_filters(move || update(&weak, |s| s.picks.clear()));
    let weak = app.as_weak();
    ui.on_toggle_star(move |kind, index| {
        update(&weak, |s| {
            if let Some(key) = recent_key(s, kind, index) {
                if !s.starred.remove(&key) {
                    s.starred.insert(key);
                }
                keep_starred(s);
            }
        })
    });
    // The instrument deck's keyboard size, kept.
    ui.set_keyboard_size(
        crate::settings::load()[KEYBOARD_SIZE]
            .as_i64()
            .unwrap_or(0)
            .clamp(0, 2) as i32,
    );
    ui.on_keyboard_size_changed(|size| {
        crate::settings::set(KEYBOARD_SIZE, serde_json::json!(size));
    });
    let weak = app.as_weak();
    ui.on_set_color(move |instrument, color| {
        let key = STATE.with_borrow(|s| {
            s.plugins
                .get((instrument - 1).max(0) as usize)
                .map(|p| p.key.clone())
        });
        if let Some(key) = key {
            let mut picked = crate::settings::load()[COLORS].clone();
            if !picked.is_object() {
                picked = serde_json::json!({});
            }
            if color < 0 {
                picked.as_object_mut().map(|m| m.remove(&key));
            } else {
                picked[&key] = serde_json::json!(color);
            }
            crate::settings::set(COLORS, picked);
        }
        if let Some(app) = weak.upgrade() {
            show_colors(&app);
        }
    });
    refresh(app);
}

/// Favorites as they start, and after a reset: Groove Box, Looper and
/// every instrument added in Settings › Instruments & plugins › Hardware synths.
fn default_starred() -> HashSet<String> {
    ["groove".to_string(), "looper".to_string()]
        .into_iter()
        .chain(
            crate::hardware_synths::added_ids()
                .into_iter()
                .map(|id| hardware_key(&id)),
        )
        .collect()
}

/// The starred items kept in settings, or the default Favorites before
/// anything was starred.
fn initial_starred() -> HashSet<String> {
    match crate::settings::load()[STARRED].as_array() {
        Some(a) => a
            .iter()
            .filter_map(|k| k.as_str().map(String::from))
            .collect(),
        None => default_starred(),
    }
}

fn keep_starred(s: &State) {
    let mut keys: Vec<&String> = s.starred.iter().collect();
    keys.sort();
    crate::settings::set(STARRED, serde_json::json!(keys));
}

/// A hardware synth's key in Favorites and Recently played.
fn hardware_key(id: &str) -> String {
    format!("hardware:{id}")
}

/// Whether instrument `id` (Settings › Instruments & plugins › Hardware synths) is a favorite.
pub fn hardware_starred(id: &str) -> bool {
    STATE.with_borrow(|s| s.starred.contains(&hardware_key(id)))
}

/// Stars instrument `id`, or takes its star off.
pub fn set_hardware_starred(app: &AppWindow, id: &str, on: bool) {
    STATE.with_borrow_mut(|s| {
        if on {
            s.starred.insert(hardware_key(id));
        } else {
            s.starred.remove(&hardware_key(id));
        }
        keep_starred(s);
    });
    refresh(app);
}

/// Stars instrument `id` as it is added (the Jam list follows when the
/// synths are listed again).
pub fn star_hardware(id: &str) {
    STATE.with_borrow_mut(|s| {
        if s.starred.insert(hardware_key(id)) {
            keep_starred(s);
        }
    });
}

/// Lists the hardware synths in the Jam column.
pub fn show_synths(app: &AppWindow, synths: Vec<Synth>) {
    STATE.with_borrow_mut(|s| s.synths = synths);
    refresh(app);
}

/// A pitch bend message for `value` -1 (down) to 1 (up), 0 the middle.
pub fn bend_message(value: f32) -> [u8; 3] {
    let v = ((value.clamp(-1.0, 1.0) + 1.0) * 8191.5).round() as u16;
    let v = v.min(16383);
    [0xe0, (v & 0x7f) as u8, (v >> 7) as u8]
}

/// A mod wheel (CC 1) message for `value` 0 to 1.
pub fn modwheel_message(value: f32) -> [u8; 3] {
    [0xb0, 1, (value.clamp(0.0, 1.0) * 127.0).round() as u8]
}

/// Settings: the instrument deck's keyboard size, and the colors picked
/// for instruments, by plugin key.
const KEYBOARD_SIZE: &str = "instrument_keyboard";
/// Settings: the starred presets and instruments, by [`recent_key`].
const STARRED: &str = "jam_starred";
/// Settings: the presets liked in a maker's library (Arturia's) that were
/// starred for it, so each is starred once and unstarring it sticks.
const LIKED_SEEN: &str = "jam_liked_seen";

/// Stars the presets liked in their maker's library that weren't yet.
fn star_liked(s: &mut State) {
    let liked: Vec<String> = s
        .presets
        .iter()
        .filter(|p| p.liked)
        .map(|p| format!("preset:{}", p.path.display()))
        .collect();
    if liked.is_empty() {
        return;
    }
    let mut seen: HashSet<String> = crate::settings::load()[LIKED_SEEN]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|k| k.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let new: Vec<String> = liked.into_iter().filter(|k| !seen.contains(k)).collect();
    if new.is_empty() {
        return;
    }
    for k in new {
        s.starred.insert(k.clone());
        seen.insert(k);
    }
    let sorted = |set: &HashSet<String>| {
        let mut keys: Vec<String> = set.iter().cloned().collect();
        keys.sort();
        serde_json::json!(keys)
    };
    crate::settings::set(STARRED, sorted(&s.starred));
    crate::settings::set(LIKED_SEEN, sorted(&seen));
}
const COLORS: &str = "instrument_colors";

/// How many colors the Mixer strips' palette has; the last is grey, which
/// an instrument only gets when picked.
const PALETTE: u32 = 16;

/// An instrument's own color, from its key: the same every run, spread
/// over the palette but its grey.
fn own_color(key: &str) -> i32 {
    // FNV-1a, so the pick doesn't change between Rust versions.
    let hash = key.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ b as u32).wrapping_mul(0x0100_0193)
    });
    (hash % (PALETTE - 1)) as i32
}

/// Each ticked plugin's color: the DJ's pick, else its own.
fn show_colors(app: &AppWindow) {
    let picked = crate::settings::load()[COLORS].clone();
    let colors: Vec<i32> = STATE.with_borrow(|s| {
        s.plugins
            .iter()
            .map(|p| {
                picked[&p.key].as_i64().map_or_else(
                    || own_color(&p.key),
                    |c| c.clamp(0, PALETTE as i64 - 1) as i32,
                )
            })
            .collect()
    });
    app.global::<InstrumentsUi>()
        .set_plugin_colors(ModelRc::new(VecModel::from(colors)));
}

/// Lists the ticked instrument plugins, in the Instrument input's order,
/// under the names its picker shows.
pub fn show_plugins(app: &AppWindow, instruments: &[Found], names: &[String]) {
    STATE.with_borrow_mut(|s| {
        s.plugins = instruments
            .iter()
            .map(|f| Plugin {
                key: f.key.clone(),
                base: f.name.clone(),
                maker: f.vendor.clone(),
                format: f.format,
                kind: plugin_kind(&f.features),
            })
            .collect();
    });
    app.global::<InstrumentsUi>()
        .set_plugin_names(ModelRc::new(VecModel::from(
            names
                .iter()
                .map(|n| SharedString::from(n.as_str()))
                .collect::<Vec<_>>(),
        )));
    app.global::<InstrumentsUi>()
        .set_plugin_formats(ModelRc::new(VecModel::from(
            instruments
                .iter()
                .map(|f| SharedString::from(f.format))
                .collect::<Vec<_>>(),
        )));
    show_colors(app);
    crate::instrument_art::show_plugins(
        app,
        instruments
            .iter()
            .map(|f| crate::instrument_art::Plugin {
                key: f.key.clone(),
                name: f.name.clone(),
                maker: f.vendor.clone(),
            })
            .collect(),
    );
    presets::set_plugins(
        app,
        instruments
            .iter()
            .zip(names)
            .map(|(f, name)| presets::Instrument {
                key: f.key.clone(),
                name: name.clone(),
                plugin_name: f.name.clone(),
                maker: f.vendor.clone(),
            })
            .collect(),
    );
    refresh(app);
}

/// The paths of the presets starred in the Jam column.
pub fn starred_presets() -> HashSet<std::path::PathBuf> {
    STATE.with_borrow(|s| {
        s.starred
            .iter()
            .filter_map(|k| k.strip_prefix("preset:"))
            .map(std::path::PathBuf::from)
            .collect()
    })
}

/// Lists the presets again, after one was saved or renamed.
pub fn presets_changed(app: &AppWindow) {
    refresh(app);
}

/// The effect plugins ticked in Settings › Instruments & plugins (and Pd effects), for
/// the Audio FX list.
pub fn show_effects(app: &AppWindow, effects: Vec<Effect>) {
    STATE.with_borrow_mut(|s| s.effects = effects);
    refresh(app);
}

/// What an instrument plugin says it is, in a word.
fn plugin_kind(features: &[String]) -> &'static str {
    let has = |word: &str| features.iter().any(|f| f.to_lowercase().contains(word));
    if has("drum") {
        tr_static!("Drums")
    } else if has("sampler") {
        tr_static!("Sampler")
    } else if has("synth") {
        tr_static!("Synth")
    } else {
        tr_static!("Instrument")
    }
}

fn maker(p: &Plugin) -> &str {
    if p.maker.is_empty() {
        "Other"
    } else {
        &p.maker
    }
}

/// The inputs listed: the microphone and the Mixer.
fn live_inputs() -> impl Iterator<Item = &'static (i32, i32, usize, &'static str)> {
    INPUTS.iter()
}

/// The column's categories, down its left side (`InstrumentsUi.category`):
/// two collections, then the library's kinds of thing.
const CAT_FAVORITES: i32 = 0;
const CAT_RECENT: i32 = 1;
const CAT_ALL: i32 = 2;
// 3 was Sessions, which moved to the Session's own menu.
const CAT_INSTRUMENTS: i32 = 4;
const CAT_DRUMS: i32 = 5;
const CAT_AUDIO_FX: i32 = 6;
const CAT_MIDI_FX: i32 = 7;
const CATEGORIES: usize = 8;

/// The filter menus, in order. The first [`ITEM_FACETS`] sort out the
/// list's rows (instruments, effects); the rest its presets, which a row
/// opens to. A menu shows only while some row has a value for it.
const FACETS: [&str; 8] = [
    tr_static_in!("instruments", "Kind"),
    tr_static!("Maker"),
    tr_static!("Format"),
    tr_static!("Sound type"),
    tr_static!("Subtype"),
    tr_static!("Genre"),
    tr_static!("Style"),
    tr_static!("Character"),
];
const ITEM_FACETS: usize = 3;
const F_KIND: usize = 0;
const F_FORMAT: usize = 2;
const F_TYPE: usize = 3;
/// The Subtype menu: its chips show inside Sound type's, under the
/// types picked, rather than as a menu of its own.
const SUBTYPE: usize = 4;
const F_GENRE: usize = 5;
const F_STYLE: usize = 6;
const F_CHARACTER: usize = 7;

/// A row's colour square, as `LiveItem.tint`, and its Kind: what plays.
const TINT_SYNTH: i32 = 0;
const TINT_DRUMS: i32 = 1;
const TINT_KEYS: i32 = 2;
const TINT_TOOLS: i32 = 3;
const TINT_PD: i32 = 4;
const TINT_INPUTS: i32 = 5;
const TINT_HARDWARE: i32 = 6;
/// Effects' squares.
const TINT_EFFECT: i32 = 7;
const TINT_MIDI: i32 = 8;
const KINDS: [&str; 7] = [
    tr_static!("Synths"),
    tr_static!("Drums"),
    tr_static!("Keys and samplers"),
    tr_static!("Tools"),
    tr_static!("Pd patches"),
    tr_static!("Inputs"),
    tr_static!("Hardware synths"),
];
/// Audio effects' kinds, after the instruments' in the Kind menu.
const FX_KINDS: [&str; 3] = [
    tr_static_in!("effects", "Built in"),
    tr_static!("Plug-ins"),
    tr_static!("Pd effects"),
];

fn plugin_tint(p: &Plugin) -> i32 {
    if p.format == "Pd" {
        TINT_PD
    } else {
        match p.kind {
            "Drums" => TINT_DRUMS,
            "Sampler" => TINT_KEYS,
            _ => TINT_SYNTH,
        }
    }
}

/// The Session's own audio effects, by name: what its devices bar takes.
fn session_effects() -> Vec<&'static str> {
    opendj_studio_engine::devices::catalog()
        .into_iter()
        .filter(|(_, s)| !s.is_instrument() && !s.is_midi_effect())
        .map(|(name, _)| name)
        .collect()
}

/// The Session's MIDI effects, by name, then the MIDI Effect Rack and its
/// ready-made presets.
fn midi_effects() -> Vec<&'static str> {
    opendj_studio_engine::devices::catalog()
        .into_iter()
        .filter(|(_, s)| s.is_midi_effect())
        .map(|(name, _)| name)
        .collect()
}

/// A row, and its values in each filter menu.
struct Entry {
    item: LiveItem,
    facets: Vec<Vec<String>>,
    /// Its place in Recent, newest 0, if it went onto a deck lately.
    recent: Option<usize>,
    /// The category it lists under (a preset under its instrument's).
    cat: i32,
    /// A preset: the place of its instrument's entry.
    parent: Option<usize>,
    /// What the search looks through, in lower case.
    text: String,
    /// What opens it to show its presets (see `State::expanded`).
    open_key: String,
}

impl Entry {
    fn new(item: LiveItem, cat: i32, facets: Vec<Vec<String>>) -> Entry {
        let mut facets = facets;
        facets.resize(FACETS.len(), Vec::new());
        let text = format!(
            "{} {} {} {}",
            item.name, item.r#type, item.maker, item.format
        )
        .to_lowercase();
        Entry {
            item,
            facets,
            recent: None,
            cat,
            parent: None,
            text,
            open_key: String::new(),
        }
    }
}

/// Everything the column can list, in every category, before search and
/// filters: each instrument followed by nothing (its presets come at the
/// end, pointing back at it).
fn entries(s: &State) -> Vec<Entry> {
    let built_in = |kind: i32, name: &str, what: &str, tint: i32| {
        let mut e = Entry::new(
            LiveItem {
                kind,
                index: 0,
                name: name.into(),
                r#type: what.into(),
                maker: "openDJ".into(),
                format: tr!("Built in").into(),
                tint,
                ..LiveItem::default()
            },
            if tint == TINT_DRUMS {
                CAT_DRUMS
            } else {
                CAT_INSTRUMENTS
            },
            vec![
                vec![translate_str(KINDS[tint as usize]).into()],
                vec!["openDJ".into()],
                vec![tr!("Built in")],
            ],
        );
        if kind == KIT {
            e.open_key = GROOVE.into();
        }
        e
    };
    let mut out = vec![
        built_in(KIT, "Groove Box", tr_str!("Drum machine"), TINT_DRUMS),
        built_in(LOOPER, "Looper", "Looper", TINT_TOOLS),
        built_in(REMIX, "Remix", tr_str!("Remix effects"), TINT_TOOLS),
        built_in(GUITAR, "Guitar", tr_str!("Amp and pedals"), TINT_INPUTS),
    ];
    let preferred = preferred_format();
    for g in plugin_groups(s) {
        let i = shown_of(s, &g, &preferred);
        let p = &s.plugins[i];
        let tint = plugin_tint(p);
        let mut e = Entry::new(
            LiveItem {
                kind: PLUGIN,
                index: i as i32,
                name: p.base.as_str().into(),
                formats: ModelRc::new(VecModel::from(if g.len() > 1 {
                    g.iter()
                        .map(|&j| SharedString::from(s.plugins[j].format))
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                })),
                r#type: translate_str(p.kind).into(),
                maker: p.maker.as_str().into(),
                format: p.format.into(),
                tint,
                ..LiveItem::default()
            },
            if tint == TINT_DRUMS {
                CAT_DRUMS
            } else {
                CAT_INSTRUMENTS
            },
            vec![
                vec![translate_str(KINDS[tint as usize]).into()],
                vec![maker(p).into()],
                vec![p.format.into()],
            ],
        );
        e.open_key = p.key.clone();
        out.push(e);
    }
    out.extend(s.synths.iter().enumerate().map(|(i, h)| {
        Entry::new(
            LiveItem {
                kind: HARDWARE,
                index: i as i32,
                name: h.name.as_str().into(),
                r#type: tr!("Hardware synth").into(),
                problem: if h.plugged_in {
                    ""
                } else {
                    tr_str!("Not plugged in")
                }
                .into(),
                maker: h.maker.as_str().into(),
                format: "MIDI".into(),
                tint: TINT_HARDWARE,
                ..LiveItem::default()
            },
            CAT_INSTRUMENTS,
            vec![
                vec![translate_str(KINDS[TINT_HARDWARE as usize]).into()],
                vec![h.maker.clone()],
                vec!["MIDI".into()],
            ],
        )
    }));
    out.extend(live_inputs().map(|&(kind, index, input, name)| {
        let route = s.routes.get(input).cloned().unwrap_or_default();
        Entry::new(
            LiveItem {
                kind,
                index,
                name: name.into(),
                r#type: if kind == MIC {
                    tr_str!("Microphone")
                } else {
                    "Mixer"
                }
                .into(),
                problem: match (route.is_empty(), kind) {
                    (false, _) => "",
                    (true, MIC) => tr_str!("No input picked"),
                    (true, _) => tr_str!("No inputs picked"),
                }
                .into(),
                maker: route.into(),
                tint: TINT_INPUTS,
                ..LiveItem::default()
            },
            CAT_INSTRUMENTS,
            vec![vec![translate_str(KINDS[TINT_INPUTS as usize]).into()]],
        )
    }));
    // The Session's effects, then the plugins' and Pd's.
    out.extend(session_effects().into_iter().enumerate().map(|(i, name)| {
        Entry::new(
            LiveItem {
                kind: FX,
                index: i as i32,
                name: name.into(),
                r#type: tr!("Audio effect").into(),
                maker: "openDJ".into(),
                format: tr!("Built in").into(),
                tint: TINT_EFFECT,
                ..LiveItem::default()
            },
            CAT_AUDIO_FX,
            vec![
                vec![translate_here("effects", FX_KINDS[0])],
                vec!["openDJ".into()],
                vec![tr!("Built in")],
            ],
        )
    }));
    out.extend(s.effects.iter().enumerate().map(|(i, f)| {
        let pd = f.format == "Pd";
        let made_by = if f.maker.is_empty() {
            "Other"
        } else {
            f.maker.as_str()
        };
        Entry::new(
            LiveItem {
                kind: FX_PLUGIN,
                index: i as i32,
                name: f.name.as_str().into(),
                r#type: tr!("Audio effect").into(),
                maker: f.maker.as_str().into(),
                format: f.format.as_str().into(),
                tint: if pd { TINT_PD } else { TINT_EFFECT },
                ..LiveItem::default()
            },
            CAT_AUDIO_FX,
            vec![
                vec![translate_here("effects", FX_KINDS[if pd { 2 } else { 1 }])],
                vec![made_by.into()],
                vec![f.format.clone()],
            ],
        )
    }));
    out.extend(midi_effects().into_iter().enumerate().map(|(i, name)| {
        Entry::new(
            LiveItem {
                kind: MIDI_FX,
                index: i as i32,
                name: name.into(),
                r#type: match name {
                    "MIDI Effect Rack" => "Rack",
                    opendj_studio_engine::rack::SCALE_CHORD_ARP => tr_str!("Rack preset"),
                    _ => tr_str!("MIDI effect"),
                }
                .into(),
                maker: "openDJ".into(),
                format: tr!("Built in").into(),
                tint: TINT_MIDI,
                ..LiveItem::default()
            },
            CAT_MIDI_FX,
            vec![Vec::new(), vec!["openDJ".into()], vec![tr!("Built in")]],
        )
    }));
    // Each preset after everything, under its instrument: a plugin's own
    // presets once, from the format shown.
    let hidden: HashSet<&str> = hidden_plugins(s)
        .into_iter()
        .map(|i| s.plugins[i].key.as_str())
        .collect();
    let groups = plugin_groups(s);
    let parent_of = |instrument: &str| -> Option<usize> {
        if instrument == GROOVE {
            return out.iter().position(|e| e.item.kind == KIT);
        }
        // The shown format of the plugin the preset was saved with.
        let i = s.plugins.iter().position(|p| p.key == instrument)?;
        let group = groups.iter().find(|g| g.contains(&i))?;
        let shown = shown_of(s, group, &preferred);
        out.iter()
            .position(|e| e.item.kind == PLUGIN && e.item.index == shown as i32)
    };
    let mut presets = Vec::new();
    for (i, p) in s.presets.iter().enumerate() {
        if p.from_plugin && hidden.contains(p.instrument.as_str()) {
            continue;
        }
        let parent = parent_of(&p.instrument);
        let (tint, cat, item_facets) = match parent.map(|j| &out[j]) {
            Some(e) => (e.item.tint, e.cat, e.facets[..ITEM_FACETS].to_vec()),
            None => (TINT_SYNTH, CAT_INSTRUMENTS, Vec::new()),
        };
        let tagged = |set: &[&str]| -> Vec<String> {
            p.tags
                .iter()
                .filter(|t| set.contains(&t.as_str()))
                .cloned()
                .collect()
        };
        // The library's tags, then the user's not among them.
        let with = |from: &[String], more: Vec<String>| -> Vec<String> {
            let mut out = from.to_vec();
            out.extend(more.into_iter().filter(|t| !from.contains(t)));
            out
        };
        let mut facets = item_facets;
        facets.resize(ITEM_FACETS, Vec::new());
        facets.extend([
            tagged(&presets::TYPES),
            if p.arturia_subtype.is_empty() {
                Vec::new()
            } else {
                vec![p.arturia_subtype.clone()]
            },
            with(&p.genres, tagged(&presets::GENRES)),
            with(&p.styles, tagged(&presets::STYLES)),
            // Characters, and any tag no group names.
            p.tags
                .iter()
                .filter(|t| {
                    ![&presets::TYPES[..], &presets::GENRES, &presets::STYLES]
                        .iter()
                        .any(|g| g.contains(&t.as_str()))
                })
                .cloned()
                .collect(),
        ]);
        let mut e = Entry::new(
            LiveItem {
                kind: PRESET,
                index: i as i32,
                name: p.name.as_str().into(),
                r#type: if p.from_plugin {
                    tr_str!("Plugin preset")
                } else {
                    tr_str!("Preset")
                }
                .into(),
                maker: p.instrument_name.as_str().into(),
                tint,
                ..LiveItem::default()
            },
            cat,
            facets,
        );
        // Its own name and tags: a search for its instrument finds the
        // instrument, not every preset under it.
        e.text = format!("{} {}", p.name, p.tags.join(" ")).to_lowercase();
        e.parent = parent;
        presets.push(e);
    }
    out.extend(presets);
    for e in &mut out {
        let key = recent_key(s, e.item.kind, e.item.index);
        e.item.starred = key.as_ref().is_some_and(|k| s.starred.contains(k));
        e.recent = key.and_then(|k| s.recent.iter().position(|r| *r == k));
        // The row's tags, for the bar under the list: its kind and maker,
        // then a preset's sound types, genres, styles and characters.
        let mut tags: Vec<SharedString> = Vec::new();
        for (f, values) in e.facets.iter().enumerate() {
            if f == F_FORMAT || (e.item.kind == PRESET && f < ITEM_FACETS) {
                continue;
            }
            for v in values {
                if !tags.iter().any(|t| t.as_str() == v) {
                    tags.push(v.as_str().into());
                }
            }
        }
        e.item.tags = ModelRc::new(VecModel::from(tags));
    }
    out
}

/// The order a menu's values come in: the tag lists' own for tags and
/// kinds, name order for the rest.
fn value_order(facet: usize) -> Vec<String> {
    let own = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
    match facet {
        F_KIND => KINDS
            .iter()
            .map(|k| translate_str(k).to_string())
            .chain(FX_KINDS.iter().map(|k| translate_here("effects", k)))
            .collect(),
        F_TYPE => own(&presets::TYPES),
        SUBTYPE => presets::subtypes().map(str::to_string).collect(),
        F_GENRE => own(&presets::GENRES),
        F_STYLE => own(&presets::STYLES),
        F_CHARACTER => own(&presets::CHARACTERS),
        _ => Vec::new(),
    }
}

/// One menu: its values with how many rows have each, given the search,
/// the category and every other menu's picks, and whether each is picked.
struct Facet {
    name: &'static str,
    values: Vec<(String, usize, bool)>,
}

/// What the column shows: its rows (an instrument's presets under it while
/// open), the menus over them, how many presets show, and how many things
/// each category holds.
struct Listing {
    rows: Vec<LiveItem>,
    facets: Vec<Facet>,
    presets: usize,
    counts: [usize; CATEGORIES],
}

/// Whether a collection lists things flat (presets beside instruments)
/// rather than presets under their instrument.
fn flat(category: i32) -> bool {
    category == CAT_FAVORITES || category == CAT_RECENT
}

/// The rows to list and the menus over them. Picks in one menu are any-of;
/// menus narrow each other. The item menus narrow the rows; the preset
/// menus narrow the presets, and a row only shows with a preset that fits.
/// Searching or picking a preset menu opens the rows with presets that fit.
fn filtered(s: &State) -> Listing {
    let all = entries(s);
    let pick = |f: usize| s.picks.get(f).filter(|p| !p.is_empty());
    let words: Vec<String> = s.search.split_whitespace().map(str::to_lowercase).collect();
    let text_ok = |e: &Entry| words.iter().all(|w| e.text.contains(w.as_str()));
    let fits = |e: &Entry, from: usize, to: usize, skip: Option<usize>| {
        (from..to).all(|f| {
            Some(f) == skip || pick(f).is_none_or(|p| e.facets[f].iter().any(|v| p.contains(v)))
        })
    };
    let in_cat = |e: &Entry| match s.category {
        CAT_FAVORITES => e.item.starred,
        CAT_RECENT => e.recent.is_some(),
        CAT_ALL => true,
        c => e.cat == c,
    };
    let mut counts = [0; CATEGORIES];
    for e in &all {
        if e.item.starred {
            counts[CAT_FAVORITES as usize] += 1;
        }
        if e.recent.is_some() {
            counts[CAT_RECENT as usize] += 1;
        }
        if e.parent.is_none() && e.item.kind != PRESET {
            counts[CAT_ALL as usize] += 1;
            counts[e.cat as usize] += 1;
        }
    }
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); all.len()];
    for (i, e) in all.iter().enumerate() {
        if let Some(p) = e.parent {
            children[p].push(i);
        }
    }
    for list in &mut children {
        list.sort_by_cached_key(|&c| all[c].item.name.to_lowercase());
    }
    let preset_filter = (ITEM_FACETS..FACETS.len()).any(|f| pick(f).is_some());
    let narrowing = preset_filter || !words.is_empty();
    let child_ok =
        |c: &Entry, skip: Option<usize>| fits(c, ITEM_FACETS, FACETS.len(), skip) && text_ok(c);
    let parent_ok = |i: usize, skip: Option<usize>| {
        let e = &all[i];
        fits(e, 0, ITEM_FACETS, skip)
            && (!narrowing
                || (!preset_filter && text_ok(e))
                || children[i].iter().any(|&c| child_ok(&all[c], skip)))
    };
    let mut rows = Vec::new();
    let mut shown_presets = 0;
    let mut facet_rows: Vec<(usize, bool)> = Vec::new();
    if flat(s.category) {
        let mut kept: Vec<&Entry> = all
            .iter()
            .filter(|e| in_cat(e) && text_ok(e) && fits(e, 0, FACETS.len(), None))
            .collect();
        if s.category == CAT_RECENT {
            kept.sort_by_key(|e| e.recent);
        }
        rows = kept.into_iter().map(|e| e.item.clone()).collect();
    } else {
        for i in 0..all.len() {
            let e = &all[i];
            if e.parent.is_some() || e.item.kind == PRESET || !in_cat(e) || !parent_ok(i, None) {
                continue;
            }
            let mut item = e.item.clone();
            let fitting: Vec<usize> = children[i]
                .iter()
                .copied()
                .filter(|&c| {
                    let c = &all[c];
                    fits(c, ITEM_FACETS, FACETS.len(), None)
                        && (words.is_empty() || text_ok(c) || (!preset_filter && text_ok(e)))
                })
                .collect();
            let auto_open = narrowing && children[i].iter().any(|&c| child_ok(&all[c], None));
            let open = !fitting.is_empty() && (s.expanded.contains(&e.open_key) != auto_open);
            item.expand = if children[i].is_empty() {
                0
            } else if open {
                2
            } else {
                1
            };
            rows.push(item);
            if open {
                shown_presets += fitting.len();
                rows.extend(fitting.into_iter().map(|c| LiveItem {
                    depth: 1,
                    ..all[c].item.clone()
                }));
            }
        }
    }
    // The menus' counts: the rows for the item menus, the presets for the
    // preset menus.
    if flat(s.category) {
        facet_rows.extend(
            all.iter()
                .enumerate()
                .filter(|(_, e)| in_cat(e) && text_ok(e))
                .map(|(i, _)| (i, true)),
        );
    }
    let facets = FACETS
        .iter()
        .enumerate()
        .map(|(f, &name)| {
            let mut counts: Vec<(String, usize)> = Vec::new();
            let mut add = |e: &Entry| {
                let mut seen: Vec<&String> = Vec::new();
                for v in &e.facets[f] {
                    if seen.contains(&v) {
                        continue;
                    }
                    seen.push(v);
                    match counts.iter_mut().find(|(x, _)| x == v) {
                        Some((_, n)) => *n += 1,
                        None => counts.push((v.clone(), 1)),
                    }
                }
            };
            if flat(s.category) {
                for &(i, _) in &facet_rows {
                    if fits(&all[i], 0, FACETS.len(), Some(f)) {
                        add(&all[i]);
                    }
                }
            } else if f < ITEM_FACETS {
                for (i, e) in all.iter().enumerate() {
                    if e.parent.is_none()
                        && e.item.kind != PRESET
                        && in_cat(e)
                        && parent_ok(i, Some(f))
                    {
                        add(e);
                    }
                }
            } else {
                for e in &all {
                    let Some(p) = e.parent else { continue };
                    let parent = &all[p];
                    if in_cat(parent) && fits(parent, 0, ITEM_FACETS, None) && child_ok(e, Some(f))
                    {
                        add(e);
                    }
                }
            }
            // A pick that matches nothing now stays, to be unpicked.
            for p in s.picks.get(f).into_iter().flatten() {
                if !counts.iter().any(|(x, _)| x == p) {
                    counts.push((p.clone(), 0));
                }
            }
            let order = value_order(f);
            counts.sort_by_cached_key(|(v, _)| {
                (
                    order.iter().position(|o| o == v).unwrap_or(order.len()),
                    v.to_lowercase(),
                )
            });
            let picked = |v: &String| s.picks.get(f).is_some_and(|p| p.contains(v));
            Facet {
                name,
                values: counts
                    .into_iter()
                    .map(|(v, n)| {
                        let on = picked(&v);
                        (v, n, on)
                    })
                    .collect(),
            }
        })
        .collect();
    Listing {
        rows,
        facets,
        presets: shown_presets,
        counts,
    }
}

/// How wide the column's chips may run before the next line: the list
/// beside the categories, less its padding.
const CHIP_LINE: f32 = 196.0;

/// A chip's width as the column draws it: 11 px text, 6 px each side, 3 px
/// apart. An estimate, so a line breaks a little early rather than late.
fn chip_width(text: &str) -> f32 {
    text.chars().count() as f32 * 6.2 + 12.0 + 3.0
}

/// A filter menu's button text: its name, with its one pick ("Maker:
/// Arturia") or how many are picked ("Genre (3)").
fn menu_label(name: &str, picks: &[JamChip]) -> String {
    match picks {
        [] => name.to_string(),
        [one] => format!("{name}: {}", one.name),
        more => format!("{name} ({})", more.len()),
    }
}

/// A menu button's width as the column draws it: 11 px text, the arrow,
/// 6 px each side, 4 px apart. An estimate, breaking a little early.
fn menu_width(label: &str) -> f32 {
    label.chars().count() as f32 * 6.2 + 12.0 + 12.0 + 4.0
}

/// The shown menus' buttons, by index in `facets`, broken into lines that
/// fit the column (a long one-pick label is cut to fit).
fn menu_lines(facets: &[JamFacet]) -> Vec<JamMenuLine> {
    let mut lines: Vec<Vec<i32>> = Vec::new();
    let mut width = CHIP_LINE;
    for (f, facet) in facets.iter().enumerate().filter(|(_, m)| m.shown) {
        let w = menu_width(&facet.label).min(CHIP_LINE);
        if width + w > CHIP_LINE {
            lines.push(Vec::new());
            width = 0.0;
        }
        width += w;
        if let Some(line) = lines.last_mut() {
            line.push(f as i32);
        }
    }
    lines
        .into_iter()
        .map(|menus| JamMenuLine {
            facets: ModelRc::new(VecModel::from(menus)),
        })
        .collect()
}

/// Breaks menu `facet`'s chips into lines that fit the column; `sub`
/// lines (sub-types) sit indented.
fn chip_lines(values: &[(String, usize, bool)], facet: usize, sub: bool) -> Vec<JamLine> {
    let room = if sub {
        CHIP_LINE - SUB_INDENT
    } else {
        CHIP_LINE
    };
    let mut lines: Vec<Vec<JamChip>> = Vec::new();
    let mut width = room;
    for (name, count, on) in values {
        let w = chip_width(name);
        if width + w > room {
            lines.push(Vec::new());
            width = 0.0;
        }
        width += w;
        if let Some(line) = lines.last_mut() {
            line.push(JamChip {
                name: name.as_str().into(),
                count: *count as i32,
                on: *on,
                facet: facet as i32,
            });
        }
    }
    lines
        .into_iter()
        .map(|chips| JamLine {
            chips: ModelRc::new(VecModel::from(chips)),
            sub,
        })
        .collect()
}

/// How far sub-type lines sit in (`JamLine.sub`).
const SUB_INDENT: f32 = 12.0;

/// Takes off picked sub-types whose type is no longer picked (one no type
/// lists, a user's own, stays while any type is picked).
fn keep_subtypes(s: &mut State) {
    let types = s.picks.get(F_TYPE).cloned().unwrap_or_default();
    if let Some(subs) = s.picks.get_mut(SUBTYPE) {
        subs.retain(|sub| {
            !types.is_empty()
                && presets::SUBTYPES
                    .iter()
                    .find(|(_, list)| list.contains(&sub.as_str()))
                    .is_none_or(|(t, _)| types.contains(*t))
        });
    }
}

/// What the count line calls `n` of what a category lists.
fn count_text(category: i32, n: usize, presets: usize) -> String {
    let rows = n - presets;
    let mut text = match category {
        CAT_INSTRUMENTS => trn!("{} instrument", "{} instruments", rows),
        CAT_DRUMS => trn!("{} drum instrument", "{} drum instruments", rows),
        CAT_AUDIO_FX | CAT_MIDI_FX => trn!("{} effect", "{} effects", rows),
        _ => trn!("{} item", "{} items", rows),
    };
    if presets > 0 {
        text += " · ";
        text += &trn!("{} preset", "{} presets", presets);
    }
    text
}

/// Shows the column and the list again from the state.
pub(crate) fn refresh(app: &AppWindow) {
    let ui = app.global::<InstrumentsUi>();
    let found = presets::all();
    STATE.with_borrow_mut(|s| {
        s.presets = found;
        star_liked(s);
        s.picks.resize(FACETS.len(), HashSet::new());
        if s.lang != opendj_i18n::current() {
            s.lang = opendj_i18n::current();
            s.picks[F_KIND].clear();
        }
        let Listing {
            rows,
            facets,
            presets,
            counts,
        } = filtered(s);
        let picked = s.picks.iter().any(|p| !p.is_empty());
        let (empty, page, tab) = if !rows.is_empty() {
            ("", -1, 0)
        } else if picked {
            (
                tr_str!("Nothing has every pick. Clear some filters."),
                -1,
                0,
            )
        } else if !s.search.is_empty() {
            (tr_str!("Nothing matches the search."), -1, 0)
        } else {
            match s.category {
                CAT_FAVORITES => (tr_str!("Nothing starred yet. Click ☆ on a row."), -1, 0),
                CAT_RECENT => (
                    tr_str!("Nothing played yet. What goes onto a deck shows here."),
                    -1,
                    0,
                ),
                CAT_DRUMS => (
                    tr_str!("No drum plugins yet. Tick them in Settings › Instruments & plugins…"),
                    crate::prefs::PLUGINS_PAGE,
                    crate::prefs::PLUGIN_INSTRUMENTS_TAB,
                ),
                _ => ("", -1, 0),
            }
        };
        let count = rows.len();
        let chip = |f: usize, (name, count, on): &(String, usize, bool)| JamChip {
            name: name.as_str().into(),
            count: *count as i32,
            on: *on,
            facet: f as i32,
        };
        let subs: Vec<(String, usize, bool)> = facets
            .get(SUBTYPE)
            .map(|f| f.values.clone())
            .unwrap_or_default();
        let types_picked = s.picks.get(F_TYPE).is_some_and(|p| !p.is_empty());
        let facets: Vec<JamFacet> = facets
            .iter()
            .enumerate()
            .map(|(f, facet)| {
                let mut picks: Vec<JamChip> = facet
                    .values
                    .iter()
                    .filter(|v| v.2)
                    .map(|v| chip(f, v))
                    .collect();
                let mut lines = chip_lines(&facet.values, f, false);
                if f == F_TYPE {
                    picks.extend(subs.iter().filter(|v| v.2).map(|v| chip(SUBTYPE, v)));
                    if types_picked {
                        lines.extend(chip_lines(&subs, SUBTYPE, true));
                    }
                }
                JamFacet {
                    label: menu_label(&translate_here("instruments", facet.name), &picks).into(),
                    name: translate_here("instruments", facet.name).into(),
                    shown: !facet.values.is_empty() && f != SUBTYPE,
                    open: s.open_facets.contains(&f),
                    picked: picks.len() as i32,
                    picks: ModelRc::new(VecModel::from(picks)),
                    lines: ModelRc::new(VecModel::from(lines)),
                }
            })
            .collect();
        ui.set_rows(ModelRc::new(VecModel::from(rows)));
        ui.set_menu_lines(ModelRc::new(VecModel::from(menu_lines(&facets))));
        ui.set_facets(ModelRc::new(VecModel::from(facets)));
        ui.set_category(s.category);
        ui.set_category_counts(ModelRc::new(VecModel::from(
            counts.iter().map(|&n| n as i32).collect::<Vec<_>>(),
        )));
        ui.set_count_text(count_text(s.category, count, presets).into());
        ui.set_filtered(picked);
        ui.set_empty_text(empty.into());
        ui.set_empty_page(page);
        ui.set_empty_tab(tab);
    });
}

/// Shows on the inputs' tiles and live decks where each input comes from,
/// from the engine's input states ("M4 · In 3 · 44.1 kHz"): the device and
/// channels only, or nothing for an input that isn't recording. The
/// Mixer's line, after the inputs', sums up its strips (see [`mixer_route`]).
///
/// `clock` is the engine's status (the main output's device first): a
/// strip on another interface runs on its own clock.
pub fn show_routes(app: &AppWindow, status: &[String], clock: &str) {
    let mut routes: Vec<String> = status.iter().map(|s| route(s)).collect();
    let mixer = mixer_route(&routes);
    // The Mixer's line takes the Session's place (no deck plays the
    // Session by itself); the instruments after it keep theirs.
    if routes.len() <= MIXER_ROUTE {
        routes.resize(MIXER_ROUTE + 1, String::new());
    }
    routes[MIXER_ROUTE] = mixer;
    let shown: Vec<SharedString> = routes.iter().map(|r| r.as_str().into()).collect();
    let ui = app.global::<InstrumentsUi>();
    ui.set_routes(ModelRc::new(VecModel::from(shown)));
    ui.set_strips(ModelRc::new(VecModel::from(strips(
        status,
        &settings::mixer_names(),
        &settings::mixer_colors(),
        clock_device(clock),
    ))));
    ui.set_mixer_groove(
        inputs::AUXILIARIES
            .iter()
            .any(|&i| status.get(i).is_some_and(|s| s == inputs::GROOVE_BOX)),
    );
    STATE.with_borrow_mut(|s| s.routes = routes);
    refresh(app);
}

/// The Mixer's channels from the engine's input states: each aux input
/// that has a device, working or not, under the name given it ("Ch N"
/// until renamed), marked when its interface isn't `clock`'s (the main
/// output's device, "" when there is none).
fn strips(status: &[String], names: &[String], colors: &[i32], clock: &str) -> Vec<MixerStripInfo> {
    inputs::AUXILIARIES
        .iter()
        .enumerate()
        .filter_map(|(n, &i)| {
            let status = status.get(i).filter(|s| !s.is_empty())?;
            let route = route(status);
            let mut parts = route.split(" · ");
            let device = parts.next().unwrap_or_default();
            let channels = parts.next().map(channels).unwrap_or_default();
            // The Mixer deck's own Groove Box: no interface, no clock.
            let groove = device == inputs::GROOVE_BOX;
            Some(MixerStripInfo {
                number: n as i32 + 1,
                name: names
                    .get(n)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map_or_else(
                        || {
                            if groove {
                                "Groove".to_string()
                            } else {
                                tr!("Ch {}", n + 1)
                            }
                        },
                        String::from,
                    )
                    .into(),
                channels: channels.as_str().into(),
                stereo: channels.contains('/'),
                own_clock: !groove && !route.is_empty() && !clock.is_empty() && device != clock,
                group: format!("[Auxiliary{}]", n + 1).into(),
                badge: (n + 1).to_string().into(),
                on_key: "main_mix".into(),
                aux: true,
                color: colors.get(n).copied().unwrap_or(-1),
                view: if groove { 2 } else { 0 },
                problem: if route.is_empty() {
                    status.as_str()
                } else {
                    ""
                }
                .into(),
            })
        })
        .collect()
}

/// A strip's channels as its input box shows them: "In 3" is "3", "In 1 &
/// 2" is "1/2".
fn channels(label: &str) -> String {
    label.trim_start_matches("In ").replace(" & ", "/")
}

/// The Mixer's line from the inputs' routes: the interfaces its strips
/// come from and how many there are ("M4 · 3 inputs"), or "" with none.
fn mixer_route(routes: &[String]) -> String {
    let mut devices: Vec<&str> = Vec::new();
    let mut count = 0;
    for route in inputs::AUXILIARIES.iter().filter_map(|&i| routes.get(i)) {
        if let Some(device) = route.split(" · ").next().filter(|_| !route.is_empty()) {
            count += 1;
            if !devices.contains(&device) {
                devices.push(device);
            }
        }
    }
    match count {
        0 => String::new(),
        1 => format!("{} · 1 input", devices[0]),
        n => format!("{} · {n} inputs", devices.join(", ")),
    }
}

/// The main output's device from the engine's status ("M4 · 48 kHz · …"),
/// or "" when it isn't playing ("No audio output", "M4 went away").
pub fn clock_device(status: &str) -> &str {
    match status.split_once(" · ") {
        Some((device, rest)) if rest.contains(" kHz") => device,
        _ => "",
    }
}

/// "M4 · In 3" from an open input's state; "" from anything else (not set
/// up, or an error).
fn route(status: &str) -> String {
    if status == inputs::GROOVE_BOX {
        return status.to_string();
    }
    let parts: Vec<&str> = status.split(" · ").collect();
    match parts.iter().position(|p| p.ends_with(" kHz")) {
        Some(k) if k > 0 => parts[..k].join(" · "),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::Model;

    #[test]
    fn bend_and_mod_wheel_are_midi() {
        assert_eq!(bend_message(0.0), [0xe0, 0x00, 0x40]);
        assert_eq!(bend_message(-1.0), [0xe0, 0, 0]);
        assert_eq!(bend_message(1.0), [0xe0, 0x7f, 0x7f]);
        assert_eq!(modwheel_message(1.0), [0xb0, 1, 127]);
        assert_eq!(modwheel_message(0.0), [0xb0, 1, 0]);
    }

    #[test]
    fn an_instrument_keeps_its_own_color_and_never_the_grey() {
        let key = "clap:/x/Acid V.clap#com.arturia.acid";
        assert_eq!(own_color(key), own_color(key));
        for k in ["a", "b", "au:aumu", "vst3:/y.vst3#1", key] {
            assert!((0..PALETTE as i32 - 1).contains(&own_color(k)));
        }
    }

    #[test]
    fn payloads_read_back_as_their_items() {
        assert_eq!(parse(&payload(1, 2)), Some(100_002));
        assert_eq!(parse(&payload(2, 0)), Some(200_000));
        assert_eq!(parse(&payload(MIXER, 0)), Some(700_000));
        assert_eq!(parse(&payload(REMIX, 0)), Some(800_000));
        assert_eq!(parse(&payload(HARDWARE, 1)), Some(900_001));
        assert_eq!(parse("opendj-row:3"), None);
        assert_eq!(parse(&payload(GUITAR, 0)), Some(1_300_000));
        assert_eq!(parse(&payload(SESSION_TRACK, 2)), Some(1_400_002));
        assert_eq!(parse(&payload(SESSION_MIX, 0)), Some(1_500_000));
        // Preset libraries run to thousands: the 4,321st still drops.
        assert_eq!(parse(&payload(PRESET, 4321)), Some(504_321));
        assert_eq!(parse(&payload(PRESET, ITEM)), None);
        assert_eq!(parse("opendj-live:11:0"), None);
        assert_eq!(parse("opendj-live:1:x"), None);
    }

    /// The kind is matched by the tint and the Drums category, so it stays
    /// the English word; the row translates it where it is shown.
    #[test]
    fn a_plugin_kind_is_the_same_in_every_language() {
        let drums = Plugin {
            key: "clap:kit".into(),
            base: "Kit".into(),
            maker: "M".into(),
            format: "CLAP",
            kind: plugin_kind(&["Drum-Machine".to_string()]),
        };
        assert_eq!(drums.kind, "Drums");
        assert_eq!(plugin_tint(&drums), TINT_DRUMS);
        assert_eq!(plugin_kind(&["sampler".to_string()]), "Sampler");
    }

    fn state(category: i32) -> State {
        let plugin = |name: &str, maker: &str, kind: &'static str| Plugin {
            key: format!("clap:{name}"),
            base: name.into(),
            maker: maker.into(),
            format: "CLAP",
            kind,
        };
        let preset = |name: &str, instrument: &str, instrument_name: &str, tags: &[&str]| Preset {
            name: name.into(),
            instrument: instrument.into(),
            instrument_name: instrument_name.into(),
            path: format!("/p/{name}.json").into(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            from_plugin: false,
            ..Preset::default()
        };
        State {
            plugins: vec![
                plugin("Acid V", "Arturia", "Synth"),
                plugin("Vital", "Vital Audio", "Synth"),
                plugin("Jun-6 V", "arturia", "Synth"),
                plugin("Drumlab", "", "Drums"),
            ],
            routes: vec![
                "".into(),
                "M4 · In 3".into(),
                "".into(),
                "M4 · In 4".into(),
                "".into(),
            ],
            presets: vec![
                preset("Four Floor", GROOVE, "Groove Box", &["Drums"]),
                preset(
                    "Ambient Ebow",
                    "clap:Jun-6 V",
                    "Jun-6 V",
                    &["Pad", "Evolving"],
                ),
                Preset {
                    arturia_subtype: "Bright Pad".into(),
                    ..preset("Warm Glass", "clap:Vital", "Vital", &["Pad", "Warm"])
                },
                Preset {
                    from_plugin: true,
                    // An older tag, as presets.rs reads it now.
                    ..preset(
                        "Factory Brass",
                        "clap:Jun-6 V",
                        "Jun-6 V",
                        &["Brass & Winds"],
                    )
                },
            ],
            effects: vec![Effect {
                key: "clap:Room".into(),
                name: "Room".into(),
                maker: "Valhalla".into(),
                format: "CLAP".into(),
            }],
            category,
            ..State::default()
        }
    }

    fn names(s: &State) -> Vec<String> {
        filtered(s)
            .rows
            .iter()
            .map(|r| r.name.to_string())
            .collect()
    }

    fn facet<'a>(facets: &'a [Facet], name: &str) -> &'a Facet {
        facets.iter().find(|f| f.name == name).unwrap()
    }

    fn pick(s: &mut State, facet: &str, value: &str) {
        let f = FACETS.iter().position(|n| *n == facet).unwrap();
        s.picks.resize(FACETS.len(), HashSet::new());
        s.picks[f].insert(value.into());
    }

    fn open(s: &mut State, key: &str) {
        s.expanded.insert(key.into());
    }

    #[test]
    fn instruments_list_built_in_plugins_and_inputs() {
        let mut s = state(CAT_INSTRUMENTS);
        assert_eq!(
            names(&s),
            [
                "Looper",
                "Remix",
                "Guitar",
                "Acid V",
                "Vital",
                "Jun-6 V",
                "Microphone",
                "Mixer"
            ]
        );
        let rows = filtered(&s).rows;
        assert_eq!(rows[2].kind, GUITAR);
        assert_eq!(rows[6].problem, "No input picked");
        assert_eq!(rows[7].problem, "No inputs picked");
        // Makers match whatever their case.
        let listing = filtered(&s);
        let makers: Vec<&str> = facet(&listing.facets, "Maker")
            .values
            .iter()
            .map(|(v, _, _)| v.as_str())
            .collect();
        assert_eq!(makers, ["Arturia", "arturia", "openDJ", "Vital Audio"]);
        s.search = "vital".into();
        assert_eq!(names(&s), ["Vital"]);
    }

    #[test]
    fn drums_list_the_groove_box_and_drum_plugins() {
        let s = state(CAT_DRUMS);
        assert_eq!(names(&s), ["Groove Box", "Drumlab"]);
        let rows = filtered(&s).rows;
        assert_eq!(rows[1].tint, TINT_DRUMS);
        // The Groove Box has a preset to open; Drumlab none.
        assert_eq!((rows[0].expand, rows[1].expand), (1, 0));
    }

    #[test]
    fn tracks_take_plugins_and_effects() {
        assert_eq!(
            parse_for_track(&payload(PLUGIN, 3)),
            Some(2 * TRACK_ITEM + 3)
        );
        assert_eq!(parse_for_track(&payload(MIDI_FX, 0)), Some(12 * TRACK_ITEM));
        assert_eq!(parse_for_track(&payload(KIT, 0)), None, "a deck's");
        let reverb = session_effects()
            .iter()
            .position(|n| *n == "Reverb")
            .unwrap();
        let d = track_device(FX * TRACK_ITEM + reverb as i32).unwrap();
        // Decks have a Reverb too: it drops onto a deck FX slot.
        assert_eq!(deck_effect(&payload(FX, reverb as i32)), Some(2));
        assert_eq!(deck_effect(&payload(PLUGIN, 0)), None, "an instrument");
        assert!(d.builtin.is_some() && d.plugin.is_none());
        let arp = midi_effects()
            .iter()
            .position(|n| *n == "Arpeggiator")
            .unwrap();
        let d = track_device(MIDI_FX * TRACK_ITEM + arp as i32).unwrap();
        assert!(opendj_studio_engine::control::is_midi_effect(&d));
        let d = plugin_device("vst3:/p/Synth.vst3#ABCD", "Synth", "Me", "VST3", true).unwrap();
        let p = d.plugin.unwrap();
        assert!(p.instrument);
        assert_eq!(
            p.format,
            PluginFormat::Vst3File {
                file: "/p/Synth.vst3".into(),
                id: "ABCD".into()
            }
        );
        let d = plugin_device("au:aufx:abcd:Vend", "Verb", "Vend", "AU", false).unwrap();
        assert_eq!(
            d.plugin.unwrap().format,
            PluginFormat::Au("aufx:abcd:Vend".into())
        );
        assert!(plugin_device("pd:/x.pd", "x", "", "Pd", false).is_none());
    }

    #[test]
    fn effects_have_categories_of_their_own() {
        let s = state(CAT_AUDIO_FX);
        let list = names(&s);
        assert!(list.contains(&"Reverb".to_string()));
        assert!(list.contains(&"Room".to_string()));
        assert!(
            !list.contains(&"Simpler".to_string()),
            "an instrument, not an effect"
        );
        assert_eq!(filtered(&s).rows.last().unwrap().format, "CLAP");
        let s = state(CAT_MIDI_FX);
        assert!(names(&s).contains(&"Arpeggiator".to_string()));
        // Decks take none of them.
        assert_eq!(parse(&payload(FX, 0)), None);
        assert_eq!(parse(&payload(MIDI_FX, 0)), None);
        let counts = filtered(&s).counts;
        assert_eq!(counts[CAT_DRUMS as usize], 2);
        assert_eq!(
            counts[CAT_ALL as usize],
            counts[2..].iter().skip(1).sum::<usize>(),
            "All holds every category"
        );
    }

    #[test]
    fn hardware_synths_list_with_the_instruments_under_their_own_kind() {
        let mut s = state(CAT_INSTRUMENTS);
        s.synths = vec![
            Synth {
                id: "arturia-microfreak".into(),
                name: "MicroFreak".into(),
                maker: "Arturia".into(),
                plugged_in: true,
            },
            Synth {
                id: "moog-messenger".into(),
                name: "Messenger".into(),
                maker: "Moog".into(),
                plugged_in: false,
            },
        ];
        pick(&mut s, "Kind", "Hardware synths");
        assert_eq!(names(&s), ["MicroFreak", "Messenger"]);
        let rows = filtered(&s).rows;
        assert_eq!(rows[0].problem, "");
        assert_eq!(rows[1].problem, "Not plugged in");
        assert_eq!(rows[0].kind * ITEM + rows[0].index, 900_000);
        assert_eq!(
            recent_key(&s, HARDWARE, 1).unwrap(),
            "hardware:moog-messenger"
        );
        assert_eq!(parse(&payload(HARDWARE, 1)), Some(900_001));
    }

    #[test]
    fn presets_open_under_their_instrument_by_name() {
        let mut s = state(CAT_INSTRUMENTS);
        let rows = filtered(&s).rows;
        let jun = rows.iter().position(|r| r.name == "Jun-6 V").unwrap();
        assert_eq!(rows[jun].expand, 1);
        open(&mut s, "clap:Jun-6 V");
        let listing = filtered(&s);
        let rows = &listing.rows;
        assert_eq!(rows[jun].expand, 2);
        assert_eq!(rows[jun + 1].name, "Ambient Ebow");
        assert_eq!(rows[jun + 2].name, "Factory Brass");
        assert_eq!((rows[jun + 1].depth, rows[jun + 1].kind), (1, PRESET));
        assert_eq!(listing.presets, 2);
        assert_eq!(
            count_text(CAT_INSTRUMENTS, rows.len(), 2),
            "8 instruments · 2 presets"
        );
        // A preset's tags for the bar: its own, not its instrument's.
        let tags: Vec<String> = rows[jun + 1].tags.iter().map(|t| t.to_string()).collect();
        assert_eq!(tags, ["Pad", "Evolving"]);
    }

    #[test]
    fn searching_opens_the_instruments_with_presets_that_match() {
        let mut s = state(CAT_INSTRUMENTS);
        s.search = "glass".into();
        assert_eq!(names(&s), ["Vital", "Warm Glass"]);
        // Closed by hand, it stays shut while the search lasts.
        open(&mut s, "clap:Vital");
        assert_eq!(names(&s), ["Vital"]);
    }

    #[test]
    fn filter_menus_narrow_each_other_and_keep_their_tag_order() {
        let mut s = state(CAT_ALL);
        let listing = filtered(&s);
        let types: Vec<(&str, usize)> = facet(&listing.facets, "Sound type")
            .values
            .iter()
            .map(|(v, n, _)| (v.as_str(), *n))
            .collect();
        // TYPES' order, not name order.
        assert_eq!(types, [("Pad", 2), ("Brass & Winds", 1), ("Drums", 1)]);
        pick(&mut s, "Sound type", "Pad");
        assert_eq!(
            names(&s),
            ["Vital", "Warm Glass", "Jun-6 V", "Ambient Ebow"]
        );
        // Two picks in one menu: either.
        pick(&mut s, "Sound type", "Drums");
        assert_eq!(
            names(&s),
            [
                "Groove Box",
                "Four Floor",
                "Vital",
                "Warm Glass",
                "Jun-6 V",
                "Ambient Ebow"
            ]
        );
        // Another menu narrows, and its own counts follow the first menu.
        pick(&mut s, "Style", "Warm");
        assert_eq!(names(&s), ["Vital", "Warm Glass"]);
        let facets = filtered(&s).facets;
        // The Sound type menu counts as if nothing were picked in it.
        let pad = facet(&facets, "Sound type")
            .values
            .iter()
            .find(|(v, _, _)| v == "Pad")
            .unwrap();
        assert_eq!((pad.1, pad.2), (1, true));
        // A pick that matches nothing stays, to be taken off.
        let drums = facet(&facets, "Sound type")
            .values
            .iter()
            .find(|(v, _, _)| v == "Drums")
            .unwrap();
        assert_eq!((drums.1, drums.2), (0, true));
        // An instrument menu narrows the rows the presets show under.
        pick(&mut s, "Maker", "Arturia");
        assert!(names(&s).is_empty());
    }

    #[test]
    fn subtypes_show_under_the_picked_types_and_go_with_them() {
        let mut s = state(CAT_ALL);
        let listing = filtered(&s);
        let evolving: Vec<&str> = facet(&listing.facets, "Character")
            .values
            .iter()
            .map(|(v, _, _)| v.as_str())
            .collect();
        assert_eq!(evolving, ["Evolving"], "Warm is a style now");
        pick(&mut s, "Sound type", "Pad");
        pick(&mut s, "Subtype", "Bright Pad");
        assert_eq!(names(&s), ["Vital", "Warm Glass"]);
        // Another type picked keeps it; Pad taken off takes it off too.
        pick(&mut s, "Sound type", "Drums");
        keep_subtypes(&mut s);
        assert!(s.picks[SUBTYPE].contains("Bright Pad"));
        s.picks[F_TYPE].remove("Pad");
        keep_subtypes(&mut s);
        assert!(s.picks[SUBTYPE].is_empty());
        assert_eq!(names(&s), ["Groove Box", "Four Floor"]);
    }

    #[test]
    fn a_plugin_in_two_formats_shows_once_in_the_format_picked() {
        let mut s = state(CAT_INSTRUMENTS);
        s.plugins.push(Plugin {
            key: "vst3:Vital".into(),
            format: "VST3",
            ..Plugin {
                key: String::new(),
                base: "Vital".into(),
                maker: "Vital Audio".into(),
                format: "",
                kind: "Synth",
            }
        });
        let groups = plugin_groups(&s);
        let vital = groups.iter().find(|g| g.len() == 2).unwrap();
        assert_eq!(vital, &vec![1, 4]);
        assert_eq!(shown_of(&s, vital, "VST3"), 4, "the preferred format");
        assert_eq!(shown_of(&s, vital, "AU"), 1, "else the first");
        s.formats.insert("Vital".into(), "CLAP".into());
        assert_eq!(shown_of(&s, vital, "VST3"), 1, "the one picked on its row");
    }

    #[test]
    fn recent_lists_what_went_onto_a_deck_newest_first() {
        let mut s = state(CAT_RECENT);
        assert!(names(&s).is_empty(), "nothing went onto a deck yet");
        for (kind, i) in [(PRESET, 3), (PLUGIN, 1), (PRESET, 1)] {
            let key = recent_key(&s, kind, i).unwrap();
            remember(&mut s.recent, key);
        }
        assert_eq!(names(&s), ["Ambient Ebow", "Vital", "Factory Brass"]);
        assert!(filtered(&s).rows.iter().all(|r| r.depth == 0), "flat");
    }

    #[test]
    fn favorites_list_starred_things_of_every_kind() {
        let mut s = state(CAT_FAVORITES);
        s.starred.insert(recent_key(&s, PRESET, 2).unwrap());
        s.starred.insert(recent_key(&s, FX_PLUGIN, 0).unwrap());
        assert_eq!(names(&s), ["Room", "Warm Glass"]);
        assert_eq!(filtered(&s).counts[CAT_FAVORITES as usize], 2);
        s.category = CAT_INSTRUMENTS;
        open(&mut s, "clap:Vital");
        let rows = filtered(&s).rows;
        assert!(
            rows.iter()
                .find(|r| r.name == "Warm Glass")
                .unwrap()
                .starred
        );
    }

    #[test]
    fn chips_break_into_lines_that_fit() {
        let values: Vec<(String, usize, bool)> = presets::TYPES
            .iter()
            .chain(presets::CHARACTERS.iter())
            .map(|v| (v.to_string(), 1, false))
            .collect();
        let lines = chip_lines(&values, 0, false);
        assert!(lines.len() > 1);
        for line in &lines {
            let width: f32 = line.chips.iter().map(|c| chip_width(&c.name)).sum();
            assert!(width <= CHIP_LINE);
        }
        assert_eq!(
            lines.iter().map(|l| l.chips.row_count()).sum::<usize>(),
            values.len()
        );
    }

    #[test]
    fn the_mixer_sums_up_its_strips_interfaces() {
        let mut routes = vec![String::new(); inputs::NUM_INPUTS];
        assert_eq!(mixer_route(&routes), "");
        routes[inputs::AUXILIARY] = "M4 · In 3".into();
        assert_eq!(mixer_route(&routes), "M4 · 1 input");
        routes[inputs::AUXILIARY_3] = "M4 · In 4".into();
        // The mic's and the instrument's routes aren't strips.
        routes[inputs::MICROPHONE] = "MacBook Pro Microphone · In 1".into();
        routes[inputs::INSTRUMENT] = "Plugin".into();
        routes[inputs::AUXILIARIES[7]] = "iPhone · In 1".into();
        assert_eq!(mixer_route(&routes), "M4, iPhone · 3 inputs");
        // Its line sits where a deck's `live_input` less one finds it.
        let mut s = state(CAT_INSTRUMENTS);
        s.routes = routes;
        let mixer = mixer_route(&s.routes);
        s.routes.resize(MIXER_ROUTE, String::new());
        s.routes.push(mixer);
        assert_eq!(s.routes.len(), inputs::MIXER);
        let rows = filtered(&s).rows;
        let row = rows.iter().find(|r| r.name == "Mixer").unwrap();
        assert_eq!(
            (row.maker.as_str(), row.problem.as_str()),
            ("M4, iPhone · 3 inputs", "")
        );
    }

    #[test]
    fn strips_are_the_aux_inputs_with_a_device() {
        let mut status = vec![String::new(); inputs::NUM_INPUTS];
        status[inputs::MICROPHONE] = "MacBook Pro Microphone · In 1 · 48 kHz".into();
        status[inputs::AUXILIARY] = "M4 · In 1 & 2 · 48 kHz".into();
        status[inputs::AUXILIARIES[4]] = "M4 · In 3 · 48 kHz".into();
        status[inputs::AUXILIARIES[7]] = "iPhone is not connected".into();
        status[inputs::AUXILIARIES[2]] = "iPhone · In 1 · 48 kHz".into();
        status[inputs::AUXILIARIES[5]] = inputs::GROOVE_BOX.into();
        let mut names = vec![String::new(); 8];
        names[4] = "Vocals".into();
        let clock = clock_device("M4 · 48 kHz · 256 samples (5.3 ms)");
        let shown: Vec<(i32, String, String, bool, String)> = strips(&status, &names, &[], clock)
            .into_iter()
            .map(|s| {
                let (name, channels, problem) =
                    (s.name.into(), s.channels.into(), s.problem.into());
                (s.number, name, channels, s.own_clock, problem)
            })
            .collect();
        assert_eq!(
            shown,
            [
                (1, "Ch 1".into(), "1/2".into(), false, "".into()),
                (3, "Ch 3".into(), "1".into(), true, "".into()),
                (5, "Vocals".into(), "3".into(), false, "".into()),
                // The Mixer deck's Groove Box: no channels, no clock.
                (6, "Groove".into(), "".into(), false, "".into()),
                (
                    8,
                    "Ch 8".into(),
                    "".into(),
                    false,
                    "iPhone is not connected".into()
                ),
            ]
        );
        // No main output: nothing to drift from.
        assert!(
            strips(&status, &names, &[], clock_device("No audio output"))
                .iter()
                .all(|s| !s.own_clock)
        );
    }

    #[test]
    fn recently_played_keeps_what_went_on_a_deck_newest_first() {
        let mut s = state(CAT_INSTRUMENTS);
        for (kind, index) in [(PLUGIN, 1), (KIT, 0), (MIC, 0), (PLUGIN, 1)] {
            let key = recent_key(&s, kind, index).unwrap();
            remember(&mut s.recent, key);
        }
        assert_eq!(s.recent, ["plugin:clap:Vital", "input:0", "groove"]);
    }

    #[test]
    fn routes_keep_the_device_and_channels() {
        assert_eq!(route("M4 · In 3 · 44.1 kHz"), "M4 · In 3");
        assert_eq!(
            route("M4 · In 1 & 2 · 48 kHz · silent so far"),
            "M4 · In 1 & 2"
        );
        assert_eq!(route(""), "");
        assert_eq!(route("M4 unavailable"), "");
        assert_eq!(route("M4 can't record In 3 at 44.1 kHz"), "");
    }

    #[test]
    fn filter_menus_are_buttons_on_lines_that_fit() {
        let chip = |name: &str| JamChip {
            name: name.into(),
            count: 1,
            on: true,
            facet: 0,
        };
        assert_eq!(menu_label("Maker", &[]), "Maker");
        assert_eq!(menu_label("Maker", &[chip("Arturia")]), "Maker: Arturia");
        assert_eq!(
            menu_label("Genre", &[chip("House"), chip("Ambient")]),
            "Genre (2)"
        );
        let menu = |name: &str, shown: bool| JamFacet {
            name: name.into(),
            label: name.into(),
            shown,
            ..JamFacet::default()
        };
        let facets: Vec<JamFacet> = [
            "Kind",
            "Maker",
            "Format",
            "Sound type",
            "Subtype",
            "Genre",
            "Style",
            "Character",
        ]
        .iter()
        .map(|n| menu(n, *n != "Subtype"))
        .collect();
        let lines = menu_lines(&facets);
        let shown: Vec<Vec<i32>> = lines.iter().map(|l| l.facets.iter().collect()).collect();
        // 7 rows of 22 px before; at most 3 lines of 20 px now.
        assert!(
            shown.len() <= 3,
            "seven menus fit on three lines: {shown:?}"
        );
        assert!(!shown.concat().contains(&4), "a hidden menu has no button");
        for line in &shown {
            let width: f32 = line
                .iter()
                .map(|&f| menu_width(&facets[f as usize].label))
                .sum();
            assert!(width <= CHIP_LINE);
        }
    }
}

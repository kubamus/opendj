//! Skins (openspec/changes/add-skin-format): the skins in `<config>/Skins`,
//! folders and `.opendjskin` zips, and the one chosen for each appearance,
//! saved as `skin_dark`, `skin_light`, `skin_hc_dark` and `skin_hc_light` =
//! `{"id": …, "scheme": …}`. No Dark or Light choice is the built-in look;
//! no high-contrast choice is the same as Dark or Light, and the id
//! `builtin` picks the built-in look there.
//!
//! The folder is read at start and again (on another thread, only the skins
//! that changed) whenever the window regains focus,
//! so an edited scheme shows without a restart. A chosen skin that's gone,
//! or a scheme whose base doesn't match the appearance, leaves the built-in
//! Dark or Light.
//!
//! Settings › Appearance › Theme shows the four choices, each drawn small
//! in its colours, the skins found, and My tweaks (`Skins/my-tweaks.toml`,
//! see `opendj_skin::Tweaks`): brightness, contrast and tint sliders and
//! the values changed, for every skin or the one in use (SkinsUi in
//! skins.slint).

use opendj_i18n::{tr, tr_static, tr_static_in};
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::SystemTime;

use opendj_skin::{Overrides, Skin, Tweak, Tweaks};
use serde_json::json;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::{settings, AppWindow, SkinCard, SkinEntry, SkinInspect, SkinLook, SkinSlot, SkinsUi};

/// Safe start: Shift held at launch or `--default-skin`. The built-in look
/// with no tweaks, until the next normal start; the choices are kept.
static SAFE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn safe() -> bool {
    SAFE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether Shift is held now (macOS and Windows; elsewhere unknown).
fn shift_held() -> bool {
    #[cfg(target_os = "macos")]
    {
        objc2_app_kit::NSEvent::modifierFlags_class()
            .contains(objc2_app_kit::NSEventModifierFlags::Shift)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
        // SAFETY: a plain query of the keyboard's state.
        unsafe { GetAsyncKeyState(VK_SHIFT as i32) as u16 & 0x8000 != 0 }
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        false
    }
}

thread_local! {
    /// Every token as last set, in `opendj_skin::NAMES` order, for Inspect.
    static CURRENT: RefCell<Vec<slint::Color>> = const { RefCell::new(Vec::new()) };
    /// The window's picture for Inspect, in physical pixels.
    static SNAPSHOT: RefCell<Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>>> =
        const { RefCell::new(None) };
    /// Which icon draws each pixel of SNAPSHOT (`skin_icons::icon_map`).
    static ICON_MAP: RefCell<Option<Vec<u16>>> = const { RefCell::new(None) };
}

/// The colours set last (Theme tokens in `opendj_skin::NAMES` order).
pub fn current_colors() -> Vec<slint::Color> {
    CURRENT.with_borrow(Clone::clone)
}

/// The colours just set, for Inspect.
pub fn set_current(colors: &[slint::Color]) {
    CURRENT.with_borrow_mut(|c| *c = colors.to_vec());
}

/// The settings keys, in Settings' order: Dark, Light, High contrast dark,
/// High contrast light.
pub const KEYS: [&str; 4] = ["skin_dark", "skin_light", "skin_hc_dark", "skin_hc_light"];
const TITLES: [&str; 4] = [
    tr_static!("Dark"),
    tr_static_in!("theme", "Light"),
    tr_static!("High contrast dark"),
    tr_static!("High contrast light"),
];
const BUILTIN: &str = "builtin";

/// A Settings choice: `None` for no choice (the built-in look, or the same
/// as Dark or Light), else a skin id and scheme name.
type Pick = Option<(String, String)>;

#[derive(Default)]
struct State {
    skins: Vec<Skin>,
    problems: Vec<String>,
    /// What the folder looked like when last read: each entry's path and
    /// change time, so focus changes with nothing new cost one listing.
    stamp: Stamp,
    /// The skins as read, so a rescan reads only the ones that changed.
    cache: opendj_skin::ScanCache,
    /// What each Settings choice picks, per slot.
    options: [Vec<Pick>; 4],
    /// My tweaks, as last read or changed.
    tweaks: Tweaks,
    /// Settings' My tweaks edits this skin's section (true) or `[all]`.
    tweak_this_skin: bool,
    /// The changed values listed in Settings: (section, table, name).
    tweak_rows: Vec<(Option<String>, &'static str, String)>,
    /// A gallery skin shown for now (Get more skins › Preview), over the
    /// choice for its appearance until the preview ends or a choice is
    /// picked; never saved.
    preview: Option<Skin>,
}

/// The tweaks file.
fn tweaks_path() -> Option<PathBuf> {
    dir().map(|d| d.join("my-tweaks.toml"))
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Where skins live: `<config>/Skins`.
pub fn dir() -> Option<PathBuf> {
    settings::config_dir().map(|d| d.join("Skins"))
}

type Stamp = Vec<(PathBuf, Option<SystemTime>)>;

/// Each entry of the folder and its change time (`opendj_skin::changed_at`).
fn stamp(dir: &std::path::Path) -> Stamp {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            let p = e.path();
            let t = opendj_skin::changed_at(&p);
            (p, t)
        })
        .collect();
    v.sort();
    v
}

/// The folder as read, off the window's thread or on it.
struct Read {
    stamp: Stamp,
    skins: Vec<Skin>,
    problems: Vec<String>,
    cache: opendj_skin::ScanCache,
    tweaks: String,
}

/// Reads the folder if it differs from `was` (None: always), reading again
/// only the skins whose files changed since `cache`.
fn read(
    dir: &std::path::Path,
    was: Option<&Stamp>,
    cache: &opendj_skin::ScanCache,
) -> Option<Read> {
    let now = stamp(dir);
    if was.is_some_and(|w| *w == now && !w.is_empty()) {
        return None;
    }
    let (skins, problems, cache) = opendj_skin::scan_with(dir, "opendj", cache);
    let tweaks = std::fs::read_to_string(dir.join("my-tweaks.toml")).unwrap_or_default();
    Some(Read {
        stamp: now,
        skins,
        problems,
        cache,
        tweaks,
    })
}

/// Takes in a folder read; true when there is (or was) a skin to show.
fn take(r: Read) -> bool {
    let Read {
        stamp,
        mut skins,
        mut problems,
        cache,
        tweaks,
    } = r;
    // The samples that come with openDJ, unless a copy of one is there.
    let samples: Vec<_> = opendj_skin::bundled()
        .into_iter()
        .filter(|b| !skins.iter().any(|k| k.id == b.id))
        .collect();
    skins.extend(samples);
    skins.sort_by_key(|k| k.name.to_lowercase());
    let (tweaks, warnings) = opendj_skin::parse_tweaks(&tweaks);
    problems.extend(warnings.into_iter().map(|w| format!("my-tweaks.toml: {w}")));
    for p in problems
        .iter()
        .chain(skins.iter().flat_map(|k| k.warnings.iter()))
    {
        eprintln!("skins: {p}");
    }
    STATE.with_borrow_mut(|s| {
        s.tweaks = tweaks;
        let was = !s.stamp.is_empty() || !s.skins.is_empty();
        s.skins = skins;
        s.problems = problems;
        s.stamp = stamp;
        s.cache = cache;
        was || !s.skins.is_empty()
    })
}

/// Reads the folder again now if anything in it changed; true when it did.
fn rescan() -> bool {
    let Some(dir) = dir() else { return false };
    let (was, cache) = STATE.with_borrow(|s| (s.stamp.clone(), s.cache.clone()));
    read(&dir, Some(&was), &cache).is_some_and(take)
}

/// A background read of the folder is running.
static READING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Writes a sample skin into the Skins folder as a folder to edit (the copy
/// then takes the sample's place) and returns its path.
fn copy_bundled(id: &str, name: &str) -> Result<PathBuf, String> {
    let files = opendj_skin::bundled_files(id).ok_or("not a sample skin")?;
    let dir = dir().ok_or("no settings folder")?;
    let mut to = dir.join(name);
    let mut n = 2;
    while to.exists() {
        to = dir.join(format!("{name} {n}"));
        n += 1;
    }
    for (file, text) in files {
        let p = to.join(file);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&p, text).map_err(|e| e.to_string())?;
    }
    Ok(to)
}

/// At start: reads the folder, and notes a safe start.
pub fn install() {
    if shift_held() || std::env::args().any(|a| a == "--default-skin") {
        SAFE.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    rescan();
}

/// The window regained focus: reads the folder again on another thread
/// (zips can be large) and, if something changed, sets the colours again.
pub fn focus_gained(app: &AppWindow) {
    use std::sync::atomic::Ordering;
    let Some(dir) = dir() else { return };
    if READING.swap(true, Ordering::AcqRel) {
        return;
    }
    let (was, cache) = STATE.with_borrow(|s| (s.stamp.clone(), s.cache.clone()));
    let weak = app.as_weak();
    let spawned = std::thread::Builder::new()
        .name("skins-scan".into())
        .spawn(move || {
            let found = read(&dir, Some(&was), &cache);
            let Some(found) = found else {
                READING.store(false, Ordering::Release);
                return;
            };
            let _ = weak.upgrade_in_event_loop(move |app| {
                READING.store(false, Ordering::Release);
                // Read again meanwhile (Get more skins, Make a copy): that's newer.
                if STATE.with_borrow(|s| s.stamp != was) {
                    return;
                }
                if take(found) {
                    crate::appearance::refresh_tokens(&app);
                }
            });
        });
    if spawned.is_err() {
        READING.store(false, Ordering::Release);
    }
}

/// Whether the computer asks for more contrast (macOS: Accessibility ›
/// Display › Increase contrast); elsewhere unknown, so no.
pub fn high_contrast() -> bool {
    #[cfg(target_os = "macos")]
    {
        objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Where the skin in use is kept, for both appearances:
/// {"id": id, "dark": scheme, "light": scheme}; id "builtin" for openDJ's
/// own look. A scheme left empty is the skin's first on that side.
pub const SKIN_KEY: &str = "skin";

/// The skin in use as saved: its id and the scheme picked for Dark and for
/// Light. Before `SKIN_KEY` existed each appearance had its own key
/// (`skin_dark`, `skin_light`): those are read until the first pick.
fn chosen() -> Option<(String, String, String)> {
    chosen_in(&settings::load())
}

fn chosen_in(v: &serde_json::Value) -> Option<(String, String, String)> {
    let text = |c: &serde_json::Value, k: &str| {
        c.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
    };
    if let Some(c) = v.get(SKIN_KEY).filter(|c| c.is_object()) {
        let id = text(c, "id");
        return (!id.is_empty() && id != BUILTIN).then(|| (id, text(c, "dark"), text(c, "light")));
    }
    let old = |k: &str| {
        let c = v.get(k)?;
        let id = text(c, "id");
        (!id.is_empty() && id != BUILTIN).then(|| (id, text(c, "scheme")))
    };
    let (dark, light) = (old(KEYS[0]), old(KEYS[1]));
    let id = dark.as_ref().or(light.as_ref())?.0.clone();
    let side = |o: Option<(String, String)>| o.filter(|(i, _)| *i == id).map(|(_, s)| s);
    let (d, l) = (
        side(dark).unwrap_or_default(),
        side(light).unwrap_or_default(),
    );
    Some((id, d, l))
}

/// The scheme of `k` that shows in an appearance: `name` if it's on that
/// side, else the first on that side; a skin with one side shows that side
/// in both.
fn side_scheme<'a>(k: &'a Skin, light: bool, name: &str) -> Option<&'a opendj_skin::Scheme> {
    k.scheme(name)
        .filter(|sc| sc.light == light)
        .or_else(|| k.schemes.iter().find(|sc| sc.light == light))
        .or_else(|| k.schemes.first())
}

/// Which side shows when the appearance asks for `light`: that one, unless
/// the skin in use has only the other.
pub fn side_for(light: bool) -> bool {
    if safe() {
        return light;
    }
    STATE.with_borrow(|s| {
        if let Some(k) = s.preview.as_ref() {
            return side_scheme(k, light, "").map_or(light, |sc| sc.light);
        }
        let Some((id, d, l)) = chosen() else {
            return light;
        };
        s.skins
            .iter()
            .find(|k| k.id == id)
            .and_then(|k| side_scheme(k, light, if light { &l } else { &d }))
            .map_or(light, |sc| sc.light)
    })
}

/// The saved choice for a slot: `Some(None)` for the built-in look,
/// `Some(Some((id, scheme)))` for a skin, `None` for no choice. Dark and
/// Light come from the one skin in use; the high-contrast slots keep their
/// own keys.
fn saved(slot: usize) -> Option<Pick> {
    if slot < 2 {
        let light = slot == 1;
        let (id, d, l) = chosen()?;
        let scheme = STATE.with_borrow(|s| {
            let k = s.skins.iter().find(|k| k.id == id)?;
            side_scheme(k, light, if light { &l } else { &d }).map(|sc| sc.name.clone())
        })?;
        return Some(Some((id, scheme)));
    }
    let v = settings::load();
    let c = v.get(KEYS[slot])?;
    let id = c.get("id")?.as_str()?;
    if id == BUILTIN {
        return Some(None);
    }
    let scheme = c.get("scheme").and_then(|s| s.as_str()).unwrap_or("");
    Some(Some((id.to_string(), scheme.to_string())))
}

/// Uses skin `id` in both appearances (`None` for openDJ's own look),
/// keeping the schemes picked before when it's the same skin.
fn save_skin(id: Option<&str>) {
    let Some(id) = id else {
        settings::set(SKIN_KEY, json!({"id": BUILTIN}));
        return;
    };
    let (d, l) = chosen()
        .filter(|(i, _, _)| i == id)
        .map(|(_, d, l)| (d, l))
        .unwrap_or_default();
    settings::set(SKIN_KEY, json!({"id": id, "dark": d, "light": l}));
}

/// Picks scheme `name` of the skin in use for its side.
pub fn set_scheme(app: &AppWindow, name: &str) {
    let Some((id, mut d, mut l)) = chosen() else {
        return;
    };
    let light = STATE.with_borrow(|s| {
        s.skins
            .iter()
            .find(|k| k.id == id)
            .and_then(|k| k.scheme(name))
            .map(|sc| sc.light)
    });
    match light {
        Some(true) => l = name.to_string(),
        Some(false) => d = name.to_string(),
        None => return,
    }
    settings::set(SKIN_KEY, json!({"id": id, "dark": d, "light": l}));
    crate::appearance::refresh_tokens(app);
}

/// A skin's scheme, if it's there and starts from `light`.
fn scheme_over(id: &str, scheme: &str, light: bool) -> Option<Overrides> {
    STATE.with_borrow(|s| {
        let skin = s.skins.iter().find(|k| k.id == id)?;
        let sc = skin.scheme(scheme)?;
        (sc.light == light).then(|| sc.over.clone())
    })
}

/// The slot in use for an appearance.
fn slot_for(light: bool) -> usize {
    let main = light as usize;
    if high_contrast() && saved(main + 2).is_some() {
        main + 2
    } else {
        main
    }
}

/// The previewed skin's scheme for an appearance, if it has one.
fn preview_over(light: bool) -> Option<(String, Overrides)> {
    STATE.with_borrow(|s| {
        let k = s.preview.as_ref()?;
        let sc = k.schemes.iter().find(|sc| sc.light == light)?;
        Some((k.id.clone(), sc.over.clone()))
    })
}

/// Shows a skin for now (`None` ends the preview). False when it has no
/// scheme for the appearance in use, so nothing changes.
pub fn set_preview(app: &AppWindow, skin: Option<Skin>) -> bool {
    // A skin with one side previews that side in either appearance.
    let fits = skin.as_ref().is_none_or(|k| !k.schemes.is_empty());
    if fits {
        STATE.with_borrow_mut(|s| s.preview = skin);
        crate::appearance::refresh_tokens(app);
    }
    fits
}

/// The skins found (not the samples): id, version, and whether it's a
/// folder (someone's own copy, never replaced by an update).
pub fn installed() -> Vec<(String, String, bool)> {
    STATE.with_borrow(|s| {
        s.skins
            .iter()
            .filter(|k| !k.bundled)
            .map(|k| (k.id.clone(), k.version.clone(), k.source.is_dir()))
            .collect()
    })
}

/// Where an installed skin with this id lives, if it's a zip.
pub fn zip_of(id: &str) -> Option<PathBuf> {
    STATE.with_borrow(|s| {
        s.skins
            .iter()
            .find(|k| k.id == id && !k.bundled && k.source.is_file())
            .map(|k| k.source.clone())
    })
}

/// Reads the Skins folder again now and redraws.
pub fn reload(app: &AppWindow) {
    STATE.with_borrow_mut(|s| s.stamp.clear());
    rescan();
    crate::appearance::refresh_tokens(app);
}

/// Uses a skin in both appearances. Ends any preview.
pub fn use_skin(app: &AppWindow, id: &str) {
    STATE.with_borrow_mut(|s| s.preview = None);
    save_skin(Some(id));
    crate::appearance::refresh_tokens(app);
}

/// The skin in use for Dark or Light, `None` for the built-in look.
/// The id of the skin in use for Dark or Light (or previewed), if any.
pub fn active_skin_id(light: bool) -> Option<String> {
    active_id(light)
}

fn active_id(light: bool) -> Option<String> {
    if let Some((id, _)) = preview_over(light) {
        return Some(id);
    }
    let (id, scheme) = saved(slot_for(light))??;
    scheme_over(&id, &scheme, light).map(|_| id)
}

/// The layouts of the skin in use for Dark or Light (none in a safe
/// start, or with the built-in look).
pub fn active_layouts(light: bool) -> Vec<opendj_skin::SkinLayout> {
    with_active(light, |s| s.layouts.clone()).unwrap_or_default()
}

/// A skin's own pictures: its icons and its control faces, by name.
pub type Assets = (Vec<(String, Vec<u8>)>, Vec<(String, Vec<u8>)>);

/// Something from the skin in use for Dark or Light (none in a safe
/// start, or with the built-in look).
fn with_active<R>(light: bool, f: impl FnOnce(&Skin) -> R) -> Option<R> {
    if safe() {
        return None;
    }
    STATE.with_borrow(|s| {
        if let Some(k) = s
            .preview
            .as_ref()
            .filter(|k| k.schemes.iter().any(|sc| sc.light == light))
        {
            return Some(f(k));
        }
        let Some(Some((id, scheme))) = saved(slot_for(light)) else {
            return None;
        };
        s.skins
            .iter()
            .find(|k| k.id == id && k.scheme(&scheme).is_some_and(|sc| sc.light == light))
            .map(f)
    })
}

/// The skin in use's own icons and control faces for Dark or Light.
pub fn active_assets(light: bool) -> Assets {
    with_active(light, |k| (k.icons.clone(), k.faces.clone())).unwrap_or_default()
}

/// The skin in use's frames and button faces for Dark or Light.
pub fn active_art(light: bool) -> (Vec<opendj_skin::Art>, Vec<opendj_skin::Art>) {
    with_active(light, |k| (k.frames.clone(), k.buttons.clone())).unwrap_or_default()
}

/// The skin in use's logo for Dark or Light (SVG or PNG bytes) and the
/// places it shows ("jog", "deck-art").
pub fn skin_logo(light: bool) -> Option<(Vec<u8>, Vec<String>)> {
    with_active(light, |k| {
        let logo = k.logo.as_ref()?;
        let (_, bytes) = logo.for_side(light)?;
        Some((bytes.to_vec(), logo.show.clone()))
    })
    .flatten()
}

/// The scheme in use for Dark or Light, by name (the previewed skin's
/// first one for that side while previewing).
fn active_scheme_name(light: bool) -> Option<String> {
    let previewed = STATE.with_borrow(|s| {
        let k = s.preview.as_ref()?;
        k.schemes
            .iter()
            .find(|sc| sc.light == light)
            .map(|sc| sc.name.clone())
    });
    previewed.or_else(|| saved(slot_for(light)).flatten().map(|(_, s)| s))
}

/// The skin in use's background for Dark or Light: the picture for the
/// scheme showing, and how it is placed.
pub fn skin_background(light: bool) -> Option<crate::skin_picture::Wanted> {
    let scheme = active_scheme_name(light).unwrap_or_default();
    with_active(light, |k| {
        let b = k.background.as_ref()?;
        let (path, bytes) = b.for_scheme(&scheme)?;
        Some(crate::skin_picture::Wanted {
            key: format!("{}/{path}", k.id),
            bytes: bytes.to_vec(),
            place: b.place,
            fit: b.fit,
            dim: b.dim,
            blur: b.blur,
        })
    })
    .flatten()
}

/// The skin in use's fonts for Dark or Light, if it names any.
pub fn active_fonts(light: bool) -> Option<crate::skin_fonts::Wanted> {
    with_active(light, |k| crate::skin_fonts::Wanted {
        id: k.id.clone(),
        files: k.fonts.clone(),
        ui: k.ui_font.clone(),
        numbers: k.number_font.clone(),
    })
    .filter(|w| w.ui.is_some() || w.numbers.is_some())
}

/// My tweaks for the skin in use.
pub fn tweak(light: bool) -> Tweak {
    if safe() {
        return Tweak::default();
    }
    let id = active_id(light);
    STATE.with_borrow(|s| s.tweaks.for_skin(id.as_deref()))
}

/// Writes My tweaks; a failure is logged and shown in Settings.
fn save_tweaks() {
    let Some(path) = tweaks_path() else { return };
    let text = STATE.with_borrow(|s| opendj_skin::tweaks_text(&s.tweaks));
    let done = std::fs::create_dir_all(path.parent().unwrap_or(&path))
        .and_then(|_| std::fs::write(&path, text));
    if let Err(e) = done {
        eprintln!("skins: can't save my-tweaks.toml: {e}");
    }
}

/// The accent picker's colour, kept in My tweaks' `[all]` (`None` removes it).
pub fn set_tweak_accent(c: Option<slint::Color>) {
    STATE.with_borrow_mut(|s| match c {
        Some(c) => {
            s.tweaks.all.over.base.insert("accent".into(), c);
        }
        None => {
            s.tweaks.all.over.base.remove("accent");
        }
    });
    save_tweaks();
}

/// The chosen skin's scheme for Dark or Light (the high-contrast one when
/// the computer asks for more contrast), as changes over the built-in
/// table.
pub fn active(light: bool) -> Option<Overrides> {
    if safe() {
        return None;
    }
    if let Some((_, over)) = preview_over(light) {
        return Some(over);
    }
    let (id, scheme) = saved(slot_for(light))??;
    scheme_over(&id, &scheme, light)
}

pub fn look(colors: &[slint::Color]) -> SkinLook {
    let at = |n: &str| {
        opendj_skin::NAMES
            .iter()
            .position(|x| *x == n)
            .map_or(slint::Color::default(), |i| colors[i])
    };
    SkinLook {
        background: at("background"),
        panel: at("panel"),
        raised: at("panel-raised"),
        line: at("border"),
        text: at("text"),
        deck1: at("deck1"),
        deck2: at("deck2"),
        accent: at("accent"),
    }
}

/// The colours a choice resolves to, with My tweaks for that skin, and the
/// accent picked in Settings (if any) over the skin's.
fn colors_for(id: Option<&str>, over: &Overrides, light: bool) -> Vec<slint::Color> {
    let tweak = STATE.with_borrow(|s| s.tweaks.for_skin(id));
    let mut over = tweak.over_scheme(over);
    let accent = match crate::appearance::picked_accent() {
        Some(v) => {
            over.base.remove("accent");
            v
        }
        None => over
            .base
            .get("accent")
            .copied()
            .unwrap_or(opendj_skin::LILAC),
    };
    let mut colors = opendj_skin::resolve_with(opendj_skin::builtin(), light, accent, &over);
    opendj_skin::adjust(&mut colors, &tweak);
    colors
}

fn strings(v: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        v.into_iter().map(SharedString::from).collect::<Vec<_>>(),
    ))
}

/// One slot's choices: their names, and what each picks.
fn slot_choices(slot: usize) -> (Vec<String>, Vec<Pick>) {
    let light = slot % 2 == 1;
    let base = opendj_i18n::translate_here("theme", if light { "Light" } else { "Dark" });
    let mut names = Vec::new();
    let mut picks = Vec::new();
    if slot >= 2 {
        names.push(tr!("Same as {}", base));
        picks.push(None);
        names.push(tr!("Built-in {}", base));
        picks.push(Some((BUILTIN.to_string(), String::new())));
    } else {
        names.push(tr!("Built-in {}", base));
        picks.push(None);
    }
    STATE.with_borrow(|s| {
        for k in &s.skins {
            for sc in k.schemes.iter().filter(|sc| sc.light == light) {
                names.push(if k.schemes.len() > 1 {
                    format!("{} · {}", k.name, sc.name)
                } else {
                    k.name.clone()
                });
                picks.push(Some((k.id.clone(), sc.name.clone())));
            }
        }
    });
    (names, picks)
}

/// What a skin brings, for its row: "Colors, icons, font, 1 layout · Dark
/// and Light".
pub fn brings(k: &Skin) -> String {
    k.chips().join(" · ")
}

/// openDJ's own look as a row.
fn builtin_card(light: bool) -> SkinCard {
    SkinCard {
        id: BUILTIN.into(),
        name: "openDJ".into(),
        what: tr!("The default look · Dark + Light").into(),
        look: look(&colors_for(None, &Overrides::default(), light)),
        can_uninstall: false,
        bundled: true,
    }
}

/// A skin as a row, drawn in the scheme it shows in `light`.
fn card(k: &Skin, light: bool) -> SkinCard {
    let sc = side_scheme(k, light, "").unwrap_or(&k.schemes[0]);
    SkinCard {
        id: k.id.as_str().into(),
        name: k.name.as_str().into(),
        what: brings(k).into(),
        look: look(&colors_for(Some(&k.id), &sc.over, sc.light)),
        can_uninstall: !k.bundled,
        bundled: k.bundled,
    }
}

/// The Skins tab: the current skin, its schemes on the side showing, and
/// the other skins (openDJ first when it isn't the current one).
fn refresh_cards(app: &AppWindow, skins: &[Skin]) {
    let ui = app.global::<SkinsUi>();
    let light = app.global::<crate::Theme>().get_light();
    let saved = chosen();
    let current = saved.as_ref().and_then(|(id, d, l)| {
        let k = skins.iter().find(|k| k.id == *id)?;
        Some((k, if light { l.clone() } else { d.clone() }))
    });
    let mut list = Vec::new();
    match &current {
        Some((k, picked)) => {
            let mut c = card(k, light);
            if let Some(sc) = side_scheme(k, light, picked) {
                c.look = look(&colors_for(Some(&k.id), &sc.over, sc.light));
            }
            ui.set_current(c);
            ui.set_current_default(false);
            let side = side_scheme(k, light, picked).map_or(light, |sc| sc.light);
            let names: Vec<String> = k
                .schemes
                .iter()
                .filter(|sc| sc.light == side)
                .map(|sc| sc.name.clone())
                .collect();
            let at = side_scheme(k, light, picked)
                .and_then(|sc| names.iter().position(|n| *n == sc.name))
                .unwrap_or(0);
            ui.set_schemes(strings(names));
            ui.set_scheme_chosen(at as i32);
            list.push(builtin_card(light));
        }
        None => {
            ui.set_current(builtin_card(light));
            ui.set_current_default(true);
            ui.set_schemes(strings(Vec::new()));
            ui.set_scheme_chosen(0);
        }
    }
    let current_id = current.as_ref().map(|(k, _)| k.id.clone());
    // Your own first, then the samples that come with openDJ.
    for bundled in [false, true] {
        for k in skins.iter().filter(|k| k.bundled == bundled) {
            if Some(&k.id) != current_id.as_ref() {
                list.push(card(k, light));
            }
        }
    }
    let samples: Vec<SkinCard> = skins
        .iter()
        .filter(|k| k.bundled)
        .map(|k| card(k, light))
        .collect();
    ui.set_list(ModelRc::new(VecModel::from(list)));
    ui.set_samples(ModelRc::new(VecModel::from(samples)));
}

/// Loads a skin (BUILTIN for openDJ's own) in both appearances and shows
/// its layout.
pub fn load(app: &AppWindow, id: &str) {
    STATE.with_borrow_mut(|s| s.preview = None);
    crate::gallery::preview_ended(app);
    save_skin((id != BUILTIN).then_some(id));
    crate::appearance::refresh_tokens(app);
    crate::layouts::skin_loaded(app);
}

/// Moves a skin from the Skins folder to the Trash; the skin in use goes
/// back to openDJ's own first.
fn uninstall(app: &AppWindow, id: &str) -> Result<(), String> {
    let source = STATE.with_borrow(|s| {
        s.skins
            .iter()
            .find(|k| k.id == id && !k.bundled)
            .map(|k| k.source.clone())
    });
    let source = source.ok_or("it came with openDJ")?;
    if chosen().is_some_and(|(i, _, _)| i == id) {
        load(app, BUILTIN);
    }
    trash::delete(&source).map_err(|e| e.to_string())?;
    reload(app);
    Ok(())
}

/// Fills Settings' Skins block from the folder and the saved choices.
pub fn refresh_ui(app: &AppWindow) {
    let ui = app.global::<SkinsUi>();
    let mut slots = Vec::new();
    let mut options: [Vec<Pick>; 4] = Default::default();
    for (slot, opts) in options.iter_mut().enumerate() {
        let light = slot % 2 == 1;
        let (names, picks) = slot_choices(slot);
        let chosen = match saved(slot) {
            None => 0,
            Some(None) => 1,
            Some(Some((id, scheme))) => picks
                .iter()
                .position(|o| {
                    o.as_ref()
                        .is_some_and(|(i, s)| *i == id && (*s == scheme || scheme.is_empty()))
                })
                .unwrap_or(0),
        };
        // What it looks like: a high-contrast slot left as Same shows the
        // Dark or Light choice.
        let shown = match &picks[chosen] {
            None if slot >= 2 => saved(slot - 2).flatten(),
            Some((id, _)) if id == BUILTIN => None,
            o => o.clone(),
        };
        let (id, over) = shown
            .and_then(|(id, scheme)| scheme_over(&id, &scheme, light).map(|o| (Some(id), o)))
            .unwrap_or_default();
        slots.push(SkinSlot {
            title: opendj_i18n::translate_here("theme", TITLES[slot]).into(),
            choices: strings(names),
            chosen: chosen as i32,
            look: look(&colors_for(id.as_deref(), &over, light)),
        });
        *opts = picks;
    }
    // colors_for reads the tweaks, so the skins are copied out first.
    let (skins, problems) = STATE.with_borrow_mut(|s| {
        s.options = options;
        (s.skins.clone(), s.problems.join("\n"))
    });
    let installed: Vec<SkinEntry> = skins
        .iter()
        .map(|k| {
            let mut by = Vec::new();
            if k.bundled {
                by.push(tr!("Comes with openDJ"));
            } else if !k.author.is_empty() {
                by.push(format!("by {}", k.author));
            }
            by.push(k.license.clone());
            if !k.version.is_empty() {
                by.push(k.version.clone());
            }
            let schemes = k
                .schemes
                .iter()
                .map(|sc| {
                    let base = if sc.light { "Light" } else { "Dark" };
                    format!("{} ({base})", sc.name)
                })
                .collect::<Vec<_>>()
                .join(", ");
            let first = &k.schemes[0];
            SkinEntry {
                id: k.id.as_str().into(),
                name: k.name.as_str().into(),
                byline: by.join(" · ").into(),
                schemes: schemes.into(),
                warnings: k.warnings.join("\n").into(),
                look: look(&colors_for(Some(&k.id), &first.over, first.light)),
                bundled: k.bundled,
            }
        })
        .collect();
    ui.set_slots(ModelRc::new(VecModel::from(slots)));
    ui.set_installed(ModelRc::new(VecModel::from(installed)));
    refresh_cards(app, &skins);
    ui.set_problems(problems.into());
    refresh_tweaks_ui(app);
}

/// Fills My tweaks: the section edited, its sliders and changed values.
fn refresh_tweaks_ui(app: &AppWindow) {
    let ui = app.global::<SkinsUi>();
    let light = app.global::<crate::Theme>().get_light();
    let id = active_id(light);
    let name = id
        .as_ref()
        .and_then(|id| {
            STATE.with_borrow(|s| s.skins.iter().find(|k| &k.id == id).map(|k| k.name.clone()))
        })
        .unwrap_or_else(|| {
            tr!(
                "Built-in {}",
                opendj_i18n::translate_here("theme", if light { "Light" } else { "Dark" })
            )
        });
    let (labels, t, this) = STATE.with_borrow_mut(|s| {
        let section = if s.tweak_this_skin {
            Some(
                id.clone()
                    .unwrap_or_else(|| opendj_skin::BUILTIN_ID.to_string()),
            )
        } else {
            None
        };
        let t = match &section {
            None => s.tweaks.all.clone(),
            Some(k) => s.tweaks.skins.get(k).cloned().unwrap_or_default(),
        };
        let mut rows = Vec::new();
        let mut labels = Vec::new();
        let mut add = |table: &'static str, mut v: Vec<(String, String)>| {
            v.sort();
            for (k, text) in v {
                labels.push(format!("{k}  {text}"));
                rows.push((section.clone(), table, k));
            }
        };
        let hex = |c: &slint::Color| format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue());
        add(
            "base-colors",
            t.over
                .base
                .iter()
                .map(|(k, c)| (k.clone(), hex(c)))
                .collect(),
        );
        add(
            "colors",
            t.over
                .colors
                .iter()
                .map(|(k, v)| (k.clone(), opendj_skin::value_text(v)))
                .collect(),
        );
        add(
            "style",
            t.over
                .style
                .iter()
                .map(|(k, v)| (k.clone(), v.to_string()))
                .collect(),
        );
        s.tweak_rows = rows;
        (labels, t, s.tweak_this_skin)
    });
    ui.set_tweak_this_skin(this);
    ui.set_tweak_skin_name(name.into());
    ui.set_brightness(t.brightness);
    ui.set_contrast(t.contrast);
    ui.set_tint_hue(t.tint_hue / 360.0);
    ui.set_tint_amount(t.tint_amount);
    ui.set_tweak_values(strings(labels));
    crate::skin_picture::refresh_ui(app);
}

/// The section Settings' My tweaks edits.
fn tweak_section(light: bool) -> Option<String> {
    STATE
        .with_borrow(|s| s.tweak_this_skin)
        .then(|| active_id(light).unwrap_or_else(|| opendj_skin::BUILTIN_ID.to_string()))
}

/// Settings' callbacks, and the first fill.
pub fn install_ui(app: &AppWindow) {
    let ui = app.global::<SkinsUi>();
    let weak = app.as_weak();
    ui.on_picked(move |slot, index| {
        let Some(app) = weak.upgrade() else { return };
        let slot = (slot.max(0) as usize).min(3);
        let pick = STATE.with_borrow(|s| s.options[slot].get(index.max(0) as usize).cloned());
        let Some(pick) = pick else { return };
        STATE.with_borrow_mut(|s| s.preview = None);
        crate::gallery::preview_ended(&app);
        if slot < 2 {
            save_skin(pick.as_ref().map(|(id, _)| id.as_str()));
            if let Some((_, scheme)) = &pick {
                set_scheme(&app, scheme);
            }
        } else {
            settings::set(
                KEYS[slot],
                match pick {
                    None => serde_json::Value::Null,
                    Some((id, scheme)) => json!({"id": id, "scheme": scheme}),
                },
            );
        }
        crate::appearance::refresh_tokens(&app);
    });
    let weak = app.as_weak();
    ui.on_make_copy(move || {
        let Some(app) = weak.upgrade() else { return };
        match make_copy(&app) {
            Ok(path) => {
                rescan();
                crate::appearance::refresh_tokens(&app);
                crate::files::reveal(&path);
            }
            Err(e) => {
                eprintln!("skins: make a copy: {e}");
                app.global::<SkinsUi>()
                    .set_note(tr!("Couldn't make a copy: {}", e).into());
            }
        }
    });
    ui.on_show_folder(|| {
        if let Some(d) = dir() {
            let _ = std::fs::create_dir_all(&d);
            crate::files::reveal(&d);
        }
    });
    ui.on_reveal(|id| {
        let found = STATE.with_borrow(|s| {
            s.skins
                .iter()
                .find(|k| k.id == id.as_str())
                .map(|k| (k.source.clone(), k.bundled, k.name.clone()))
        });
        match found {
            Some((_, true, name)) => match copy_bundled(&id, &name) {
                Ok(p) => {
                    crate::files::reveal(&p);
                }
                Err(e) => eprintln!("skins: copy {id}: {e}"),
            },
            Some((p, false, _)) => {
                crate::files::reveal(&p);
            }
            None => {}
        }
    });
    let weak = app.as_weak();
    ui.on_load(move |id| {
        let Some(app) = weak.upgrade() else { return };
        load(&app, &id);
    });
    let weak = app.as_weak();
    ui.on_uninstall(move |id| {
        let Some(app) = weak.upgrade() else { return };
        if let Err(e) = uninstall(&app, &id) {
            eprintln!("skins: uninstall {id}: {e}");
            app.global::<SkinsUi>()
                .set_note(tr!("Couldn't uninstall the skin: {}", e).into());
        }
        crate::gallery::refresh(&app);
    });
    let weak = app.as_weak();
    ui.on_pick_scheme(move |i| {
        let Some(app) = weak.upgrade() else { return };
        let ui = app.global::<SkinsUi>();
        if let Some(name) = ui.get_schemes().row_data(i.max(0) as usize) {
            set_scheme(&app, &name);
        }
    });
    ui.on_open_guide(|which| {
        let url = match which {
            0 => "https://opendj.app/docs/guide/skins/",
            1 => "https://opendj.app/skins/llms.md",
            _ => "https://opendj.app/skins/submit/",
        };
        crate::sandbox::open_url(url);
    });
    let weak = app.as_weak();
    ui.on_tweak_scope(move |this| {
        let Some(app) = weak.upgrade() else { return };
        STATE.with_borrow_mut(|s| s.tweak_this_skin = this);
        refresh_tweaks_ui(&app);
    });
    let weak = app.as_weak();
    ui.on_tweak_slider(move |which, value, done| {
        let Some(app) = weak.upgrade() else { return };
        let light = app.global::<crate::Theme>().get_light();
        let section = tweak_section(light);
        STATE.with_borrow_mut(|s| {
            let t = s.tweaks.section_mut(section.as_deref());
            match which {
                0 => t.brightness = value.clamp(-1.0, 1.0),
                1 => t.contrast = value.clamp(-1.0, 1.0),
                2 => t.tint_hue = (value * 360.0).rem_euclid(360.0),
                _ => t.tint_amount = value.clamp(0.0, 1.0),
            }
        });
        if done {
            save_tweaks();
        }
        crate::appearance::refresh_tokens(&app);
    });
    let weak = app.as_weak();
    ui.on_tweak_remove(move |index| {
        let Some(app) = weak.upgrade() else { return };
        let row = STATE.with_borrow(|s| s.tweak_rows.get(index.max(0) as usize).cloned());
        let Some((section, table, name)) = row else {
            return;
        };
        if section.is_none() && table == "base-colors" && name == "accent" {
            // The accent picker's colour: the skin's accent shows again.
            set_tweak_accent(None);
            crate::appearance::clear_accent(&app);
            return;
        }
        STATE.with_borrow_mut(|s| {
            let t = s.tweaks.section_mut(section.as_deref());
            match table {
                "base-colors" => {
                    t.over.base.remove(&name);
                }
                "colors" => {
                    t.over.colors.remove(&name);
                }
                _ => {
                    t.over.style.remove(&name);
                }
            }
        });
        save_tweaks();
        crate::appearance::refresh_tokens(&app);
    });
    let weak = app.as_weak();
    ui.on_tweak_reset(move || {
        let Some(app) = weak.upgrade() else { return };
        let light = app.global::<crate::Theme>().get_light();
        let section = tweak_section(light);
        let had_accent = STATE.with_borrow_mut(|s| {
            let t = s.tweaks.section_mut(section.as_deref());
            let had = section.is_none() && t.over.base.contains_key("accent");
            *t = Tweak::default();
            had
        });
        save_tweaks();
        if had_accent {
            crate::appearance::clear_accent(&app);
        } else {
            crate::appearance::refresh_tokens(&app);
        }
    });
    // The accent saved before My tweaks existed moves into it.
    let has = STATE.with_borrow(|s| s.tweaks.all.over.base.contains_key("accent"));
    if let (false, Some(c)) = (has, crate::appearance::picked_accent()) {
        set_tweak_accent(Some(c));
    }
    if safe() {
        ui.set_note(
            tr!(
                "Started with the built-in look (Shift held or --default-skin). \
             Your skins and tweaks are back at the next start."
            )
            .into(),
        );
    }
    let weak = app.as_weak();
    ui.on_inspect(move || {
        let Some(app) = weak.upgrade() else { return };
        app.global::<crate::Preferences>().set_open(false);
        app.global::<SkinInspect>().set_text("".into());
        app.global::<SkinInspect>().set_on(true);
        snapshot_soon(&app);
    });
    let inspect = app.global::<SkinInspect>();
    let weak = app.as_weak();
    inspect.on_moved(move |x, y| {
        let Some(app) = weak.upgrade() else { return };
        inspect_at(&app, x, y);
    });
    let weak = app.as_weak();
    inspect.on_clicked(move || {
        if let Some(app) = weak.upgrade() {
            snapshot_soon(&app);
        }
    });
    inspect.on_ended(|| {
        SNAPSHOT.with_borrow_mut(|s| *s = None);
        ICON_MAP.with_borrow_mut(|m| *m = None);
    });
    ui.on_open_tweaks(|| {
        if let Some(p) = tweaks_path() {
            if !p.exists() {
                save_tweaks();
            }
            crate::files::reveal(&p);
        }
    });
    crate::gallery::install_ui(app);
    refresh_ui(app);
}

/// Writes the look in use, every token and style value, as a new skin
/// folder that is then chosen for this appearance. Returns its folder.
fn make_copy(app: &AppWindow) -> Result<PathBuf, String> {
    let dir = dir().ok_or("no settings folder")?;
    let light = app.global::<crate::Theme>().get_light();
    let from = saved(slot_for(light)).flatten().and_then(|(id, scheme)| {
        STATE.with_borrow(|s| {
            let k = s.skins.iter().find(|k| k.id == id)?;
            Some((k.name.clone(), k.scheme(&scheme)?.name.clone()))
        })
    });
    let base = if light { "Light" } else { "Dark" };
    let stem = match &from {
        Some((name, _)) => format!("{name} copy"),
        None => format!("My {base}"),
    };
    let (mut folder, mut name, mut n) = (dir.join(&stem), stem.clone(), 1);
    while folder.exists() {
        n += 1;
        name = format!("{stem} {n}");
        folder = dir.join(&name);
    }
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let id = format!("local.{slug}");
    let over = active(light).unwrap_or_default();
    let id_in_use = active_id(light);
    let colors = colors_for(id_in_use.as_deref(), &over, light);
    let tweak = tweak(light);
    let style = opendj_skin::resolve_style(&tweak.over_scheme(&over).style);
    let scheme = from.map_or(base.to_string(), |(_, s)| s);
    let file = if light { "light" } else { "dark" };
    let manifest = format!(
        "id = \"{id}\"\nname = \"{name}\"\nversion = \"1.0.0\"\n\
         license = \"CC-BY-SA-4.0\"\nskin_api = {}\napp = \"opendj\"\n\
         base = \"{file}\"\nschemes = [\"schemes/{file}.toml\"]\n",
        opendj_skin::SKIN_API
    );
    std::fs::create_dir_all(folder.join("schemes")).map_err(|e| e.to_string())?;
    std::fs::write(folder.join("skin.toml"), manifest).map_err(|e| e.to_string())?;
    std::fs::write(
        folder.join(format!("schemes/{file}.toml")),
        opendj_skin::scheme_text(&scheme, light, &colors, &style),
    )
    .map_err(|e| e.to_string())?;
    match slot_for(light) {
        slot if slot < 2 => settings::set(
            SKIN_KEY,
            json!({"id": id, "dark": if light { "" } else { scheme.as_str() }, "light": if light { scheme.as_str() } else { "" }}),
        ),
        slot => settings::set(KEYS[slot], json!({"id": id, "scheme": scheme})),
    }
    Ok(folder)
}

/// Takes the window's picture once Settings has closed and the next frame
/// is drawn.
fn snapshot_soon(app: &AppWindow) {
    let weak = app.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(150), move || {
        let Some(app) = weak.upgrade() else { return };
        match app.window().take_snapshot() {
            Ok(p) => {
                let map =
                    crate::skin_icons::icon_map(app.window(), &app.global::<crate::Icons>(), &p);
                ICON_MAP.with_borrow_mut(|m| *m = map);
                SNAPSHOT.with_borrow_mut(|s| *s = Some(p));
            }
            Err(e) => {
                eprintln!("skins: inspect can't read the window: {e}");
                app.global::<SkinInspect>()
                    .set_text(tr!("This graphics driver can't show the window's colours.").into());
            }
        }
    });
}

/// The tokens drawn in `c`: those set to exactly it, else the nearest few.
pub fn tokens_for(c: slint::Color, current: &[slint::Color]) -> Vec<(String, slint::Color, bool)> {
    let names = opendj_skin::NAMES;
    let exact: Vec<_> = names
        .iter()
        .zip(current)
        .filter(|(_, t)| {
            t.alpha() == 255 && t.red() == c.red() && t.green() == c.green() && t.blue() == c.blue()
        })
        .map(|(n, t)| (n.to_string(), *t, true))
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    // A colour drawn over another (a veil, a soft fill) matches none: name
    // the closest opaque ones.
    let dist = |t: &slint::Color| {
        let d = |a: u8, b: u8| (a as i32 - b as i32).pow(2);
        d(t.red(), c.red()) + d(t.green(), c.green()) + d(t.blue(), c.blue())
    };
    let mut near: Vec<_> = names
        .iter()
        .zip(current)
        .filter(|(_, t)| t.alpha() == 255 && dist(t) < 12 * 12)
        .map(|(n, t)| (n.to_string(), *t, false))
        .collect();
    near.sort_by_key(|(_, t, _)| dist(t));
    near.truncate(3);
    near
}

fn hex(c: slint::Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue())
}

/// The pointer moved over the window while inspecting.
fn inspect_at(app: &AppWindow, x: f32, y: f32) {
    let scale = app.window().scale_factor();
    let (px, py) = ((x * scale) as u32, (y * scale) as u32);
    let (pixel, icon) = SNAPSHOT.with_borrow(|s| {
        let Some(p) = s.as_ref() else {
            return (None, None);
        };
        let pixel = (px < p.width() && py < p.height())
            .then(|| p.as_slice()[(py * p.width() + px) as usize]);
        let reach = (6.0 * scale).round() as u32;
        let icon = ICON_MAP
            .with_borrow(|m| crate::skin_icons::icon_at(m.as_deref()?, p.width(), px, py, reach));
        (pixel, icon)
    });
    let Some(p) = pixel else { return };
    let c = slint::Color::from_rgb_u8(p.r, p.g, p.b);
    let found = CURRENT.with_borrow(|cur| tokens_for(c, cur));
    let mut lines: Vec<String> = found
        .iter()
        .take(6)
        .map(|(n, t, exact)| format!("{}{n}  {}", if *exact { "" } else { "≈ " }, hex(*t)))
        .collect();
    if found.len() > 6 {
        lines.push(format!("and {} more", found.len() - 6));
    }
    if lines.is_empty() {
        lines.push(format!("{}  (no token: a picture or a blend)", hex(c)));
    }
    // The icon here, by the name a skin's icons/<name>.svg replaces.
    if let Some(name) = icon {
        lines.insert(0, format!("icon  {name}"));
    }
    let ui = app.global::<SkinInspect>();
    ui.set_sample(c);
    ui.set_text(lines.join("\n").into());
}

const SKIN_HELP: &str = "openDJ skin tools

  opendj skin validate <folder, .opendjskin or name in Skins/>
      Prints each problem as file:line: message. Exits 1 when the skin
      can't load (unreadable files, no id, name, license or skin_api),
      0 when there are only warnings.
  opendj skin list      the skins in openDJ's Skins folder";

/// `opendj skin …`; returns the exit code.
pub fn command(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("validate") if args.len() == 2 => validate_command(&args[1]),
        Some("list") => {
            let Some(dir) = dir() else {
                eprintln!("Can't find openDJ's settings folder");
                return 1;
            };
            for app in ["opendj", "studio"] {
                let (skins, problems) = opendj_skin::scan(&dir, app);
                for s in skins {
                    let warn = match s.warnings.len() {
                        0 => String::new(),
                        n => format!("  ({n} warning{})", if n == 1 { "" } else { "s" }),
                    };
                    println!("{}  {} {}  [{app}]{warn}", s.id, s.name, s.version);
                }
                for p in problems {
                    println!("{p}");
                }
            }
            for s in opendj_skin::bundled() {
                println!("{}  {} {}  [comes with openDJ]", s.id, s.name, s.version);
            }
            0
        }
        Some("help" | "--help" | "-h") | None => {
            println!("{SKIN_HELP}");
            0
        }
        _ => {
            eprintln!("{SKIN_HELP}");
            2
        }
    }
}

/// What a skin brings beside colours and style, for `opendj skin validate`:
/// "Assets: 12 icons, 1 control face (knob), fonts (ui Caladea, numbers
/// JetBrains Mono), 1 layout (Performance), 1 background, logo (jog,
/// deck-art)". None when it brings nothing more.
fn assets_line(s: &opendj_skin::Skin) -> Option<String> {
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let mut parts = Vec::new();
    if !s.icons.is_empty() {
        parts.push(plural(s.icons.len(), "icon", "icons"));
    }
    if !s.faces.is_empty() {
        let names: Vec<&str> = s.faces.iter().map(|(n, _)| n.as_str()).collect();
        parts.push(format!(
            "{} ({})",
            plural(s.faces.len(), "control face", "control faces"),
            names.join(", ")
        ));
    }
    if !s.frames.is_empty() {
        let names: Vec<&str> = s.frames.iter().map(|a| a.name.as_str()).collect();
        parts.push(format!(
            "{} ({})",
            plural(s.frames.len(), "frame", "frames"),
            names.join(", ")
        ));
    }
    if !s.buttons.is_empty() {
        // One per button, with its states: "button +on +pressed".
        let mut faces: Vec<String> = Vec::new();
        for b in opendj_skin::BUTTONS {
            let has = |n: &str| s.buttons.iter().any(|a| a.name == n);
            if !has(b) {
                continue;
            }
            let states: Vec<String> = opendj_skin::BUTTON_STATES
                .iter()
                .filter(|st| has(&format!("{b}-{st}")))
                .map(|st| format!(" +{st}"))
                .collect();
            faces.push(format!("{b}{}", states.concat()));
        }
        parts.push(format!(
            "{} ({})",
            plural(faces.len(), "button face", "button faces"),
            faces.join(", ")
        ));
    }
    let mut fonts = Vec::new();
    if let Some(f) = &s.ui_font {
        fonts.push(format!("ui {f}"));
    }
    if let Some(f) = &s.number_font {
        fonts.push(format!("numbers {f}"));
    }
    if !fonts.is_empty() {
        parts.push(format!("fonts ({})", fonts.join(", ")));
    }
    if !s.layouts.is_empty() {
        // A layout with a deck canvas says so: "Console with a deck canvas of 10 parts".
        let names: Vec<String> = s
            .layouts
            .iter()
            .map(|l| match &l.deck.canvas {
                Some(c) => format!(
                    "{} with a deck canvas of {}{}",
                    l.name,
                    plural(c.places.len(), "part", "parts"),
                    if c.art.is_some() {
                        " on a background"
                    } else {
                        ""
                    }
                ),
                None => l.name.clone(),
            })
            .collect();
        parts.push(format!(
            "{} ({})",
            plural(s.layouts.len(), "layout", "layouts"),
            names.join(", ")
        ));
    }
    if let Some(b) = &s.background {
        let n = usize::from(b.image.is_some()) + b.schemes.len();
        parts.push(plural(n, "background", "backgrounds"));
    }
    if let Some(l) = &s.logo {
        parts.push(format!("logo ({})", l.show.join(", ")));
    }
    (!parts.is_empty()).then(|| tr!("Assets: {}", parts.join(", ")))
}

fn validate_command(target: &str) -> i32 {
    let mut path = std::path::PathBuf::from(target);
    // A bare name: look in the Skins folder, as a folder or a zip.
    if !path.exists() {
        if let Some(dir) = dir() {
            let ext = format!("{target}.{}", opendj_skin::EXTENSION);
            if let Some(p) = [dir.join(target), dir.join(ext)]
                .into_iter()
                .find(|p| p.exists())
            {
                path = p;
            }
        }
    }
    if !path.exists() {
        eprintln!("{target}: no such skin folder or file");
        return 1;
    }
    let mut report = opendj_skin::validate(&path);
    if let Some(k) = &report.skin {
        report
            .warnings
            .extend(crate::skin_fonts::problems(&crate::skin_fonts::Wanted {
                id: k.id.clone(),
                files: k.fonts.clone(),
                ui: k.ui_font.clone(),
                numbers: k.number_font.clone(),
            }));
    }
    for e in &report.errors {
        println!("error: {e}");
    }
    for w in &report.warnings {
        println!("{w}");
    }
    match &report.skin {
        Some(s) => {
            let n = report.warnings.len();
            let name = if s.version.is_empty() {
                s.name.clone()
            } else {
                format!("{} {}", s.name, s.version)
            };
            println!(
                "{name}: {} scheme{}, {}",
                s.schemes.len(),
                if s.schemes.len() == 1 { "" } else { "s" },
                match n {
                    0 => "no problems".to_string(),
                    1 => "1 warning".to_string(),
                    n => format!("{n} warnings"),
                }
            );
            if let Some(line) = assets_line(s) {
                println!("{line}");
            }
            0
        }
        None => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_lists_frames_and_button_faces() {
        let circuit = opendj_skin::bundled()
            .into_iter()
            .find(|s| s.id == "opendj.circuit")
            .unwrap();
        let line = assets_line(&circuit).unwrap();
        assert!(line.contains("3 frames (deck, fx-slot, mixer)"), "{line}");
        assert!(
            line.contains("3 button faces (button +hover +on +pressed, pad +on, tab +on)"),
            "{line}"
        );
        assert!(
            line.contains("Circuit Console with a deck canvas of 10 parts on a background"),
            "{line}"
        );
    }

    #[test]
    fn one_skin_for_both_appearances_and_the_old_keys_move() {
        let some =
            |id: &str, d: &str, l: &str| Some((id.to_string(), d.to_string(), l.to_string()));
        let v = json!({"skin": {"id": "a.b", "dark": "Night", "light": ""}});
        assert_eq!(chosen_in(&v), some("a.b", "Night", ""));
        assert_eq!(chosen_in(&json!({"skin": {"id": BUILTIN}})), None);
        // Saved before: the Dark skin wins, with its Light scheme if the
        // same skin was picked there.
        let old = json!({
            "skin_dark": {"id": "a.b", "scheme": "Night"},
            "skin_light": {"id": "a.b", "scheme": "Day"},
        });
        assert_eq!(chosen_in(&old), some("a.b", "Night", "Day"));
        let other = json!({
            "skin_dark": {"id": "builtin"},
            "skin_light": {"id": "c.d", "scheme": "Day"},
        });
        assert_eq!(chosen_in(&other), some("c.d", "", "Day"));
        assert_eq!(chosen_in(&json!({})), None);
    }
}

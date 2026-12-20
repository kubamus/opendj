//! Studio skins (openspec/changes/add-studio-skins): skins with
//! `app = "studio"` in openDJ's `Skins` folder, plus the sample that comes
//! with Studio. The choice is `skin` = `{"id": …, "scheme": …}` in
//! `studio.json`; none is the built-in look. The folder is read again every
//! two seconds when it changed, so an edited scheme shows without a restart.

use std::cell::RefCell;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use opendj_skin::{Overrides, Skin};
use serde_json::json;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::{settings, AppWindow, PianoWindow, StudioSkins, Theme};

/// A Skin menu choice: `None` for the built-in look.
type Pick = Option<(String, String)>;

#[derive(Default)]
struct State {
    skins: Vec<Skin>,
    problems: Vec<String>,
    stamp: Vec<(PathBuf, Option<SystemTime>)>,
    /// The skins as read, so a rescan reads only the ones that changed.
    cache: opendj_skin::ScanCache,
    options: Vec<Pick>,
    /// Popped-out piano rolls, painted with the main window.
    pianos: Vec<slint::Weak<PianoWindow>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn dir() -> Option<PathBuf> {
    settings::config_dir().map(|d| d.join("Skins"))
}

/// Each entry in the folder and its newest change time (a zip, or a folder
/// and the files one and two levels down).
fn stamp(dir: &std::path::Path) -> Vec<(PathBuf, Option<SystemTime>)> {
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

/// Reads the folder again if anything in it changed, only the skins that
/// changed (a listing every 2 s otherwise); true when it did.
fn rescan() -> bool {
    let now = dir().map(|d| stamp(&d)).unwrap_or_default();
    STATE.with_borrow_mut(|s| {
        if now == s.stamp && !s.skins.is_empty() {
            return false;
        }
        let (mut skins, problems, cache) = match dir() {
            Some(d) => opendj_skin::scan_with(&d, "studio", &s.cache),
            None => Default::default(),
        };
        s.cache = cache;
        let samples: Vec<_> = opendj_skin::bundled_for("studio")
            .into_iter()
            .filter(|b| !skins.iter().any(|k| k.id == b.id))
            .collect();
        skins.extend(samples);
        skins.sort_by_key(|k| k.name.to_lowercase());
        for p in problems
            .iter()
            .chain(skins.iter().flat_map(|k| k.warnings.iter()))
        {
            eprintln!("skins: {p}");
        }
        s.skins = skins;
        s.problems = problems;
        s.stamp = now;
        true
    })
}

fn saved() -> Pick {
    let v = settings::get("skin");
    let id = v.get("id")?.as_str()?.to_string();
    let scheme = v
        .get("scheme")
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .to_string();
    Some((id, scheme))
}

/// The chosen scheme's changes, if it's there (Studio is Dark only).
fn chosen() -> Option<Overrides> {
    let (id, scheme) = saved()?;
    STATE.with_borrow(|s| {
        let k = s.skins.iter().find(|k| k.id == id)?;
        let sc = k.scheme(&scheme)?;
        (!sc.light).then(|| sc.over.clone())
    })
}

/// Sets every Studio colour (and the corner radius) on one window's Theme.
fn paint_theme(theme: &Theme, over: &Overrides) {
    let pal = opendj_skin::palette("studio");
    let colors = opendj_skin::resolve_in(&pal, false, opendj_skin::LILAC, over);
    opendj_skin::apply_studio_theme!(theme, colors);
    let radius = over.style.get("radius").copied().unwrap_or(3.0);
    theme.set_radius(radius.clamp(0.0, 12.0));
}

fn paint_all(app: &AppWindow) {
    let over = chosen().unwrap_or_default();
    paint_theme(&app.global::<Theme>(), &over);
    STATE.with_borrow_mut(|s| {
        s.pianos.retain(|w| match w.upgrade() {
            Some(w) => {
                paint_theme(&w.global::<Theme>(), &over);
                true
            }
            None => false,
        })
    });
}

/// A popped-out piano roll was made: it takes the skin too.
pub fn piano_opened(w: &PianoWindow) {
    let over = chosen().unwrap_or_default();
    paint_theme(&w.global::<Theme>(), &over);
    STATE.with_borrow_mut(|s| s.pianos.push(w.as_weak()));
}

/// Fills the Skin menu.
fn refresh_menu(app: &AppWindow) {
    let mut names = vec!["Built-in".to_string()];
    let mut options: Vec<Pick> = vec![None];
    let problems = STATE.with_borrow(|s| {
        for k in &s.skins {
            for sc in k.schemes.iter().filter(|sc| !sc.light) {
                names.push(if k.schemes.len() > 1 {
                    format!("{} · {}", k.name, sc.name)
                } else {
                    k.name.clone()
                });
                options.push(Some((k.id.clone(), sc.name.clone())));
            }
        }
        s.problems
            .iter()
            .chain(s.skins.iter().flat_map(|k| k.warnings.iter()))
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    });
    let chosen = match (saved(), chosen()) {
        (Some((id, scheme)), Some(_)) => options
            .iter()
            .position(|o| {
                o.as_ref()
                    .is_some_and(|(i, s)| *i == id && (*s == scheme || scheme.is_empty()))
            })
            .unwrap_or(0),
        _ => 0,
    };
    let ui = app.global::<StudioSkins>();
    ui.set_choices(ModelRc::new(VecModel::from(
        names
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    )));
    ui.set_chosen(chosen as i32);
    ui.set_problems(problems.into());
    STATE.with_borrow_mut(|s| s.options = options);
}

/// Opens a folder in the file manager.
fn reveal(path: &std::path::Path) {
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(windows)]
    let opener = "explorer";
    #[cfg(not(any(target_os = "macos", windows)))]
    let opener = "xdg-open";
    if let Err(e) = std::process::Command::new(opener).arg(path).spawn() {
        eprintln!("skins: can't open {}: {e}", path.display());
    }
}

/// At start: reads the skins, paints the window, fills the Skin menu and
/// watches the folder.
pub fn install(app: &AppWindow) {
    rescan();
    paint_all(app);
    refresh_menu(app);
    let ui = app.global::<StudioSkins>();
    let weak = app.as_weak();
    ui.on_picked(move |i| {
        let Some(app) = weak.upgrade() else { return };
        let pick = STATE.with_borrow(|s| s.options.get(i.max(0) as usize).cloned());
        let Some(pick) = pick else { return };
        settings::set(
            "skin",
            match pick {
                None => serde_json::Value::Null,
                Some((id, scheme)) => json!({"id": id, "scheme": scheme}),
            },
        );
        paint_all(&app);
        refresh_menu(&app);
    });
    ui.on_show_folder(|| {
        if let Some(d) = dir() {
            let _ = std::fs::create_dir_all(&d);
            reveal(&d);
        }
    });
    let weak = app.as_weak();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_secs(2),
        move || {
            if let (true, Some(app)) = (rescan(), weak.upgrade()) {
                paint_all(&app);
                refresh_menu(&app);
            }
        },
    );
    std::mem::forget(timer);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_sample_resolves_without_warnings() {
        let ink = opendj_skin::bundled_for("studio");
        assert_eq!(ink.len(), 1);
        assert!(ink[0].warnings.is_empty(), "{:?}", ink[0].warnings);
        assert!(opendj_skin::bundled().iter().all(|k| k.app == "opendj"));
    }
}

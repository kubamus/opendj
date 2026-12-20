//! The order of the sources in the library rail, which the DJ drags in the
//! rail's "•••" menu (library_state.slint, `RailOrder`).
//!
//! Collection stays first. The others move within their section, Collection
//! Health among the built-in ones: openDJ's own (Built-in), then the services,
//! servers and add-ons (External). Kept in settings.json under
//! `rail_order`, by name, so add-ons can come and go.

use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, Model, VecModel};

use crate::{AppWindow, HealthUi, RailOrder};

/// openDJ's own sources after Collection, in their first order. Collection
/// Health isn't a source of its own: it shows as entry -1.
const BUILT_IN: [&str; 5] = [
    super::HEALTH_RAIL_NAME,
    "Files",
    "Albums",
    "Recordings",
    "Jam",
];

/// The services in their first order; add-ons' sources follow.
const EXTERNAL: [&str; 5] = ["Spotify", "TIDAL", "Apple Music", "SoundCloud", "Mixcloud"];

thread_local! {
    /// Each section's sources, by name, in the DJ's order.
    static ORDER: RefCell<(Vec<String>, Vec<String>)> = RefCell::default();
    /// The external sources the "•••" menu lists, by name, in order.
    static MENU: RefCell<Vec<String>> = RefCell::default();
}

/// The external sources the menu offers: those switched on in Settings ›
/// Sources (the same In rail switch), plus any the menu already lists, so
/// one switched off from the menu stays put until it closes. The rest are
/// under "More sources…".
fn offered(external: &[String], listed: &[String], shown: &[String]) -> Vec<String> {
    external
        .iter()
        .filter(|n| listed.contains(n) || shown.contains(n))
        .cloned()
        .collect()
}

/// The two sections in the saved order; sources the save doesn't name (new,
/// or an add-on just installed) go at the end of their section, and ones
/// no longer there drop out.
fn sections(saved: &[String], addons: &[String]) -> (Vec<String>, Vec<String>) {
    let pick = |all: Vec<String>| {
        let mut out: Vec<String> = saved.iter().filter(|n| all.contains(n)).cloned().collect();
        out.dedup();
        for n in all {
            if !out.contains(&n) {
                out.push(n);
            }
        }
        out
    };
    let mut built_in = pick(BUILT_IN.iter().map(|n| n.to_string()).collect());
    // Orders saved before Library Health could move keep it on top,
    // where it always was.
    if !saved.iter().any(|n| n == super::HEALTH_RAIL_NAME) {
        built_in.retain(|n| n != super::HEALTH_RAIL_NAME);
        built_in.insert(0, super::HEALTH_RAIL_NAME.to_string());
    }
    let external = pick(
        EXTERNAL
            .iter()
            .map(|n| n.to_string())
            .chain(addons.iter().cloned())
            .collect(),
    );
    (built_in, external)
}

/// Moves source `name` to where `target` is in its section.
fn moved_to(order: &mut (Vec<String>, Vec<String>), name: &str, target: &str) {
    for list in [&mut order.0, &mut order.1] {
        if let (Some(from), Some(to)) = (
            list.iter().position(|n| n == name),
            list.iter().position(|n| n == target),
        ) {
            let item = list.remove(from);
            list.insert(to, item);
            return;
        }
    }
}

/// Moves source `name` `steps` places along its section.
#[cfg(test)]
fn moved(order: &mut (Vec<String>, Vec<String>), name: &str, steps: i32) {
    for list in [&mut order.0, &mut order.1] {
        if let Some(from) = list.iter().position(|n| n == name) {
            let to = (from as i32 + steps).clamp(0, list.len() as i32 - 1) as usize;
            let item = list.remove(from);
            list.insert(to, item);
            return;
        }
    }
}

/// Sends the order to the UI. `fresh` (the menu opening) lists the external
/// sources in the rail now; otherwise the menu keeps the ones it lists.
fn publish(app: &AppWindow, fresh: bool) {
    let names = super::all_source_names();
    let index = |list: &[String]| -> Vec<i32> {
        list.iter()
            .filter_map(|n| {
                if n == super::HEALTH_RAIL_NAME {
                    return Some(-1);
                }
                names.iter().position(|m| m == n).map(|i| i as i32)
            })
            .collect()
    };
    let (built_in, external) = ORDER.with(|o| {
        let o = o.borrow();
        (index(&o.0), index(&o.1))
    });
    let shown_flags = app.get_sources_shown();
    let shown: Vec<String> = names
        .iter()
        .enumerate()
        .filter(|&(i, _)| shown_flags.row_data(i).unwrap_or(false))
        .map(|(_, n)| n.clone())
        .collect();
    let listed = if fresh {
        Vec::new()
    } else {
        MENU.with(|m| m.borrow().clone())
    };
    let menu = ORDER.with(|o| offered(&o.borrow().1, &listed, &shown));
    let menu_external = index(&menu);
    MENU.with(|m| *m.borrow_mut() = menu);
    let ui = app.global::<RailOrder>();
    ui.set_built_in(Rc::new(VecModel::from(built_in)).into());
    ui.set_external(Rc::new(VecModel::from(external)).into());
    ui.set_menu_external(Rc::new(VecModel::from(menu_external)).into());
}

fn visible_entries(app: &AppWindow) -> Vec<i32> {
    let ui = app.global::<RailOrder>();
    let shown = app.get_sources_shown();
    let health = app.global::<HealthUi>().get_rail_shown();
    let mut entries = vec![0];
    entries.extend(
        ui.get_built_in()
            .iter()
            .chain(ui.get_external().iter())
            .filter(|&i| {
                if i == -1 {
                    return health;
                }
                usize::try_from(i)
                    .ok()
                    .and_then(|i| shown.row_data(i))
                    .unwrap_or(false)
            }),
    );
    entries
}

fn adjacent(entries: &[i32], current: i32, steps: i32) -> i32 {
    if entries.is_empty() {
        return 0;
    }
    let at = entries
        .iter()
        .position(|&entry| entry == current)
        .unwrap_or(0);
    let target = (at as i64 + steps as i64).clamp(0, entries.len() as i64 - 1);
    entries[target as usize]
}

/// Loads the saved order and answers the menu's drags.
pub(super) fn install(app: &AppWindow) {
    let weak = app.as_weak();
    app.global::<RailOrder>()
        .on_adjacent(move |source, health, steps| {
            let Some(app) = weak.upgrade() else { return 0 };
            adjacent(
                &visible_entries(&app),
                if source == 0 && health { -1 } else { source },
                steps,
            )
        });
    let weak = app.as_weak();
    app.global::<RailOrder>()
        .on_position(move |source, health| {
            let Some(app) = weak.upgrade() else { return 0 };
            let current = if source == 0 && health { -1 } else { source };
            visible_entries(&app)
                .iter()
                .position(|&entry| entry == current)
                .unwrap_or(0) as i32
        });
    // Add-on sources that work behind another source never show in the
    // rail or its menu (see `SearchSource::in_rail`).
    let off_rail = crate::sources::off_rail_sources();
    let addons: Vec<String> = super::all_source_names()
        .into_iter()
        .skip(super::SOURCE_NAMES.len())
        .filter(|n| !off_rail.contains(n))
        .collect();
    let saved = crate::settings::rail_order().unwrap_or_default();
    ORDER.with(|o| *o.borrow_mut() = sections(&saved, &addons));
    publish(app, true);
    // Sign-ins and settings change while the app runs: the menu looks
    // again each time it opens.
    let weak = app.as_weak();
    app.global::<RailOrder>().on_refresh(move || {
        if let Some(app) = weak.upgrade() {
            publish(&app, true);
        }
    });
    let weak = app.as_weak();
    app.global::<RailOrder>().on_moved(move |source, steps| {
        let Some(app) = weak.upgrade() else { return };
        let name = if source == -1 {
            super::HEALTH_RAIL_NAME.to_string()
        } else {
            let Some(name) = super::all_source_names()
                .get(source.max(0) as usize)
                .cloned()
            else {
                return;
            };
            name
        };
        // The menu's External list leaves some sources out, so its steps
        // count along that list: move to where the source landing there is.
        let target = ORDER.with(|o| {
            let o = o.borrow();
            let list = if o.0.contains(&name) {
                o.0.clone()
            } else {
                MENU.with(|m| m.borrow().clone())
            };
            let from = list.iter().position(|n| *n == name)?;
            let to = (from as i32 + steps).clamp(0, list.len() as i32 - 1) as usize;
            list.get(to).cloned()
        });
        let Some(target) = target else { return };
        let all = ORDER.with(|o| {
            let mut o = o.borrow_mut();
            moved_to(&mut o, &name, &target);
            o.0.iter().chain(o.1.iter()).cloned().collect::<Vec<_>>()
        });
        crate::settings::set_rail_order(&all);
        publish(&app, false);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_navigation_follows_visible_order_and_stops_at_edges() {
        let entries = [0, -1, 9, 1, 14];
        assert_eq!(adjacent(&entries, 0, -1), 0);
        assert_eq!(adjacent(&entries, 0, 1), -1);
        assert_eq!(adjacent(&entries, -1, 1), 9);
        assert_eq!(adjacent(&entries, 14, 1), 14);
        assert_eq!(adjacent(&[0, 1], 0, 1), 1);
        assert_eq!(adjacent(&[], 0, 1), 0);
    }

    fn s(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn first_order_without_a_save() {
        let (b, e) = sections(&[], &s(&["Plex"]));
        assert_eq!(b, s(&BUILT_IN));
        assert_eq!(e.last().map(String::as_str), Some("Plex"));
    }

    #[test]
    fn saved_order_kept_and_new_sources_added_at_the_end() {
        let saved = s(&["Jam", "Plex", "Files", "TIDAL", "Gone"]);
        let (b, e) = sections(&saved, &s(&["Plex", "Soulseek"]));
        // An order saved before Library Health could move keeps it on top.
        assert_eq!(
            b,
            s(&["Library Health", "Jam", "Files", "Albums", "Recordings"])
        );
        assert_eq!(&e[..2], &s(&["Plex", "TIDAL"])[..]);
        assert_eq!(e.last().map(String::as_str), Some("Soulseek"));
        assert!(!e.contains(&"Gone".to_string()));
    }

    #[test]
    fn menu_offers_sources_switched_on_only() {
        let external = s(&["Spotify", "TIDAL", "SoundCloud", "Plex", "Jellyfin"]);
        // Opening: only what's in the rail, even if others are set up.
        let menu = offered(&external, &[], &s(&["Spotify", "TIDAL"]));
        assert_eq!(menu, s(&["Spotify", "TIDAL"]));
        // TIDAL switched off from the open menu stays listed till it closes.
        let menu = offered(&external, &menu, &s(&["Spotify"]));
        assert_eq!(menu, s(&["Spotify", "TIDAL"]));
    }

    #[test]
    fn moving_to_a_menu_neighbour_skips_sources_left_out() {
        let mut o = sections(&[], &s(&["Plex"]));
        // Spotify, TIDAL, Apple Music, SoundCloud, Mixcloud, Plex: the menu
        // shows Spotify and Plex, so one step down lands after Plex.
        moved_to(&mut o, "Spotify", "Plex");
        assert_eq!(o.1.last().map(String::as_str), Some("Spotify"));
        assert_eq!(o.1[0], "TIDAL");
    }

    #[test]
    fn collection_health_moves_like_a_built_in_source() {
        let saved = s(&["Files", "Library Health", "Jam"]);
        let (b, _) = sections(&saved, &[]);
        assert_eq!(
            b,
            s(&["Files", "Library Health", "Jam", "Albums", "Recordings"])
        );
    }

    #[test]
    fn moves_stay_in_their_section() {
        let mut o = sections(&[], &[]);
        moved(&mut o, "Jam", -10);
        assert_eq!(o.0[0], "Jam");
        moved(&mut o, "Spotify", 2);
        assert_eq!(
            o.1,
            s(&["TIDAL", "Apple Music", "Spotify", "SoundCloud", "Mixcloud"])
        );
        assert_eq!(o.0.len(), 5);
    }
}

//! Which side panel tabs show and in what order: the chooser that a
//! right-click on the tab titles opens (library_state.slint, `SideTabs`).
//!
//! The order and the switches are kept in settings.json under `side_tabs`,
//! by name. Queue, Lists, Info and Tags start switched on; Match, Tonight,
//! Notes, Requests and Lyrics are there to switch on. The Cues and
//! Checklist tabs (once Prep's) are gone, and the Playlist tab is part of
//! Lists: saved ones are dropped. Tabs saved under their old names
//! (Automix, Shortlist, Related) keep their places.

use opendj_i18n::{tr_static, tr_static_in};
use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, VecModel};

use crate::{AppWindow, CueList, SideTab, SideTabs};

/// Each tab's name, by its number as SidePanel's `tab` has it.
const NAMES: [&str; 12] = [
    tr_static!("Queue"),
    tr_static!("Lists"),
    tr_static_in!("tab", "Match"),
    tr_static!("Info"),
    tr_static!("Cues"),
    tr_static!("Checklist"),
    tr_static!("Lyrics"),
    // Lists showing one of the DJ's playlists: its own number, no title.
    tr_static!("Playlist"),
    tr_static!("Tags"),
    tr_static!("Notes"),
    tr_static!("Requests"),
    tr_static!("Tonight"),
];

/// What each tab is for, under its name in the chooser.
const ABOUT: [&str; 12] = [
    tr_static!("What plays next · Automix"),
    tr_static!("Picks, or a playlist to change"),
    tr_static!("Tracks that mix with the deck"),
    tr_static!("The track's fields and file"),
    "",
    "",
    tr_static!("The playing track's lyrics"),
    "",
    tr_static!("Tag tracks quickly"),
    tr_static!("A text pad for the gig"),
    tr_static!("Requests, must-plays, singers"),
    tr_static!("Played this session"),
];

/// The Lists tab showing a playlist (see `sidelist.rs`): the title bar
/// lists it as Lists.
const PLAYLIST: usize = 7;

/// A tab's number by name, including names it had before.
fn number(name: &str) -> Option<usize> {
    match name {
        "Automix" => Some(0),
        "Sidelist" | "Shortlist" => Some(1),
        "Related" => Some(2),
        _ => NAMES.iter().position(|n| *n == name),
    }
}

/// The tabs on a fresh install, in order, and whether each shows.
const DEFAULT: [(usize, bool); 9] = [
    (0, true),
    (1, true),
    (3, true),
    (8, true),
    (2, false),
    (11, false),
    (9, false),
    (10, false),
    (6, false),
];

/// Cues and Checklist: no longer shown. Playlist: part of Lists.
fn retired(tab: usize) -> bool {
    tab == 4 || tab == 5 || tab == PLAYLIST
}

/// The tab the title bar and the chooser list for tab `tab`.
fn listed_as(tab: usize) -> usize {
    if tab == PLAYLIST {
        1
    } else {
        tab
    }
}

/// Cues and Checklist were only in the Prep layout.
fn prep_only(tab: usize) -> bool {
    tab == 4 || tab == 5
}

thread_local! {
    static TABS: RefCell<Vec<(usize, bool)>> = RefCell::new(DEFAULT.to_vec());
}

/// The saved tabs, with any the save doesn't know (new in this version, or
/// a mangled file) added at the end.
fn from_saved(saved: Option<Vec<(String, bool)>>) -> Vec<(usize, bool)> {
    let Some(saved) = saved else {
        return DEFAULT.to_vec();
    };
    let mut tabs: Vec<(usize, bool)> = Vec::new();
    for (name, on) in saved {
        if let Some(i) = number(&name).filter(|&i| !retired(i)) {
            if !tabs.iter().any(|(t, _)| *t == i) {
                tabs.push((i, on));
            }
        }
    }
    for &(i, on) in DEFAULT.iter() {
        if !tabs.iter().any(|(t, _)| *t == i) {
            tabs.push((i, on));
        }
    }
    // One tab always shows.
    if !tabs.iter().any(|&(t, on)| on && !prep_only(t)) {
        tabs.iter_mut().for_each(|(t, on)| *on |= *t == 0);
    }
    tabs
}

/// The tabs the chooser lists, by their place in `tabs`.
fn listed(tabs: &[(usize, bool)], prep: bool) -> Vec<usize> {
    (0..tabs.len())
        .filter(|&k| prep || !prep_only(tabs[k].0))
        .collect()
}

/// Moves tab `tab` `steps` rows along the chooser's list; tabs it doesn't
/// list keep their places.
fn moved(tabs: &mut [(usize, bool)], prep: bool, tab: usize, steps: i32) {
    let slots = listed(tabs, prep);
    let Some(from) = slots.iter().position(|&k| tabs[k].0 == tab) else {
        return;
    };
    let to = (from as i32 + steps).clamp(0, slots.len() as i32 - 1) as usize;
    if to == from {
        return;
    }
    let mut order: Vec<(usize, bool)> = slots.iter().map(|&k| tabs[k]).collect();
    let item = order.remove(from);
    order.insert(to, item);
    for (&k, t) in slots.iter().zip(order) {
        tabs[k] = t;
    }
}

/// Switches tab `tab` on or off; the last one on in the list stays on.
fn toggled(tabs: &mut [(usize, bool)], prep: bool, tab: usize) {
    let on_count = listed(tabs, prep).iter().filter(|&&k| tabs[k].1).count();
    if let Some(t) = tabs.iter_mut().find(|(t, _)| *t == tab) {
        if t.1 && on_count <= 1 {
            return;
        }
        t.1 = !t.1;
    }
}

/// The first tab that shows, for when the open one goes away.
fn first_shown(tabs: &[(usize, bool)], prep: bool) -> usize {
    tabs.iter()
        .find(|&&(t, on)| on && (prep || !prep_only(t)))
        .map_or(0, |&(t, _)| t)
}

/// Whether tab `tab` is switched on and listed.
fn shows(tabs: &[(usize, bool)], prep: bool, tab: usize) -> bool {
    tabs.iter()
        .any(|&(t, on)| t == tab && on && (prep || !prep_only(t)))
}

fn publish(app: &AppWindow) {
    let tabs = TABS.with(|t| t.borrow().clone());
    let (mut pos, mut plain) = (0, 0);
    let rows: Vec<SideTab> = tabs
        .iter()
        .map(|&(i, on)| {
            let row = SideTab {
                name: opendj_i18n::translate_here("tab", NAMES[i]).into(),
                about: opendj_i18n::translate(ABOUT[i]).into(),
                i: i as i32,
                on,
                pos,
                pos_plain: if prep_only(i) { -1 } else { plain },
            };
            pos += 1;
            if !prep_only(i) {
                plain += 1;
            }
            row
        })
        .collect();
    let ui = app.global::<SideTabs>();
    ui.set_listed(pos);
    ui.set_listed_plain(plain);
    ui.set_on_count(tabs.iter().filter(|t| t.1).count() as i32);
    ui.set_on_count_plain(tabs.iter().filter(|t| t.1 && !prep_only(t.0)).count() as i32);
    ui.set_tabs(Rc::new(VecModel::from(rows)).into());
}

fn save() {
    TABS.with(|t| {
        let tabs: Vec<(&str, bool)> = t.borrow().iter().map(|&(i, on)| (NAMES[i], on)).collect();
        crate::settings::set_side_tabs(&tabs);
    });
}

/// Opens the first tab that shows if the open one was switched off, or is
/// Prep's outside Prep.
pub(super) fn keep_open_tab(app: &AppWindow, prep: bool) {
    let tab = listed_as(app.get_side_tab().max(0) as usize);
    let gone = TABS.with(|t| {
        let t = t.borrow();
        let known = t.iter().any(|&(i, _)| i == tab);
        // A tab switched off may stay open (Show Info opens Info), but not
        // one of Prep's outside Prep.
        (!prep && prep_only(tab)) || !known
    });
    if gone {
        let first = TABS.with(|t| first_shown(&t.borrow(), prep));
        app.set_side_tab(first as i32);
    }
}

/// Loads the saved tabs and answers the chooser.
pub(super) fn install(app: &AppWindow) {
    TABS.with(|t| *t.borrow_mut() = from_saved(crate::settings::side_tabs()));
    publish(app);
    // The panel opens on Automix; on the first tab that shows if that's off.
    let prep = app.global::<CueList>().get_prep();
    let first = TABS.with(|t| {
        let t = t.borrow();
        let open = listed_as(app.get_side_tab().max(0) as usize);
        (!shows(&t, prep, open)).then(|| first_shown(&t, prep))
    });
    if let Some(first) = first {
        app.set_side_tab(first as i32);
    }
    let ui = app.global::<SideTabs>();
    let weak = app.as_weak();
    ui.on_toggled(move |tab| {
        let Some(app) = weak.upgrade() else { return };
        let prep = app.global::<CueList>().get_prep();
        let tab = tab.max(0) as usize;
        let next = TABS.with(|t| {
            let mut t = t.borrow_mut();
            toggled(&mut t, prep, tab);
            // Switching off the open tab opens the first one left.
            let open = listed_as(app.get_side_tab().max(0) as usize);
            (open == tab && !shows(&t, prep, tab)).then(|| first_shown(&t, prep))
        });
        if let Some(next) = next {
            app.set_side_tab(next as i32);
        }
        save();
        publish(&app);
    });
    let weak = app.as_weak();
    ui.on_moved(move |tab, steps| {
        let Some(app) = weak.upgrade() else { return };
        let prep = app.global::<CueList>().get_prep();
        TABS.with(|t| moved(&mut t.borrow_mut(), prep, tab.max(0) as usize, steps));
        save();
        publish(&app);
    });
    let weak = app.as_weak();
    ui.on_reset(move || {
        let Some(app) = weak.upgrade() else { return };
        let prep = app.global::<CueList>().get_prep();
        TABS.with(|t| *t.borrow_mut() = DEFAULT.to_vec());
        let open = listed_as(app.get_side_tab().max(0) as usize);
        if !TABS.with(|t| shows(&t.borrow(), prep, open)) {
            app.set_side_tab(TABS.with(|t| first_shown(&t.borrow(), prep)) as i32);
        }
        save();
        publish(&app);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(tabs: &[(usize, bool)]) -> Vec<&'static str> {
        tabs.iter().map(|&(i, _)| NAMES[i]).collect()
    }

    #[test]
    fn fresh_install_shows_four_tabs() {
        let tabs = from_saved(None);
        assert_eq!(
            names(&tabs),
            ["Queue", "Lists", "Info", "Tags", "Match", "Tonight", "Notes", "Requests", "Lyrics"]
        );
        let on: Vec<&str> = tabs
            .iter()
            .filter(|t| t.1)
            .map(|&(i, _)| NAMES[i])
            .collect();
        assert_eq!(on, ["Queue", "Lists", "Info", "Tags"]);
        assert!(!shows(&tabs, false, 6));
        assert!(shows(&tabs, false, 3));
    }

    #[test]
    fn old_names_keep_their_places() {
        let saved = vec![
            ("Related".to_string(), true),
            ("Automix".to_string(), true),
            ("Playlist".to_string(), true),
            ("Shortlist".to_string(), false),
        ];
        let tabs = from_saved(Some(saved));
        assert_eq!(&names(&tabs)[..3], ["Match", "Queue", "Lists"]);
        assert_eq!(tabs[0], (2, true));
        assert_eq!(tabs[2], (1, false));
        // Playlist is part of Lists now.
        assert!(!names(&tabs).contains(&"Playlist"));
        // New tabs come after, Tags on.
        assert!(shows(&tabs, false, 8));
        assert!(!shows(&tabs, false, 9));
    }

    #[test]
    fn a_playlist_shown_counts_as_lists() {
        assert_eq!(listed_as(PLAYLIST), 1);
        assert_eq!(listed_as(3), 3);
    }

    #[test]
    fn saved_cues_and_checklist_tabs_are_dropped() {
        let saved = vec![
            ("Checklist".to_string(), true),
            ("Cues".to_string(), true),
            ("Info".to_string(), true),
        ];
        let tabs = from_saved(Some(saved));
        assert_eq!(tabs[0], (3, true));
        assert!(!names(&tabs).contains(&"Checklist"));
        assert!(!names(&tabs).contains(&"Cues"));
    }

    #[test]
    fn saved_order_kept_and_unknown_ones_filled_in() {
        let saved = vec![
            ("Info".to_string(), true),
            ("Bogus".to_string(), true),
            ("Automix".to_string(), false),
            ("Info".to_string(), false),
        ];
        let tabs = from_saved(Some(saved));
        assert_eq!(tabs[0], (3, true));
        assert_eq!(tabs[1], (0, false));
        assert_eq!(tabs.len(), DEFAULT.len());
        assert!(names(&tabs).contains(&"Lyrics"));
    }

    #[test]
    fn sidelist_saved_under_its_old_name_is_the_shortlist() {
        let saved = vec![("Sidelist".to_string(), false)];
        let tabs = from_saved(Some(saved));
        assert_eq!(tabs[0], (1, false));
    }

    #[test]
    fn nothing_on_turns_automix_on() {
        let saved = NAMES.iter().map(|n| (n.to_string(), false)).collect();
        let tabs = from_saved(Some(saved));
        assert!(shows(&tabs, false, 0));
    }

    #[test]
    fn moving_outside_prep_skips_prep_tabs() {
        let mut tabs = vec![(0, true), (4, true), (1, true), (5, true), (2, true)];
        // Queue down two of the listed rows: past Lists and Match.
        moved(&mut tabs, false, 0, 2);
        assert_eq!(
            tabs,
            vec![(1, true), (4, true), (2, true), (5, true), (0, true)]
        );
        moved(&mut tabs, false, 0, -10);
        assert_eq!(
            tabs,
            vec![(0, true), (4, true), (1, true), (5, true), (2, true)]
        );
    }

    #[test]
    fn last_tab_on_stays_on() {
        let mut tabs = vec![(0, true), (1, false), (4, true)];
        toggled(&mut tabs, false, 0);
        assert!(tabs[0].1);
        // In Prep, Cues counts, so Queue can go.
        toggled(&mut tabs, true, 0);
        assert!(!tabs[0].1);
        assert_eq!(first_shown(&tabs, true), 4);
    }
}

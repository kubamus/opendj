//! The side panel's Requests tab: one list for a gig of what guests ask
//! for, what must be played, what must not, and who sings next. Each line
//! is matched to the library: a track found can be dragged or loaded onto
//! a deck, one not found can go on Wanted. A request counts as played once
//! its track is played in this History session, or when marked so. A
//! track on a Do not play line says so on the deck that loads it.
//!
//! Kept in settings.json under `requests`.

use serde_json::{json, Value};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use super::*;
use crate::{RequestRow, RequestsUi};

/// What a request is, in the order the kind chips show.
pub(super) const KINDS: [&str; 4] = ["Guest", "Must", "Sing", "Never"];
const NEVER: i32 = 3;

const KEY: &str = "requests";

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Request {
    /// What was asked for, as typed: "Artist - Title", or a title.
    pub(super) text: String,
    /// An index into [`KINDS`].
    pub(super) kind: i32,
    /// Who asked, when, or the singer.
    pub(super) note: String,
    /// When it was marked played by hand (Unix seconds).
    pub(super) done: Option<i64>,
    /// Marked not played: its track playing tonight doesn't count.
    pub(super) unplayed: bool,
}

#[derive(Default)]
pub(super) struct Requests {
    pub(super) list: Vec<Request>,
    /// Each request's track in the library, as an index into `library`.
    pub(super) matched: Vec<Option<usize>>,
    loaded: bool,
    /// The tab is open: what is played shows on it as it happens.
    pub(super) shown: bool,
}

fn from_json(v: &Value) -> Vec<Request> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|r| {
                    Some(Request {
                        text: r["text"].as_str()?.to_string(),
                        kind: (r["kind"].as_i64().unwrap_or(0) as i32).clamp(0, NEVER),
                        note: r["note"].as_str().unwrap_or_default().to_string(),
                        done: r["done"].as_i64(),
                        unplayed: r["unplayed"].as_bool().unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn to_json(list: &[Request]) -> Value {
    json!(list
        .iter()
        .map(|r| json!({
            "text": r.text,
            "kind": r.kind,
            "note": r.note,
            "done": r.done,
            "unplayed": r.unplayed,
        }))
        .collect::<Vec<_>>())
}

/// Lower case, letters and digits only, one space between words.
fn plain(s: &str) -> String {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The two halves of "Artist - Title" (or "Title by Artist"), if typed so.
fn halves(text: &str) -> Option<(String, String)> {
    for sep in [" - ", " – ", " — "] {
        if let Some((a, b)) = text.split_once(sep) {
            return Some((a.trim().to_string(), b.trim().to_string()));
        }
    }
    let lower = text.to_lowercase();
    lower.find(" by ").map(|at| {
        (
            text[at + 4..].trim().to_string(),
            text[..at].trim().to_string(),
        )
    })
}

/// How well a track (its plain title and artist) answers a request; 0 for
/// not at all, higher is better.
fn score(text: &str, title: &str, artist: &str) -> u32 {
    let whole = plain(text);
    if whole.is_empty() {
        return 0;
    }
    let fits = |want_title: &str, want_artist: &str| -> u32 {
        let (t, a) = (plain(want_title), plain(want_artist));
        if t.is_empty() || !title.contains(&t) || !(a.is_empty() || artist.contains(&a)) {
            return 0;
        }
        // The same title beats one that only holds it ("Intro (Remix)").
        if title == t {
            3
        } else {
            2
        }
    };
    match halves(text) {
        // Either way round: "Artist - Title" or "Title - Artist".
        Some((a, b)) => fits(&b, &a).max(fits(&a, &b)),
        None => fits(&whole, "").saturating_sub(1),
    }
}

impl Browser {
    pub(super) fn install_requests(
        app: &AppWindow,
        with: &(impl Fn(&dyn Fn(&mut Browser)) + Clone + 'static),
    ) {
        let ui = app.global::<RequestsUi>();
        ui.set_kinds(ModelRc::new(VecModel::from(
            KINDS
                .iter()
                .map(|k| SharedString::from(*k))
                .collect::<Vec<_>>(),
        )));
        let w = with.clone();
        ui.on_add(move |text, kind, note| {
            w(&|b| b.add_request(text.trim(), kind, note.trim()));
        });
        let w = with.clone();
        ui.on_remove(move |i| {
            w(&|b| {
                b.change_request(i, |list, i| {
                    list.remove(i);
                })
            })
        });
        let w = with.clone();
        ui.on_set_kind(move |i, kind| {
            w(&|b| b.change_request(i, |list, i| list[i].kind = kind.clamp(0, NEVER)))
        });
        let w = with.clone();
        ui.on_set_played(move |i, on| {
            w(&|b| {
                let now = chrono::Utc::now().timestamp();
                // Its track played tonight: marking it not played sets that
                // play aside for this request.
                let tonight = b
                    .request_track(i)
                    .is_some_and(|t| b.played.at.contains_key(&b.library[t].id));
                b.change_request(i, |list, i| {
                    list[i].done = on.then_some(now);
                    list[i].unplayed = !on && tonight;
                });
            })
        });
        let w = with.clone();
        ui.on_load(move |i| {
            w(&|b| {
                if let Some(t) = b.request_track(i) {
                    b.load_to_free_deck(t);
                }
            })
        });
        let w = with.clone();
        ui.on_find(move |i| {
            w(&|b| {
                if let Some(r) = usize::try_from(i).ok().and_then(|i| b.requests.list.get(i)) {
                    let text = r.text.clone();
                    b.find_in_library(&text);
                }
            })
        });
        let w = with.clone();
        ui.on_want(move |i| w(&|b| b.want_request(i)));
        let w = with.clone();
        ui.on_clear_played(move || {
            w(&|b| {
                let played: Vec<bool> = (0..b.requests.list.len())
                    .map(|i| b.request_played(i).is_some())
                    .collect();
                let mut at = 0;
                b.requests.list.retain(|_| {
                    at += 1;
                    !played[at - 1]
                });
                b.requests_changed();
            })
        });
    }

    /// The requests, read once the library is up.
    fn requests_loaded(&mut self) {
        if !self.requests.loaded {
            self.requests.loaded = true;
            self.requests.list = from_json(&crate::settings::load()[KEY]);
        }
    }

    fn add_request(&mut self, text: &str, kind: i32, note: &str) {
        if text.is_empty() {
            return;
        }
        self.requests_loaded();
        self.requests.list.insert(
            0,
            Request {
                text: text.to_string(),
                kind: kind.clamp(0, NEVER),
                note: note.to_string(),
                done: None,
                unplayed: false,
            },
        );
        self.requests_changed();
    }

    fn change_request(&mut self, i: i32, change: impl FnOnce(&mut Vec<Request>, usize)) {
        self.requests_loaded();
        let Ok(i) = usize::try_from(i) else { return };
        if i < self.requests.list.len() {
            change(&mut self.requests.list, i);
            self.requests_changed();
        }
    }

    /// Saves the list and shows it.
    fn requests_changed(&mut self) {
        crate::settings::set(KEY, to_json(&self.requests.list));
        self.refresh_requests();
    }

    /// Request `i`'s track in the library, if one answers it.
    fn request_track(&self, i: i32) -> Option<usize> {
        usize::try_from(i)
            .ok()
            .and_then(|i| self.requests.matched.get(i).copied().flatten())
    }

    /// The tracks of the Requests tab's rows, for dragging them.
    pub(super) fn request_tracks(&self) -> Vec<Option<usize>> {
        self.requests.matched.clone()
    }

    /// When request `i` was played: marked by hand, or its track played
    /// in this session.
    fn request_played(&self, i: usize) -> Option<i64> {
        let r = self.requests.list.get(i)?;
        if r.unplayed {
            return None;
        }
        r.done.or_else(|| {
            let t = self.requests.matched.get(i).copied().flatten()?;
            self.played.at.get(&self.library[t].id).copied()
        })
    }

    /// The library track that best answers `text`.
    fn answer(&self, text: &str) -> Option<usize> {
        let mut best: Option<(u32, u8, usize)> = None;
        for (i, t) in self.library.iter().enumerate() {
            if is_browsed(t) {
                continue;
            }
            let s = score(text, &plain(&t.title), &plain(&t.artist));
            if s == 0 {
                continue;
            }
            let better = best.is_none_or(|(bs, br, _)| (s, t.rating) > (bs, br));
            if better {
                best = Some((s, t.rating, i));
            }
        }
        best.map(|(_, _, i)| i)
    }

    /// Fills the tab again while it is open.
    pub(super) fn refresh_requests_shown(&mut self) {
        if self.requests.shown {
            self.refresh_requests();
        }
    }

    /// Opens or leaves the tab; it is filled on opening.
    pub(super) fn requests_tab_shown(&mut self, shown: bool) {
        if shown != self.requests.shown {
            self.requests.shown = shown;
            if shown {
                self.refresh_requests();
            }
        }
    }

    /// Whether track `id` is on a Do not play line.
    pub(super) fn never_play(&mut self, id: usize) -> bool {
        self.requests_loaded();
        if self.requests.list.iter().all(|r| r.kind != NEVER) {
            return false;
        }
        if self.requests.matched.len() != self.requests.list.len() {
            self.refresh_requests();
        }
        self.never_on_list(id)
    }

    /// Whether track `id` is on a Do not play line, as last matched.
    pub(super) fn never_on_list(&self, id: usize) -> bool {
        self.requests
            .list
            .iter()
            .zip(&self.requests.matched)
            .any(|(r, m)| r.kind == NEVER && m.is_some_and(|t| self.library[t].id == id))
    }

    /// Matches the requests to the library and fills the tab.
    pub(super) fn refresh_requests(&mut self) {
        self.requests_loaded();
        let matched: Vec<Option<usize>> = self
            .requests
            .list
            .iter()
            .map(|r| self.answer(&r.text))
            .collect();
        self.requests.matched = matched;
        let Some(app) = self.app.upgrade() else {
            return;
        };
        let rows: Vec<RequestRow> = (0..self.requests.list.len())
            .map(|i| {
                let r = &self.requests.list[i];
                let track = self.requests.matched[i].map(|t| &self.library[t]);
                let played = self.request_played(i);
                let (title, artist) = match track {
                    Some(t) => (t.title.clone(), t.artist.clone()),
                    None => match halves(&r.text) {
                        Some((a, t)) => (t, a),
                        None => (r.text.clone(), String::new()),
                    },
                };
                RequestRow {
                    kind: r.kind,
                    title: title.into(),
                    artist: artist.into(),
                    note: r.note.clone().into(),
                    found: track.is_some(),
                    played: played.is_some(),
                    when: played
                        .map(|at| self.played_clock(at))
                        .unwrap_or_default()
                        .into(),
                }
            })
            .collect();
        let ui = app.global::<RequestsUi>();
        let waiting = (0..self.requests.list.len())
            .filter(|&i| self.request_played(i).is_none() && self.requests.list[i].kind != NEVER)
            .count();
        ui.set_waiting(waiting as i32);
        ui.set_rows(ModelRc::new(VecModel::from(rows)));
    }

    /// Puts a request with no track on Wanted, to buy or download.
    fn want_request(&mut self, i: i32) {
        let Some(r) = usize::try_from(i)
            .ok()
            .and_then(|i| self.requests.list.get(i))
        else {
            return;
        };
        let (artist, title) = halves(&r.text).unwrap_or((String::new(), r.text.clone()));
        let Some(db) = &self.db else { return };
        // A made-up page, so the same request goes on Wanted once.
        let page = format!("opendj-request:{}", plain(&r.text).replace(' ', "-"));
        if let Err(e) = db.add_wanted("Request", &artist, &title, &page) {
            eprintln!("can't add the request to Wanted: {e}");
        }
        self.store.wanted = db.wanted().unwrap_or_default();
        if self.shows_wanted() {
            self.refresh_rows();
        }
    }

    /// Shows the whole library, searched for `text`.
    pub(super) fn find_in_library(&mut self, text: &str) {
        self.leave_for_collection();
        self.current_node = self
            .nodes
            .iter()
            .position(|n| matches!(n.contents, Contents::All))
            .unwrap_or(0);
        self.filter.clear_all();
        let words = match halves(text) {
            Some((a, b)) => format!("{a} {b}"),
            None => text.to_string(),
        };
        self.search = words.clone();
        if let Some(app) = self.app.upgrade() {
            app.global::<crate::StoreUi>().set_search_text(words.into());
        }
        self.after_jump();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_drops_case_and_marks() {
        assert_eq!(plain("Love On Top!"), "love on top");
        assert_eq!(plain("  Beyoncé -- Love "), "beyoncé love");
    }

    #[test]
    fn requests_split_either_way() {
        assert_eq!(
            halves("Beyoncé - Love On Top"),
            Some(("Beyoncé".into(), "Love On Top".into()))
        );
        assert_eq!(
            halves("September by Earth, Wind & Fire"),
            Some(("Earth, Wind & Fire".into(), "September".into()))
        );
        assert_eq!(halves("Dancing Queen"), None);
    }

    #[test]
    fn matching_prefers_the_same_title() {
        let exact = score("Beyoncé - Love On Top", "love on top", "beyoncé");
        let remix = score("Beyoncé - Love On Top", "love on top remix", "beyoncé");
        assert!(exact > remix && remix > 0);
        // Typed the other way round.
        assert!(score("Love On Top - Beyoncé", "love on top", "beyoncé") > 0);
        // The wrong artist doesn't answer.
        assert_eq!(score("Adele - Love On Top", "love on top", "beyoncé"), 0);
        // A title alone matches any artist.
        assert!(score("Dancing Queen", "dancing queen", "abba") > 0);
        assert_eq!(score("", "dancing queen", "abba"), 0);
    }

    #[test]
    fn requests_round_trip_through_settings() {
        let list = vec![
            Request {
                text: "ABBA - Dancing Queen".into(),
                kind: 2,
                note: "Priya".into(),
                done: None,
                unplayed: false,
            },
            Request {
                text: "Cha Cha Slide".into(),
                kind: NEVER,
                note: String::new(),
                done: Some(1_700_000_000),
                unplayed: true,
            },
        ];
        assert_eq!(from_json(&to_json(&list)), list);
    }
}

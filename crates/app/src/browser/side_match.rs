//! The side panel's Match tab (once Related): for the track playing now,
//! or the one selected in the list, its linked versions, the tracks played
//! next to it in the history, then the tracks in the library that mix
//! best with it, by the fewest key steps and the smallest tempo change
//! (Keep going's measure). A track dropped on the tab is linked to it.

use opendj_i18n::tr_str;
use std::collections::HashSet;

use super::track_menu::main_artist;
use super::*;
use crate::keep_going::{self as kg, Item};
use crate::MatchUi;

/// How many tracks the "Mixes well" section lists.
const SUGGESTED: usize = 30;

/// What "Mixes well" was worked out for, so it is only worked out again
/// when that changes.
#[derive(Clone, PartialEq)]
pub(super) struct MatchStamp {
    at: usize,
    bpm: u64,
    key: Option<opendj_engine::key::Key>,
    mixing: opendj_engine::key::Mixing,
    loaded: [Option<usize>; NUM_DECKS],
    played: usize,
    tracks: usize,
}

/// Settings: whether Match follows the selected track instead of the
/// track playing now.
const FOLLOW_KEY: &str = "match_follows_selection";

/// Whether Match was last left following the selected track.
pub(super) fn follows_selection_saved() -> bool {
    crate::settings::load()[FOLLOW_KEY]
        .as_bool()
        .unwrap_or(false)
}

impl Browser {
    /// Wires the Match tab's switch: the deck or the selected track.
    pub(super) fn install_match(
        app: &AppWindow,
        with: &(impl Fn(&dyn Fn(&mut Browser)) + Clone + 'static),
    ) {
        let ui = app.global::<MatchUi>();
        ui.set_selection(follows_selection_saved());
        let w = with.clone();
        ui.on_set_selection(move |selection| {
            w(&|b| {
                crate::settings::set(FOLLOW_KEY, serde_json::json!(selection));
                b.match_selection = selection;
                if let Some(app) = b.app.upgrade() {
                    app.global::<MatchUi>().set_selection(selection);
                }
                b.refresh_side();
            })
        });
    }

    /// The track Match is about: the one playing now, unless it follows
    /// the selection or nothing is loaded; then the selected one.
    fn match_subject(&self) -> Option<usize> {
        if !self.match_selection {
            if let Some(i) = self
                .playing_reference()
                .and_then(|(id, ..)| self.index_of.get(&id).copied())
            {
                return Some(i);
            }
        }
        self.linked_to
    }

    /// Fills the Match tab.
    pub(super) fn refresh_linked(&mut self, app: &AppWindow) {
        self.linked.clear();
        let subject_at = self.match_subject();
        self.match_subject = subject_at;
        let (mut linked, mut history) = (Vec::new(), Vec::new());
        if let (Some(t), Some(db)) = (subject_at.map(|i| &self.library[i]), &self.db) {
            let index = |ids: Vec<usize>| -> Vec<usize> {
                ids.into_iter()
                    .filter_map(|id| self.index_of.get(&id).copied())
                    .collect()
            };
            linked = index(db.linked(t.id).unwrap_or_default());
            history = index(db.played_with(t.id).unwrap_or_default());
            history.retain(|i| !linked.contains(i));
        }
        let mut skip: HashSet<usize> = linked.iter().chain(&history).copied().collect();
        skip.extend(subject_at);
        let suggested = subject_at
            .map(|i| self.mixes_well(i, &skip))
            .unwrap_or_default();
        let mut rows = Vec::new();
        for (heading, ids) in [
            ("Versions", &linked),
            (tr_str!("Played with"), &history),
            (tr_str!("Mixes well"), &suggested),
        ] {
            if ids.is_empty() {
                continue;
            }
            self.linked.push(None);
            rows.push(SideRow {
                heading: heading.into(),
                ..Default::default()
            });
            for &i in ids {
                self.linked.push(Some(i));
                rows.push(self.side_row(i));
            }
        }
        self.link_rows = if linked.is_empty() {
            0
        } else {
            linked.len() + 1
        };
        app.set_side_total(match subject_at.map(|i| &self.library[i]) {
            Some(t) if t.artist.is_empty() => t.title.clone().into(),
            Some(t) => format!("{} - {}", t.artist, t.title).into(),
            None => SharedString::new(),
        });
        app.set_side_rows(ModelRc::new(VecModel::from(rows)));
    }

    /// The library's tracks that mix best after track `at`, leaving out
    /// `skip`, what is on a deck, what was played this session and
    /// streamed tracks.
    fn mixes_well(&mut self, at: usize, skip: &HashSet<usize>) -> Vec<usize> {
        let t = &self.library[at];
        let playing = self.playing_reference().filter(|(id, ..)| *id == t.id);
        // The deck's key, shifted or sped up, when it is the track playing.
        let after = Item {
            bpm: t.bpm,
            key: playing
                .and_then(|(_, _, k)| k)
                .or_else(|| opendj_engine::key::Key::parse(&t.key)),
            artist: main_artist(&t.artist).to_lowercase(),
        };
        let mixing = self.key_rules.0;
        let stamp = MatchStamp {
            at,
            bpm: after.bpm.to_bits(),
            key: after.key,
            mixing,
            loaded: self.loaded,
            played: self.played.at.len(),
            tracks: self.library.len(),
        };
        if let Some((s, picks)) = &self.match_cache {
            if *s == stamp {
                let picks = picks.clone();
                return picks.into_iter().filter(|i| !skip.contains(i)).collect();
            }
        }
        let mut scored: Vec<(f64, usize)> = (0..self.library.len())
            .filter(|&i| i != at)
            .filter(|&i| {
                let u = &self.library[i];
                !is_browsed(u)
                    && u.bpm > 0.0
                    && !self.loaded.contains(&Some(u.id))
                    && !self.played.at.contains_key(&u.id)
            })
            .map(|i| {
                let u = &self.library[i];
                let item = Item {
                    bpm: u.bpm,
                    key: opendj_engine::key::Key::parse(&u.key),
                    artist: main_artist(&u.artist).to_lowercase(),
                };
                // Better rated first among equals.
                let rated = f64::from(u.rating.min(5)) * 0.05;
                (kg::cost(&after, &item, mixing) - rated, i)
            })
            .collect();
        let n = SUGGESTED.min(scored.len());
        if n > 0 {
            scored.select_nth_unstable_by(n - 1, |a, b| a.0.total_cmp(&b.0));
        }
        scored.truncate(n);
        scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let picks: Vec<usize> = scored.into_iter().map(|(_, i)| i).collect();
        self.match_cache = Some((stamp, picks.clone()));
        picks.into_iter().filter(|i| !skip.contains(i)).collect()
    }

    /// Links a track dropped on the Match tab to the track it is about.
    pub(super) fn link(&mut self, index: usize) {
        let Some(subject) = self.match_subject else {
            return;
        };
        if subject == index {
            return;
        }
        self.adopt(&[subject, index]);
        let Some(db) = &self.db else {
            return;
        };
        let _ = db.link(self.library[subject].id, self.library[index].id);
        // Picking the dragged track up selected it; go back to the one the
        // tab follows.
        if let (Some(app), Some(row)) = (
            self.app.upgrade(),
            self.linked_to
                .and_then(|l| self.rows.iter().position(|r| *r == Some(l))),
        ) {
            app.set_current_track(row as i32);
        }
        self.refresh_side();
    }

    /// Unlinks a row of the Match tab; the other rows stay, as they are
    /// what was played or what mixes.
    pub(super) fn unlink_row(&mut self, row: usize) {
        let is_link = row < self.link_rows;
        let (Some(subject), Some(Some(other)), Some(db)) =
            (self.match_subject, self.linked.get(row).copied(), &self.db)
        else {
            return;
        };
        if is_link {
            let _ = db.unlink(self.library[subject].id, self.library[other].id);
            self.refresh_side();
        }
    }
}

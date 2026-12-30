//! Smart Cues on the decks: hot cues placed from the loaded track's
//! phrases (see `opendj_engine::smart_cues`), shown on the pads but not
//! saved until the DJ keeps them. Editing any of them keeps the whole set.
//!
//! Each deck's Smart Cues button shows or takes off the set for the track
//! on that deck only. The "Smart Cues on every track" setting (off unless
//! chosen) is what a deck does until its button is pressed.
//!
//! With "Hide own cues" on, the Smart cues take their whole bank: the DJ's
//! own cues there stay saved but off the pads while the set is shown, and
//! turn into memory cues if the set is kept, so none is lost.

use super::{Browser, CueWatch};
use crate::settings;
use opendj_engine::phrases;
use opendj_engine::smart_cues::{self as smart, SLOTS};
use opendj_engine::track::{Hotcue, Track};
use opendj_engine::MEMORY_CUE;
use opendj_engine::NUM_DECKS;

/// Settings keys.
pub const ON_KEY: &str = "smart_cues";
pub const BANK_KEY: &str = "smart_cues_bank";
pub const COUNT_KEY: &str = "smart_cues_count";
pub const HIDE_KEY: &str = "smart_cues_hide";

/// How Smart cues go on the pads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placing {
    /// 0 = bank A, 1 = bank B (the default).
    pub bank: usize,
    /// How many of the eight to place.
    pub count: usize,
    /// Whether they cover the DJ's own cues in their bank.
    pub hide: bool,
}

/// The Smart Cues settings, whether or not they are on.
pub fn placing() -> Placing {
    Placing {
        bank: settings::number(BANK_KEY, 1.0).clamp(0.0, 1.0) as usize,
        count: settings::number(COUNT_KEY, SLOTS as f64).clamp(1.0, SLOTS as f64) as usize,
        hide: settings::flag(HIDE_KEY, false),
    }
}

/// The Smart Cues settings, or None while Smart Cues are off.
pub fn chosen() -> Option<Placing> {
    settings::flag(ON_KEY, false).then(placing)
}

/// Whether a deck shows Smart cues: what its button chose for the track
/// (`choice`), else the "on every track" setting.
pub(super) fn wanted(choice: Option<bool>, every_track: bool) -> bool {
    choice.unwrap_or(every_track)
}

/// How deck watch `w` places Smart cues now, or None while it shows none.
fn wanted_for(w: &CueWatch) -> Option<Placing> {
    wanted(w.smart_on, settings::flag(ON_KEY, false)).then(placing)
}

/// The Smart cues for a track with cues `own`, phrases `found`, placed as
/// `how` says.
pub(super) fn smart_set(
    t: &Track,
    found: &[phrases::Phrase],
    own: &[Hotcue],
    how: Placing,
) -> Vec<Hotcue> {
    let bank = how.bank * SLOTS..(how.bank + 1) * SLOTS;
    let own: Vec<Hotcue> = own
        .iter()
        .filter(|c| !(how.hide && bank.contains(&c.number)))
        .cloned()
        .collect();
    smart::on_pads(&smart::phrases_set(t, found), &own, how.bank, how.count)
}

/// The DJ's own cues the Smart cues cover (with "Hide own cues").
fn hidden<'a>(w: &'a CueWatch) -> impl Iterator<Item = &'a Hotcue> + 'a {
    w.saved
        .iter()
        .filter(|c| w.smart.iter().any(|s| s.number == c.number))
}

/// The cues the deck shows: the saved ones the Smart cues don't cover,
/// and the Smart cues.
pub(super) fn shown(w: &CueWatch) -> Vec<Hotcue> {
    let mut cues: Vec<Hotcue> = w
        .saved
        .iter()
        .filter(|c| !w.smart.iter().any(|s| s.number == c.number))
        .cloned()
        .collect();
    cues.extend(w.smart.iter().cloned());
    cues
}

/// Adds the own cues the Smart cues covered to `cues` as memory cues, for
/// when the set is kept: their pads now hold Smart cues.
pub(super) fn keep_hidden(w: &CueWatch, cues: &mut Vec<Hotcue>) {
    let covered: Vec<Hotcue> = hidden(w).cloned().collect();
    for mut c in covered {
        if cues
            .iter()
            .any(|k| k.number == c.number && k.seconds == c.seconds && k.end == c.end)
        {
            continue;
        }
        c.number = cues
            .iter()
            .filter(|k| k.is_memory())
            .map(|k| k.number + 1)
            .max()
            .unwrap_or(MEMORY_CUE);
        cues.push(c);
    }
}

fn same(a: &Hotcue, b: &Hotcue) -> bool {
    a.number == b.number && (a.seconds - b.seconds).abs() < 1e-6 && a.end == b.end
}

/// Takes the Smart cues still on their pads out of `now` (the cues on the
/// pads), so they aren't saved; once the DJ moved or cleared one, the set
/// is kept and `now` saves every one left with its name and colour.
pub(super) fn settle(w: &mut CueWatch, now: &mut Vec<Hotcue>) {
    if w.smart.is_empty() {
        return;
    }
    if w.smart.iter().all(|s| now.iter().any(|c| same(c, s))) {
        now.retain(|c| !w.smart.iter().any(|s| same(c, s)));
        // Own cues under the Smart cues stay as they were.
        now.extend(hidden(w).cloned());
        now.sort_by_key(|c| c.number);
    } else {
        keep_hidden(w, now);
        kept(w);
    }
}

/// The Smart cues on the pads were kept: they are the DJ's cues now, so
/// none is left to show or take off.
pub(super) fn kept(w: &mut CueWatch) {
    if !w.smart.is_empty() {
        w.smart.clear();
        w.smart_on = Some(false);
    }
}

impl Browser {
    /// Places the Smart cues on deck `deck`'s pads once its track `t` is
    /// settled, places them again when the settings change, and takes the
    /// unsaved ones off when the deck's Smart Cues are switched off. Called
    /// every frame.
    pub(super) fn place_smart_cues(&mut self, deck: usize, t: &Track) {
        let want = wanted_for(&self.watch[deck]);
        if self.watch[deck].smart_for == want {
            return;
        }
        let set = match want {
            Some(how) => {
                let ready = phrases::waveform_ready(t);
                let found = if ready {
                    phrases::detect(t)
                } else {
                    phrases::stored(t)
                };
                if !ready && (found.is_empty() || t.bpm <= 0.0) {
                    // Still being analysed: try again once its tempo and
                    // phrases are in.
                    return;
                }
                smart_set(t, &found, &self.watch[deck].saved, how)
            }
            None => Vec::new(),
        };
        // The set shown before comes off its pads, giving back own cues
        // it covered.
        let old = std::mem::take(&mut self.watch[deck].smart);
        for c in &old {
            match self.watch[deck].saved.iter().find(|s| s.number == c.number) {
                Some(own) => self.set_pad(deck, own),
                None => self.clear_pad(deck, c.number),
            }
        }
        for c in &set {
            self.set_pad(deck, c);
        }
        let w = &mut self.watch[deck];
        w.smart = set;
        w.smart_for = want;
    }

    /// The deck's Smart Cues button: shows the Smart cues for the track on
    /// deck `deck`, or takes off the ones not kept. Other decks stay as
    /// they are, and the deck's next track follows the setting again.
    pub(super) fn toggle_smart(&mut self, deck: usize) {
        if deck >= NUM_DECKS || self.loaded[deck].is_none() {
            return;
        }
        let w = &mut self.watch[deck];
        // Only a library track's cues are watched and can be kept.
        if w.track.map(|(id, _)| id) != self.loaded[deck] {
            return;
        }
        w.smart_on = Some(wanted_for(w).is_none());
    }

    /// Whether each deck's Smart Cues button is lit: only with a library
    /// track on the deck, the one the button can act on.
    pub(super) fn smart_lit(&self) -> Vec<bool> {
        self.watch
            .iter()
            .zip(&self.loaded)
            .map(|(w, loaded)| {
                loaded.is_some() && w.track.map(|(id, _)| id) == *loaded && wanted_for(w).is_some()
            })
            .collect()
    }

    /// The Smart Cues bank menu on deck `deck`, for the bank it shows:
    /// 0 keeps the Smart cues shown, 1 fills the bank's empty pads with
    /// Smart cues, 2 sorts the bank's cues by time, 3 clears the bank.
    pub(super) fn smart_bank(&mut self, deck: usize, action: i32) {
        if deck >= NUM_DECKS || self.loaded[deck].is_none() {
            return;
        }
        let bank = self.cues.decks[deck].bank.get().clamp(0.0, 1.0) as usize;
        let pads = bank * SLOTS..(bank + 1) * SLOTS;
        match action {
            0 => self.change_cues(deck, |_| {}),
            1 => {
                let Some(t) = self.cue_track(deck).cloned() else {
                    return;
                };
                let found = phrases::stored(&t);
                let set = smart::phrases_set(&t, &found);
                self.change_cues(deck, |cues| {
                    let mut free = pads
                        .clone()
                        .filter(|n| !cues.iter().any(|c| c.number == *n))
                        .collect::<Vec<_>>()
                        .into_iter();
                    for c in set {
                        if cues
                            .iter()
                            .any(|k| !k.is_memory() && (k.seconds - c.seconds).abs() < 0.05)
                        {
                            continue;
                        }
                        let Some(number) = free.next() else { break };
                        cues.push(Hotcue {
                            number,
                            seconds: c.seconds,
                            name: c.name,
                            end: None,
                            color: c.color,
                        });
                    }
                });
            }
            2 => self.change_cues(deck, |cues| {
                let mut bank_cues: Vec<&mut Hotcue> = cues
                    .iter_mut()
                    .filter(|c| pads.contains(&c.number))
                    .collect();
                bank_cues.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
                for (c, n) in bank_cues.into_iter().zip(pads.clone()) {
                    c.number = n;
                }
                cues.sort_by_key(|c| c.number);
            }),
            3 => self.change_cues(deck, |cues| cues.retain(|c| !pads.contains(&c.number))),
            _ => {}
        }
    }

    /// Saves Smart cues on the tracks on list rows `first` to `last` (see
    /// `picked_rows`), from their stored phrases, as the Smart Cues
    /// settings place them. Tracks with no phrases yet are skipped.
    pub(super) fn save_smart_rows(&mut self, first: i32, last: i32) {
        let how = placing();
        let mut saved = 0;
        for i in self.picked_rows(first, last) {
            let t = self.library[i].clone();
            let found = phrases::stored(&t);
            if found.is_empty() || t.bpm <= 0.0 {
                continue;
            }
            // A track on a deck changes there, so the deck agrees.
            let on_deck = (0..NUM_DECKS).find(|&d| {
                self.loaded[d] == Some(t.id) && self.watch[d].track.map(|(id, _)| id) == Some(t.id)
            });
            let own = match on_deck {
                Some(d) => self.watch[d].saved.clone(),
                None => t.info.hotcues.clone(),
            };
            let set = smart_set(&t, &found, &own, how);
            if set.is_empty() {
                continue;
            }
            let watch = CueWatch {
                saved: own,
                smart: set,
                ..Default::default()
            };
            let mut cues = shown(&watch);
            keep_hidden(&watch, &mut cues);
            cues.sort_by_key(|c| c.number);
            saved += 1;
            if let Some(d) = on_deck {
                self.change_cues(d, |c| *c = cues);
                continue;
            }
            if let Some(db) = &mut self.db {
                if let Err(e) = db.save_cues(t.id, &cues) {
                    eprintln!("can't save the cues: {e}");
                    continue;
                }
            }
            let mut e = (*t).clone();
            e.info.hotcues = cues;
            self.library[i] = std::sync::Arc::new(e);
        }
        if saved > 0 {
            self.refresh_rows_keeping_current();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(number: usize, seconds: f64, name: &str) -> Hotcue {
        Hotcue {
            number,
            seconds,
            name: name.into(),
            ..Default::default()
        }
    }

    /// A deck with own cues on pads 9 and 12, and Smart cues covering 9
    /// and 10 (as "Hide own cues" places them).
    fn watch() -> CueWatch {
        CueWatch {
            saved: vec![cue(8, 10.0, "Mine"), cue(11, 50.0, "Also mine")],
            smart: vec![cue(8, 0.5, "Intro"), cue(9, 31.5, "Build")],
            ..Default::default()
        }
    }

    #[test]
    fn a_decks_button_wins_over_the_every_track_setting() {
        // Untouched, a deck follows the setting.
        assert!(!wanted(None, false));
        assert!(wanted(None, true));
        // The button shows the set on its deck with the setting off, and
        // takes it off with the setting on.
        assert!(wanted(Some(true), false));
        assert!(!wanted(Some(false), true));
    }

    #[test]
    fn a_kept_set_leaves_nothing_to_show() {
        let mut w = watch();
        w.smart_on = Some(true);
        kept(&mut w);
        assert!(w.smart.is_empty());
        assert_eq!(w.smart_on, Some(false));
        // A deck that showed no set keeps following the setting.
        let mut plain = CueWatch::default();
        kept(&mut plain);
        assert_eq!(plain.smart_on, None);
    }

    #[test]
    fn hidden_own_cues_stay_saved_while_the_set_is_shown() {
        let mut w = watch();
        let shown = shown(&w);
        assert_eq!(
            shown.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["Also mine", "Intro", "Build"]
        );
        // The pads hold what's shown: nothing to save.
        let mut now = shown;
        settle(&mut w, &mut now);
        assert_eq!(now, w.saved);
        assert_eq!(w.smart.len(), 2);
    }

    #[test]
    fn keeping_the_set_turns_covered_cues_into_memory_cues() {
        let mut w = watch();
        // The DJ moved the Build cue: the set is kept.
        let mut now = vec![
            cue(8, 0.5, "Intro"),
            cue(9, 33.0, "Build"),
            cue(11, 50.0, "Also mine"),
        ];
        settle(&mut w, &mut now);
        assert!(w.smart.is_empty());
        let mine = now.iter().find(|c| c.name == "Mine").expect("kept");
        assert_eq!(mine.number, MEMORY_CUE);
        assert_eq!(mine.seconds, 10.0);
    }

    #[test]
    fn an_own_cue_the_same_as_its_smart_cue_is_not_doubled() {
        let w = CueWatch {
            saved: vec![cue(8, 0.5, "Intro")],
            smart: vec![cue(8, 0.5, "Intro")],
            ..Default::default()
        };
        let mut cues = shown(&w);
        keep_hidden(&w, &mut cues);
        assert_eq!(cues.len(), 1);
    }
}

//! The library as the rest of the app sees it: missing-file checks, the
//! library itself, Automix and lookups.

use super::*;
use opendj_i18n::tr;

impl Browser {
    /// Replaces the collection, e.g. when the library has been brought up
    /// to date with the music folder.
    /// Looks for every collection track's file on a thread of its own, so
    /// a drive that is asleep, slow or gone doesn't hold up the window;
    /// [`Browser::poll_missing`] marks what it finds.
    pub fn check_missing(&mut self) {
        let paths: Vec<PathBuf> = self
            .library
            .iter()
            .filter(|t| !is_browsed(t))
            .filter_map(|t| file_path(t).map(Path::to_path_buf))
            .collect();
        if paths.is_empty() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let started = std::thread::Builder::new()
            .name("missing files".into())
            .spawn(move || {
                let checked = paths
                    .into_iter()
                    .map(|p| {
                        let missing = !p.exists();
                        (p, missing)
                    })
                    .collect();
                let _ = tx.send(checked);
            });
        if started.is_ok() {
            self.missing_check = Some(rx);
        }
    }

    /// Marks the missing files once the check started by
    /// [`Browser::check_missing`] is done.
    pub fn poll_missing(&mut self) {
        let Some(checked) = self
            .missing_check
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
        else {
            return;
        };
        self.missing_check = None;
        self.mark_missing(&checked);
    }

    /// Marks the tracks whose files the start-up check couldn't find, and
    /// takes the mark off any found again. Paths the library doesn't have
    /// (any more) are passed over.
    pub fn mark_missing(&mut self, checked: &[(PathBuf, bool)]) {
        let mut changed = 0;
        for (path, missing) in checked {
            let Some(&i) = self.path_index.get(path) else {
                continue;
            };
            if self.library[i].info.missing == *missing {
                continue;
            }
            let mut t = (*self.library[i]).clone();
            t.info.missing = *missing;
            self.indexed[i] = Indexed::new(&t);
            self.library[i] = Arc::new(t);
            changed += 1;
        }
        if changed == 0 {
            return;
        }
        // What the relink index knows of the files found has changed.
        self.relink_files = Default::default();
        self.refresh_health();
        if self.tree == COLLECTION && !self.health_view {
            self.reload_tree(None);
        } else {
            self.collection_stale = true;
            self.refresh_rows_keeping_current();
        }
    }

    pub fn set_library(&mut self, mut library: Vec<Arc<Track>>) {
        let paths: HashSet<PathBuf> = library
            .iter()
            .filter_map(|t| file_path(t).map(Path::to_path_buf))
            .collect();
        // Files shown in Files stay, unless the collection has them now.
        library.extend(
            self.library
                .iter()
                .filter(|t| is_browsed(t) && file_path(t).is_some_and(|p| !paths.contains(p)))
                .cloned(),
        );
        if let Ok(mut known) = self.files.reader.collection.write() {
            *known = paths;
        }
        // Nothing is known yet about the file of a new or relinked track.
        let new: HashSet<usize> = library
            .iter()
            .filter(|t| {
                let before = self.index_of.get(&t.id).map(|&i| &self.library[i]);
                before.is_none_or(|b| file_path(b) != file_path(t))
            })
            .map(|t| t.id)
            .collect();
        for &id in &new {
            self.health.set_file(id, None, None);
        }
        self.alike
            .retain(|(a, b)| !new.contains(a) && !new.contains(b));
        self.covers_found.retain(|(id, _)| !new.contains(id));
        self.path_index = library
            .iter()
            .enumerate()
            .filter_map(|(i, t)| Some((file_path(t)?.to_path_buf(), i)))
            .collect();
        self.index_of = library.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
        self.indexed = library.iter().map(|t| Indexed::new(t)).collect();
        self.library = library;
        self.side[0].clear();
        self.load_sidelist();
        self.folders = crate::settings::stage_folders();
        self.mixed_sets = crate::settings::mixed_sets_folder();
        self.read_pending_moves();
        self.queue_triage_analysis();
        self.queue_key_redetection();
        self.file_reader_retried = false;
        self.refresh_health();
        self.refresh_dupes();
        if let Some(db) = &self.db {
            self.store.wanted = db.wanted().unwrap_or_default();
        }
        self.load_marks();
        self.show_review_average();
        let tree = self.collection_tree();
        if self.tree == COLLECTION {
            self.nodes = tree;
            self.current_node = self.first_node(self.history_tab);
            self.other_tab_node = self.first_node(!self.history_tab);
        } else {
            let sort = self.parked.get(&COLLECTION).map_or((1, true), |p| p.sort);
            self.parked.insert(
                COLLECTION,
                Parked {
                    nodes: tree,
                    current: 0,
                    sort,
                },
            );
        }
        if matches!(self.tree, ALBUMS | MIXED_SETS) {
            self.rebuild_folder_tree(self.tree);
        }
        if let Some(app) = self.app.upgrade() {
            app.set_current_track(-1);
        }
        self.refresh_tree();
        self.refresh_rows();
        self.refresh_side();
        // A page's tracks are library indices, so it is made again.
        if self.pages_open() {
            self.refresh_page();
        }
    }

    /// The track at `index` on the Automix list.
    pub fn automix_at(&self, index: usize) -> Option<Arc<Track>> {
        let i = *self.side[0].get(index)?;
        self.library.get(i).cloned()
    }

    /// Takes a track off the Automix list once Automix has played it.
    pub fn remove_from_automix(&mut self, id: usize) {
        let Some(&index) = self.index_of.get(&id) else {
            return;
        };
        if let Some(i) = self.side[0].iter().position(|&t| t == index) {
            self.side[0].remove(i);
            self.refresh_side();
        }
    }

    /// Moves the track with id `id` to the end of the Automix list.
    pub fn requeue_in_automix(&mut self, id: usize) {
        let Some(&index) = self.index_of.get(&id) else {
            return;
        };
        if let Some(i) = self.side[0].iter().position(|&t| t == index) {
            let t = self.side[0].remove(i);
            self.side[0].push(t);
            self.refresh_side();
        }
    }

    /// Puts the Automix list in `order`, leaving the first `fixed` tracks
    /// where they are. Returns the note the panel shows, with Undo.
    pub fn order_automix(&mut self, order: crate::automix_order::Order, fixed: usize) -> String {
        use crate::automix_order::{self as o, Item};
        let list = &self.side[0];
        let items: Vec<Item> = list
            .iter()
            .map(|&i| {
                let t = &self.library[i];
                Item {
                    bpm: t.bpm,
                    key: Key::parse(&t.key),
                }
            })
            .collect();
        let mut seed = [0u8; 8];
        let _ = getrandom::fill(&mut seed);
        let mut state = u64::from_le_bytes(seed) | 1;
        let mut random = move || {
            // xorshift64*
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11
        };
        let picked = o::order(&items, fixed, order, self.key_rules.0, &mut random);
        let ordered: Vec<usize> = picked.iter().map(|&i| list[i]).collect();
        self.automix_before_order = Some(std::mem::replace(&mut self.side[0], ordered));
        self.refresh_side();
        tr!("Put in order: {}", order.name())
    }

    /// Puts the Automix list back as it was before the last Order pick, if
    /// it still holds the same tracks.
    pub fn undo_automix_order(&mut self) {
        let Some(before) = self.automix_before_order.take() else {
            return;
        };
        let (mut a, mut b) = (before.clone(), self.side[0].clone());
        a.sort_unstable();
        b.sort_unstable();
        if a == b {
            self.side[0] = before;
            self.refresh_side();
        }
    }

    pub fn automix_len(&self) -> usize {
        self.side[0].len()
    }

    /// Moves the track with id `id` to place `to` on the Automix list.
    /// Returns whether it was on the list.
    pub fn move_in_automix(&mut self, id: usize, to: usize) -> bool {
        let Some(&index) = self.index_of.get(&id) else {
            return false;
        };
        let list = &mut self.side[0];
        let Some(from) = list.iter().position(|&t| t == index) else {
            return false;
        };
        let t = list.remove(from);
        list.insert(to.min(list.len()), t);
        self.refresh_side();
        true
    }

    /// Puts the Automix list in `order`, leaving the tracks Automix holds
    /// (playing and waiting) at the top. Returns the note with Undo.
    pub fn order_automix_for(
        &mut self,
        automix: &crate::automix::AutoMix,
        order: crate::automix_order::Order,
    ) -> String {
        let top: Vec<usize> = (0..3)
            .filter_map(|i| self.automix_at(i))
            .map(|t| t.id)
            .collect();
        let fixed = automix.fixed(&top);
        self.order_automix(order, fixed)
    }

    /// Collection tracks that `text` finds, with the browser's search
    /// syntax (`bpm:120-124`, `key:8A`, `crate:Warm-up`, ...), sorted by
    /// title, at most `limit` from place `offset`, with how many there were
    /// in all. Empty text finds the whole collection.
    pub fn find_tracks(&self, text: &str, offset: usize, limit: usize) -> (Vec<Arc<Track>>, usize) {
        let q = Query::parse(text.trim());
        let mut found = self.search(&q, None);
        let all = found.len();
        found.sort_by_cached_key(|&i| {
            let t = &self.library[i];
            (t.title.to_lowercase(), t.artist.to_lowercase())
        });
        let tracks = found
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|i| self.library[i].clone())
            .collect();
        (tracks, all)
    }

    /// Puts the track with id `id` on the Automix list at place `at`, or at
    /// the end. Returns whether there is such a track.
    pub fn add_to_automix_at(&mut self, id: usize, at: Option<usize>) -> bool {
        let Some(&index) = self.index_of.get(&id) else {
            return false;
        };
        self.adopt(&[index]);
        let list = &mut self.side[0];
        match at {
            Some(at) => list.insert(at.min(list.len()), index),
            None => list.push(index),
        }
        self.refresh_side();
        true
    }

    /// Whether Undo can put back the Automix list's last Order pick.
    pub fn can_undo_automix_order(&self) -> bool {
        self.automix_before_order.is_some()
    }

    /// The collection track with id `id`.
    pub fn track_by_id(&self, id: usize) -> Option<&Arc<Track>> {
        self.index_of.get(&id).map(|&i| &self.library[i])
    }

    /// A track's album art thumbnail, once found (as in the list).
    pub fn cover_of(&self, track: &Track) -> Option<slint::Image> {
        self.art.get(track)
    }

    /// Whether keys are shown in Camelot notation.
    pub fn camelot(&self) -> bool {
        self.camelot
    }
}

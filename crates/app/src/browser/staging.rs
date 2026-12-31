//! The stages in the browser (see [`opendj_library::stages`]): Inbox, In
//! Prep and Play Ready, listed under Library Health's Intake, and moving
//! tracks between them from the track menu, a Health page's buttons or by
//! dropping them on a stage.

use opendj_i18n::{tr, tr_str};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use opendj_engine::{Source, Track};
use opendj_library::query::Indexed;
use opendj_library::stages::{self, Stage};
use opendj_library::Change;

use super::{file_path, is_browsed, Browser, Contents, Node, Undo, KIND_INBOX, KIND_TRIAGE};
use crate::analysis_queue::AnalysisQueue;
use crate::{settings, LibraryEdit};

/// The settings key holding the detector the library's analysed keys were
/// last queued to be found with (see [`Browser::queue_key_redetection`]).
pub(crate) const REDETECTED: &str = "keys_redetected_with";

/// The settings key listing the files whose analysis gave no energy (see
/// [`unmeasurable`]).
const UNMEASURABLE: &str = "energy_unmeasurable";

/// An analysed track whose energy hasn't been measured.
fn needs_energy(t: &Track) -> bool {
    !t.info.missing && t.bpm > 0.0 && t.info.energy.is_none()
}

/// Whether analysing `t` measured an energy, loudness or loudness range
/// the library's `entry` doesn't hold yet. One not measured this time
/// never takes a stored one away.
pub(super) fn newly_measured(entry: &Track, t: &Track) -> bool {
    let (had, now) = (&entry.info, &t.info);
    [
        (had.energy, now.energy),
        (had.lufs, now.lufs),
        (had.loudness_range, now.loudness_range),
    ]
    .iter()
    .any(|(had, now)| now.is_some() && had != now)
}

/// Copies what analysing `t` measured into the library's entry `e`.
pub(super) fn keep_measures(e: &mut Track, t: &Track) {
    e.info.energy = t.info.energy.or(e.info.energy);
    e.info.lufs = t.info.lufs.or(e.info.lufs);
    e.info.loudness_range = t.info.loudness_range.or(e.info.loudness_range);
}

/// The files (their paths as text) whose analysis found no energy to
/// measure (silence): they aren't queued for it again at every start.
/// Analyzing one by hand still tries again.
fn unmeasurable() -> HashSet<String> {
    settings::read(|v| {
        v[UNMEASURABLE]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str().map(String::from))
            .collect()
    })
}

/// The tracks the quiet pass at start should measure the energy of: those
/// that need it, but for the files it was tried on without a result.
fn to_measure<'a>(
    tracks: impl Iterator<Item = &'a Arc<Track>>,
    tried: &HashSet<String>,
) -> Vec<&'a Arc<Track>> {
    tracks
        .filter(|t| {
            needs_energy(t)
                && !file_path(t).is_some_and(|p| tried.contains(p.to_string_lossy().as_ref()))
        })
        .collect()
}

/// Whether a track's key came from analysis, or it was analysed and has
/// none: not from tags, an import or the DJ. Tracks from before the key's
/// source was kept count when they were analysed; the analysis checks
/// their tags again.
fn key_from_analysis(t: &Track) -> bool {
    !t.info.missing
        && match t.info.key_detected {
            Some(detected) => detected,
            None => t.bpm > 0.0,
        }
}

/// The stages with work left, as Library Health's Intake lists them:
/// Play Ready is where tracks end up, a filter on the track list.
pub(super) fn stage_nodes() -> Vec<Node> {
    [(Stage::Inbox, KIND_INBOX), (Stage::Triage, KIND_TRIAGE)]
        .into_iter()
        .map(|(stage, kind)| Node::new(stage.title(), 0, kind, Contents::Stage(stage)))
        .collect()
}

/// The number `LibraryEdit.stage-of` gives a stage.
pub(super) fn stage_number(stage: &str) -> i32 {
    match Stage::from_name(stage) {
        None => 0,
        Some(Stage::Inbox) => 1,
        Some(Stage::Triage) => 2,
        Some(Stage::Collection) => 3,
    }
}

fn stage_from_number(n: i32) -> Option<Stage> {
    match n {
        1 => Some(Stage::Inbox),
        2 => Some(Stage::Triage),
        3 => Some(Stage::Collection),
        _ => None,
    }
}

/// What the menu and the undo line call a change.
pub(super) fn change_label(stage: Stage) -> &'static str {
    match stage {
        Stage::Inbox => tr_str!("To Inbox"),
        Stage::Triage => tr_str!("To Prep"),
        Stage::Collection => tr_str!("To Play Ready"),
    }
}

impl Browser {
    pub(super) fn install_staging(
        edit: &LibraryEdit,
        with: &(impl Fn(&dyn Fn(&mut Browser)) + Clone + 'static),
    ) {
        let w = with.clone();
        edit.on_stage_of(move |row| {
            let stage = std::cell::Cell::new(0);
            w(&|b| {
                let n = b
                    .rows
                    .get(row as usize)
                    .copied()
                    .flatten()
                    .and_then(|i| b.library.get(i))
                    .map_or(0, |t| stage_number(&t.info.stage));
                stage.set(n);
            });
            stage.get()
        });
        let w = with.clone();
        edit.on_set_stage(move |first, last, stage| {
            w(&|b| {
                let Some(stage) = stage_from_number(stage) else {
                    return;
                };
                let indices = b.chosen_tracks(first.max(0) as usize, last.max(0) as usize);
                b.change_stage(&indices, stage);
            })
        });
        let w = with.clone();
        edit.on_undo_stage(move || w(&|b| b.undo_stage()));
    }

    /// Whether `t` is at `stage`.
    pub(super) fn at_stage(&self, t: &Track, stage: Stage) -> bool {
        t.info.stage == stage.name() && !is_browsed(t)
    }

    /// Reads which files are waiting to move, and where to.
    pub(super) fn read_pending_moves(&mut self) {
        self.pending_moves = self
            .db
            .as_ref()
            .and_then(|db| db.pending_moves().ok())
            .unwrap_or_default()
            .into_iter()
            .map(|m| (m.track, m.to))
            .collect();
    }

    /// The stage a row of the tree stands for.
    pub(super) fn stage_at(&self, row: usize) -> Option<Stage> {
        match &self.nodes.get(*self.visible_nodes.get(row)?)?.contents {
            Contents::Stage(stage) => Some(*stage),
            _ => None,
        }
    }

    /// Moves library tracks (indices into `library`) to `stage`. The
    /// stage is saved at once; files move now if the DJ has file moves on,
    /// else their moves wait (see [`opendj_library::Library::apply_moves`]).
    /// Going from the inbox to triage, a file is renamed "Artist - Title
    /// (Remix)". A file already somewhere in the stage's folder stays.
    pub(super) fn change_stage(&mut self, indices: &[usize], stage: Stage) {
        if !self.folders.is_set() || !self.saved() {
            return;
        }
        self.adopt(indices);
        let rename = stage == Stage::Triage && settings::rename_to_triage();
        let mut planned: HashSet<PathBuf> = HashSet::new();
        let mut picked: Vec<(usize, Option<PathBuf>)> = Vec::new();
        for &i in indices {
            let Some(t) = self.library.get(i).filter(|t| !is_browsed(t)) else {
                continue;
            };
            let Some(path) = file_path(t) else { continue };
            let here = self.folders.stage_of(path) == Some(stage);
            let to = if here {
                None
            } else {
                let from_inbox = matches!(t.info.stage.as_str(), "" | "inbox");
                let name = (rename && from_inbox)
                    .then(|| stages::clean_name(t, path))
                    .flatten();
                stages::destination(&self.folders, stage, path, name.as_deref(), |p| {
                    p.exists() || planned.contains(p) || self.path_index.contains_key(p)
                })
            };
            if let Some(to) = &to {
                planned.insert(to.clone());
            }
            picked.push((i, to));
        }
        if picked.is_empty() {
            return;
        }
        let Some(db) = &mut self.db else { return };
        let changes: Vec<Change> = picked
            .iter()
            .map(|(i, to)| Change {
                track: self.library[*i].id,
                to: to.clone(),
            })
            .collect();
        let batch = match db.change_stage(&changes, stage) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("can't change the stage: {e}");
                return;
            }
        };
        let failed: HashSet<PathBuf> = if settings::move_files() {
            match db.apply_moves() {
                Ok(r) => r
                    .failed
                    .into_iter()
                    .map(|(path, why)| {
                        eprintln!("can't move {}: {why}", path.display());
                        path
                    })
                    .collect(),
                Err(e) => {
                    eprintln!("can't move files: {e}");
                    return;
                }
            }
        } else {
            HashSet::new()
        };
        let moving = settings::move_files();
        for (i, to) in &picked {
            let mut t = (*self.library[*i]).clone();
            t.info.stage = stage.name().into();
            if let (true, Some(to), Some(from)) = (moving, to, file_path(&t).map(Path::to_path_buf))
            {
                if !failed.contains(&from) {
                    self.path_index.remove(&from);
                    self.path_index.insert(to.clone(), *i);
                    t.source = Source::File(to.clone());
                }
            }
            self.indexed[*i] = Indexed::new(&t);
            self.library[*i] = Arc::new(t);
        }
        self.read_pending_moves();
        let label = change_label(stage);
        let n = picked.len();
        self.undo = Some(Undo {
            batch: Some(batch),
            text: tr!("Undo {} ({})", label, super::health::tracks(n)),
            restore: Vec::new(),
            changes: None,
            relinked: Vec::new(),
            lists: Vec::new(),
        });
        if stage == Stage::Triage {
            let tracks: Vec<Arc<Track>> = picked
                .iter()
                .map(|(i, _)| self.library[*i].clone())
                .collect();
            self.analysis.add(&tracks);
        }
        self.refresh_tree();
        self.refresh_rows();
        self.refresh_prep();
    }

    /// Takes back the last stage change (stages, file moves and all), or
    /// the last merge of copies.
    fn undo_stage(&mut self) {
        let Some(undo) = self.undo.take() else {
            return;
        };
        if !undo.lists.is_empty() {
            self.restore_lists(undo.lists);
            return;
        }
        if let Some(batch) = undo.changes {
            self.undo_tag_changes(batch);
            if undo.batch.is_none() && undo.restore.is_empty() && undo.relinked.is_empty() {
                return;
            }
        }
        if !undo.relinked.is_empty() {
            self.unlink(&undo.relinked);
            return;
        }
        if undo.batch.is_none() && undo.restore.is_empty() {
            return;
        }
        let Some(db) = &mut self.db else { return };
        let report = match undo.batch.map(|b| db.undo_batch(b)) {
            None => Default::default(),
            Some(Ok(r)) => r,
            Some(Err(e)) => {
                eprintln!("can't undo: {e}");
                return;
            }
        };
        for (path, why) in &report.failed {
            eprintln!("can't move {} back: {why}", path.display());
        }
        if !undo.restore.is_empty() {
            if let Err(e) = db.restore_tracks(Some(&undo.restore)) {
                eprintln!("can't bring the copies back: {e}");
            }
            self.health_status = format!(
                "{} back in your library.",
                super::health::tracks(undo.restore.len())
            );
            self.reload_library();
            self.refresh_tree();
            self.refresh_rows();
            return;
        }
        // Stages and paths come back from the library as it is now (only
        // those: whether files are there isn't looked at again).
        let tracks = match db.all_tracks(|_| true) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("can't read the library: {e}");
                return;
            }
        };
        let by_id: HashMap<usize, Track> = tracks.into_iter().map(|t| (t.id, t)).collect();
        self.read_pending_moves();
        for i in 0..self.library.len() {
            let Some(saved) = by_id.get(&self.library[i].id) else {
                continue;
            };
            let current = &self.library[i];
            if saved.info.stage == current.info.stage && file_path(saved) == file_path(current) {
                continue;
            }
            let mut t = (**current).clone();
            t.info.stage = saved.info.stage.clone();
            if let (Some(old), Some(new)) = (file_path(current), file_path(saved)) {
                if old != new {
                    self.path_index.remove(old);
                    self.path_index.insert(new.to_path_buf(), i);
                }
            }
            t.source = saved.source.clone();
            self.indexed[i] = Indexed::new(&t);
            self.library[i] = Arc::new(t);
        }
        self.refresh_tree();
        self.refresh_rows();
        self.refresh_prep();
    }

    /// Shows the track menu's stage lines as things are now.
    pub(super) fn refresh_stage_ui(&self, edit: &LibraryEdit) {
        edit.set_stages(self.folders.is_set() && self.saved());
        let undo = self.undo.as_ref().map_or("", |u| u.text.as_str());
        edit.set_undo_text(undo.into());
        crate::app_menu::set_undo_text(undo);
    }

    /// Queues the tracks in triage that still need their tempo or key.
    pub(super) fn queue_triage_analysis(&mut self) {
        let triage: Vec<Arc<Track>> = self
            .library
            .iter()
            .filter(|t| self.at_stage(t, Stage::Triage) && AnalysisQueue::needs(t))
            .cloned()
            .collect();
        self.analysis.add(&triage);
    }

    /// Once the key detector differs from the one the library's keys were
    /// last found with (a new default), queues every track whose key came
    /// from analysis, so its key is found again in the background. Keys from
    /// tags, imports and the DJ stay; tracks are queued once per detector.
    pub(super) fn queue_key_redetection(&mut self) {
        let detector = opendj_engine::key::detector().id();
        // Before this was kept, keys were found with the detector picked
        // in the settings, or the old default, Standard.
        let before = settings::number(REDETECTED, settings::number("key_detector", 0.0));
        let redetect = before as u8 != detector;
        // Tracks analysed before energy was measured get it in the same
        // quiet pass, from their cached analysis and their audio.
        let measure: HashSet<usize> = if opendj_engine::energy::enabled() {
            to_measure(self.library.iter(), &unmeasurable())
                .iter()
                .map(|t| t.id)
                .collect()
        } else {
            HashSet::new()
        };
        let tracks: Vec<Arc<Track>> = self
            .library
            .iter()
            .filter(|t| matches!(t.source, Source::File(_)) && !is_browsed(t))
            .filter(|t| (redetect && key_from_analysis(t)) || measure.contains(&t.id))
            .cloned()
            .collect();
        self.analysis.add_quietly(&tracks);
        if redetect {
            settings::set(REDETECTED, serde_json::json!(detector));
        }
    }

    /// Remembers the files background analysis couldn't measure the energy
    /// of, so [`Self::queue_key_redetection`] leaves them be from now on.
    /// They are written down in one go once the queue is empty, and not
    /// while a deck plays: each write saves the whole settings file.
    fn note_unmeasurable(&mut self) {
        self.unmeasured.extend(self.analysis.take_unmeasured());
        if self.unmeasured.is_empty()
            || self.analysis.progress().is_some()
            || opendj_engine::background::playing()
        {
            return;
        }
        let mut tried = unmeasurable();
        let before = tried.len();
        let ids = std::mem::take(&mut self.unmeasured);
        tried.extend(
            ids.iter()
                .filter_map(|id| self.index_of.get(id))
                .filter_map(|&i| file_path(&self.library[i]))
                .map(|p| p.to_string_lossy().into_owned()),
        );
        if tried.len() != before {
            let mut paths: Vec<String> = tried.into_iter().collect();
            paths.sort();
            settings::set(UNMEASURABLE, serde_json::json!(paths));
        }
    }

    /// Saves what background analysis found since last time, then the
    /// covers found online for the tracks analysed.
    ///
    /// Tracks that finish close together are saved and shown together, at
    /// most every [`super::analysis::APPLY_EVERY`], so a long batch doesn't
    /// keep the UI busy.
    pub fn poll_analysis(&mut self) {
        if self.energy_scale_changed() {
            let was_off = self.places_scale.is_none();
            self.refresh_rows();
            // Turned on: analysed tracks without energy get it now.
            if was_off && self.places_scale.is_some() {
                self.queue_key_redetection();
            }
        }
        let finished = self.analysis.take();
        self.note_unmeasurable();
        let due = self
            .analysis_shown
            .due(finished, self.analysis.progress().is_none());
        // While a deck plays, a few at a time so no tick runs over a frame.
        let playing = opendj_engine::background::playing();
        let done = self.analysis_shown.slice(due, playing);
        let changed = !done.is_empty();
        if changed {
            for t in &done {
                self.learn_background(t);
            }
            let done: Vec<Option<Arc<Track>>> =
                done.into_iter().map(|t| Some(Arc::new(t))).collect();
            self.learn_analysis(&done);
        }
        if self.analysis_shown.tree_due(changed, playing) {
            self.refresh_tree();
        }
        for (id, data) in self.analysis.take_covers() {
            if let Some(&i) = self.index_of.get(&id) {
                if let Err(e) = self.keep_found_cover(i, &data) {
                    eprintln!("can't keep the cover found: {e}");
                }
            }
        }
        for id in self.analysis.take_lyrics() {
            self.lyrics_saved(id);
        }
        self.show_analysis();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analysed(bpm: f64) -> Track {
        Track {
            id: 1,
            artist: String::new(),
            title: String::new(),
            album: String::new(),
            genre: String::new(),
            rating: 0,
            bpm,
            key: "8A".into(),
            duration: 200.0,
            first_beat: 0.0,
            source: Source::File(PathBuf::from("/music/a.flac")),
            waveform: Default::default(),
            audio: None,
            cover: None,
            grid: Default::default(),
            info: Default::default(),
        }
    }

    #[test]
    fn a_track_whose_only_news_is_its_energy_is_kept_and_not_queued_again() {
        // Its grid came from an import, so analysis changes neither its
        // tempo nor its key: only the energy and loudness are new.
        let mut entry = analysed(120.0);
        entry.info.fixed_grid = true;
        entry.info.grid_from = "rekordbox".into();
        assert!(needs_energy(&entry));
        let mut found = entry.clone();
        found.info.energy = Some(0.6);
        found.info.lufs = Some(-9.5);
        found.info.loudness_range = Some(4.0);
        assert!(newly_measured(&entry, &found));
        keep_measures(&mut entry, &found);
        assert_eq!(entry.info.energy, Some(0.6));
        assert_eq!(entry.info.lufs, Some(-9.5));
        assert_eq!(entry.info.loudness_range, Some(4.0));
        // Kept: the next start has nothing to queue it for, and the same
        // result again is no news.
        assert!(!needs_energy(&entry));
        assert!(!newly_measured(&entry, &found));
        // An analysis that measured nothing takes nothing away.
        let bare = analysed(120.0);
        assert!(!newly_measured(&entry, &bare));
        keep_measures(&mut entry, &bare);
        assert_eq!(entry.info.energy, Some(0.6));
    }

    #[test]
    fn files_with_no_energy_to_measure_are_tried_once() {
        let silent = Arc::new(analysed(120.0));
        let mut other = analysed(124.0);
        other.id = 2;
        other.source = Source::File(PathBuf::from("/music/b.flac"));
        let tracks = [silent, Arc::new(other)];
        assert_eq!(to_measure(tracks.iter(), &HashSet::new()).len(), 2);
        let tried = HashSet::from(["/music/a.flac".to_string()]);
        let left = to_measure(tracks.iter(), &tried);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, 2);
    }

    #[test]
    fn only_keys_from_analysis_are_found_again() {
        let mut t = analysed(120.0);
        // From before the key's source was kept: analysed, so it counts.
        assert!(key_from_analysis(&t));
        t.info.key_detected = Some(false);
        assert!(!key_from_analysis(&t));
        t.info.key_detected = Some(true);
        assert!(key_from_analysis(&t));
        t.info.missing = true;
        assert!(!key_from_analysis(&t));
        // Never analysed and no source kept: left to a load or Prep.
        assert!(!key_from_analysis(&analysed(0.0)));
    }

    #[test]
    fn changes_are_named_by_where_tracks_go() {
        assert_eq!(change_label(Stage::Inbox), "To Inbox");
        assert_eq!(change_label(Stage::Triage), "To Prep");
        assert_eq!(change_label(Stage::Collection), "To Play Ready");
    }

    #[test]
    fn intake_lists_the_stages_with_work_left() {
        let stages: Vec<_> = stage_nodes().into_iter().map(|n| n.contents).collect();
        assert_eq!(stages.len(), 2);
        assert!(matches!(stages[1], Contents::Stage(Stage::Triage)));
    }
}

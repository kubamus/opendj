//! File › Export › YouTube Chapters…: a set's tracklist as chapters to
//! paste into a video's description (`0:00 Artist - Title`, the first at
//! 0:00, following YouTube's rules; see `opendj_engine::set_chapters`).
//!
//! A history session gets its times from when each track was played, so a
//! set streamed or filmed without openDJ recording it still gets chapters;
//! the file is saved where the DJ picks. A recording in Mixed Sets gets
//! them from the `.cue` beside it, and the file is written next to it.

use opendj_i18n::tr;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use opendj_engine::set_chapters::{self, Chapter, Play, YoutubeNote};
use opendj_library::playlist_files::file_name;
use opendj_library::ListEntry;

use super::{file_path, mix_export, Browser, Contents, COLLECTION, MIXED_SETS};
use crate::LibraryEdit;

/// Saves picked in the folder dialog, answered on its thread: the history
/// session and what happened.
pub(super) struct State {
    tx: Sender<(i64, String)>,
    rx: Receiver<(i64, String)>,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { tx, rx }
    }
}

/// What had to change to meet YouTube's rules, as sentences after the
/// status (each with a space before it).
pub(super) fn youtube_note(notes: &[YoutubeNote]) -> String {
    notes
        .iter()
        .map(|n| match n {
            YoutubeNote::TooFew => {
                tr!(" YouTube shows chapters only when there are three or more.")
            }
            YoutubeNote::Joined(1) => {
                tr!(" One track under 10 seconds was joined to the one before.")
            }
            YoutubeNote::Joined(n) => {
                tr!(
                    " {} tracks under 10 seconds were joined to the one before.",
                    n
                )
            }
        })
        .collect()
}

/// The name of the chapters file for a set called `name`.
fn chapters_file(name: &str) -> String {
    format!("{} - YouTube chapters.txt", file_name(name))
}

/// Writes the chapters to `path`, shows the file, and says what happened.
fn write(path: &Path, text: &str, note: &str) -> String {
    match std::fs::write(path, text) {
        Ok(()) => {
            crate::files::reveal(path);
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            tr!("Saved {}.{}", name, note)
        }
        Err(e) => tr!("Couldn't save the YouTube chapters: {}", e),
    }
}

impl Browser {
    pub(super) fn install_youtube_chapters(
        edit: &LibraryEdit,
        with: &(impl Fn(&dyn Fn(&mut Browser)) + Clone + 'static),
    ) {
        let w = with.clone();
        edit.on_export_youtube_chapters(move |folder, track| {
            w(&|b| b.export_youtube_chapters(folder, track))
        });
    }

    fn export_youtube_chapters(&mut self, folder: i32, track: i32) {
        if self.tree == MIXED_SETS {
            self.recording_chapters(track);
            return;
        }
        let node = usize::try_from(folder)
            .ok()
            .and_then(|f| self.visible_nodes.get(f).copied());
        match node.map(|n| (n, &self.nodes[n])) {
            Some((n, node)) if self.tree == COLLECTION && node.history => {
                if let Contents::Playlist(id) = node.contents {
                    self.history_chapters(n, id);
                }
            }
            _ => {
                if let Some(app) = self.app.upgrade() {
                    app.set_alert(tr!("Pick a set in History or Mixed Sets first.").into());
                }
            }
        }
    }

    /// The history session `id` (the sidebar's node `node`): asks where to
    /// save its chapters.
    fn history_chapters(&mut self, node: usize, id: i64) {
        let plays = self.session_plays_of(id);
        if plays.is_empty() {
            self.export_status(id, tr!("No YouTube chapters: this set has no play times."));
            return;
        }
        let (chapters, length) = set_chapters::from_plays(&plays);
        let (text, notes) = set_chapters::youtube(&chapters, length);
        let note = youtube_note(&notes);
        let title = self.node_title(node);
        let tx = self.youtube_chapters.tx.clone();
        let prompt = tr!("Choose where to save the YouTube chapters of \"{}\"", title);
        crate::prefs::choose_folder(&prompt, move |dir: PathBuf| {
            let said = write(&dir.join(chapters_file(&title)), &text, &note);
            let _ = tx.send((id, said));
        });
    }

    /// What was played in the history session `id`, with when: the
    /// entries without a time (some imported sessions) are left out.
    fn session_plays_of(&self, id: i64) -> Vec<Play> {
        let Some(db) = &self.db else {
            return Vec::new();
        };
        let (Ok(entries), Ok(times)) = (db.playlist_entries(id), db.playlist_times(id)) else {
            return Vec::new();
        };
        entries
            .into_iter()
            .zip(times)
            .filter_map(|(entry, at)| {
                let at = at?;
                let (artist, title, duration) = match entry {
                    ListEntry::Track(t) => {
                        let t = &self.library[*self.index_of.get(&t)?];
                        (t.artist.clone(), t.title.clone(), t.duration)
                    }
                    ListEntry::Streamed(s) => (s.artist, s.title, s.duration),
                };
                Some(Play {
                    at,
                    artist,
                    title,
                    duration,
                })
            })
            .collect()
    }

    /// The recording at row `row` of Mixed Sets: its chapters go beside it.
    fn recording_chapters(&mut self, row: i32) {
        let picked = usize::try_from(row)
            .ok()
            .and_then(|r| self.rows.get(r).copied().flatten())
            .and_then(|i| {
                let t = &self.library[i];
                Some((file_path(t)?.to_path_buf(), t.title.clone()))
            });
        let Some((path, title)) = picked else {
            if let Some(app) = self.app.upgrade() {
                app.set_alert(tr!("Pick a mixed set in Mixed Sets first.").into());
            }
            return;
        };
        let said = match mix_export::sections(&path) {
            Ok((sections, _)) if sections.is_empty() => {
                tr!("No YouTube chapters: this recording has no tracklist.")
            }
            Ok((sections, length)) => {
                let chapters: Vec<Chapter> = sections
                    .into_iter()
                    .map(|s| Chapter {
                        start: s.start,
                        artist: s.artist,
                        title: s.title,
                    })
                    .collect();
                let (text, notes) = set_chapters::youtube(&chapters, length);
                let name = if title.trim().is_empty() {
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                } else {
                    title
                };
                write(
                    &path.with_file_name(chapters_file(&name)),
                    &text,
                    &youtube_note(&notes),
                )
            }
            Err(e) => tr!("Couldn't read the recording's tracklist: {}", e),
        };
        self.set_mix_status(&said);
    }

    /// Says what saving a history session's chapters did, once the folder
    /// dialog is answered. Called every frame.
    pub(super) fn poll_youtube_chapters(&mut self) {
        while let Ok((id, said)) = self.youtube_chapters.rx.try_recv() {
            self.export_status(id, said);
        }
    }
}

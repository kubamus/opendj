//! What a recorded set offers besides playing it: Open in Studio (the
//! decks as an arrangement, to edit and export) and Save Pair Mixes (how
//! its transitions were mixed, for Automix to mix those tracks that way).
//! A recording is one in Mixed Sets, or the one made during a History
//! session. A playlist, crate, or History session without a recording
//! opens in Studio as a mix of its tracks.

use opendj_i18n::{tr, tr_str};
use std::path::{Path, PathBuf};

use opendj_engine::set_timeline::{Recording, Style};
use opendj_library::pair_mixes::PairMix;
use slint::ComponentHandle;

use super::{file_path, Browser, MIXED_SETS};
use crate::{AppWindow, FilesUi};

/// Transitions this long or longer are saved as pair mixes.
const PAIR_MIN_BARS: f64 = 4.0;
/// A session's recording may start up to an hour before its first play.
const SESSION_LEAD: i64 = 3600;

impl Browser {
    pub(super) fn install_recordings(
        app: &AppWindow,
        with: &(impl Fn(&dyn Fn(&mut Browser)) + Clone + 'static),
    ) {
        let files = app.global::<FilesUi>();
        let w = with.clone();
        files.on_open_in_studio(move |row| {
            w(&|b| match b.recording_row(row as usize) {
                Some(path) => b.open_in_studio(&path),
                None => b.alert(tr_str!("Pick a recording in Mixed Sets first.")),
            })
        });
        let w = with.clone();
        files.on_save_pair_mixes(move |row| {
            w(&|b| match b.recording_row(row as usize) {
                Some(path) => b.save_pair_mixes_of(&path),
                None => b.alert(tr_str!("Pick a recording in Mixed Sets first.")),
            })
        });
        let w = with.clone();
        app.global::<crate::LibraryEdit>()
            .on_open_session_in_studio(move |row| {
                w(&|b| match b.session_recording(row as usize) {
                    Some(path) => b.open_in_studio(&path),
                    None => b.open_list_in_studio(row as usize),
                })
            });
        let w = with.clone();
        app.global::<crate::LibraryEdit>()
            .on_open_list_in_studio(move |row| w(&|b| b.open_list_in_studio(row as usize)));
    }

    fn alert(&self, text: &str) {
        if let Some(app) = self.app.upgrade() {
            app.set_alert(text.into());
        }
    }

    /// The recording at a row of Mixed Sets: its first file.
    pub(super) fn recording_row(&self, row: usize) -> Option<PathBuf> {
        if self.tree != MIXED_SETS {
            return None;
        }
        let i = self.rows.get(row).copied().flatten()?;
        file_path(&self.library[i]).map(Path::to_path_buf)
    }

    /// The recording made during the History session at a row of the
    /// tree: the one in Mixed Sets that started closest to the session's
    /// first play, from an hour before it to its last.
    pub(super) fn session_recording(&self, row: usize) -> Option<PathBuf> {
        let &node = self.visible_nodes.get(row)?;
        let super::Contents::Playlist(id) = self.nodes[node].contents else {
            return None;
        };
        let times: Vec<i64> = self
            .db
            .as_ref()
            .and_then(|db| db.playlist_times(id).ok())
            .unwrap_or_default()
            .into_iter()
            .flatten()
            .collect();
        let (&first, &last) = (times.iter().min()?, times.iter().max()?);
        self.library
            .iter()
            .filter_map(|t| {
                let path = file_path(t)?;
                if let Some(dir) = &self.mixed_sets {
                    if !path.starts_with(dir) {
                        return None;
                    }
                }
                let started = recording_started(path)?;
                (first - SESSION_LEAD..=last)
                    .contains(&started)
                    .then(|| ((started - first).abs(), t))
            })
            .min_by_key(|(gap, _)| *gap)
            .and_then(|(_, t)| file_path(t).map(Path::to_path_buf))
    }

    /// Opens the recording in openDJ Studio, which sits beside openDJ.
    pub(super) fn open_in_studio(&self, audio: &Path) {
        let Some(exe) = studio_exe() else {
            self.alert("openDJ Studio isn't installed beside openDJ.");
            return;
        };
        if let Err(e) = std::process::Command::new(exe).arg(audio).spawn() {
            self.alert(&tr!("Couldn't open openDJ Studio: {}", e));
        }
    }

    /// Opens the list at a row of the tree in openDJ Studio as a mix: its
    /// tracks in order, handed over as a playlist file.
    pub(super) fn open_list_in_studio(&self, row: usize) {
        let Some(&node) = self.visible_nodes.get(row) else {
            return;
        };
        let paths: Vec<PathBuf> = self
            .node_tracks(node)
            .into_iter()
            .filter_map(|t| file_path(&self.library[t]).map(Path::to_path_buf))
            .collect();
        if paths.is_empty() {
            self.alert(tr_str!("This list has no tracks to open in Studio."));
            return;
        }
        let name = self.nodes.get(node).map_or("Mix", |n| n.name.as_str());
        match write_playlist(name, &paths) {
            Ok(file) => self.open_in_studio(&file),
            Err(e) => self.alert(&tr!("Couldn't hand the list to openDJ Studio: {}", e)),
        }
    }

    /// Saves each transition of the recording that was mixed (not cut)
    /// over 4 bars or more, between two tracks in the collection, as the
    /// pair's mix.
    pub(super) fn save_pair_mixes_of(&self, audio: &Path) {
        let Some(db) = &self.db else { return };
        let Recording::Logged(t) = Recording::open(audio) else {
            self.alert(tr_str!(
                "This recording has no control log, so its transitions aren't known."
            ));
            return;
        };
        let id = |track: usize| {
            t.tracks[track]
                .path
                .as_ref()
                .and_then(|p| db.track_id_at_path(p).ok().flatten())
        };
        let source = audio
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let (mut saved, mut failed) = (0, None);
        for x in &t.transitions {
            if x.style == Style::Cut || x.bars.unwrap_or(0.0) < PAIR_MIN_BARS {
                continue;
            }
            let Some((a, b)) = id(x.from_track).zip(id(x.to_track)) else {
                continue;
            };
            let mix = PairMix {
                out_track: a,
                in_track: b,
                out_seconds: x.out_point,
                in_seconds: x.in_point,
                bars: x.bars.unwrap_or(0.0),
                style: x.style.name().to_string(),
                source: source.clone(),
                created: 0,
            };
            match db.save_pair_mix(&mix) {
                Ok(true) => saved += 1,
                Ok(false) => {}
                Err(e) => failed = Some(e.to_string()),
            }
        }
        self.alert(&match (saved, failed) {
            (_, Some(e)) => tr!("Couldn't save the pair mixes: {}", e),
            (0, None) => tr!("No new pair mixes: its transitions are saved or too short."),
            (1, None) => {
                tr!("Saved 1 pair mix: Automix mixes those two tracks this way next time.")
            }
            (n, None) => {
                tr!(
                    "Saved {} pair mixes: Automix mixes those tracks this way next time.",
                    n
                )
            }
        });
    }
}

/// Writes `paths` as an .m3u8 playlist named after the list, in a folder
/// of its own in the system's temporary folder.
fn write_playlist(name: &str, paths: &[PathBuf]) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join("openDJ Studio lists");
    std::fs::create_dir_all(&dir)?;
    let clean: String = name
        .chars()
        .map(|c| {
            if "/\\:*?\"<>|".contains(c) || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim();
    let file = dir.join(format!(
        "{}.m3u8",
        if clean.is_empty() { "Mix" } else { clean }
    ));
    let mut text = String::from("#EXTM3U\n");
    for p in paths {
        text.push_str(&p.to_string_lossy());
        text.push('\n');
    }
    std::fs::write(&file, text)?;
    Ok(file)
}

/// openDJ Studio's program, beside openDJ's own.
fn studio_exe() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let name = format!("opendj-studio{}", std::env::consts::EXE_SUFFIX);
    let exe = me.with_file_name(name);
    exe.is_file().then_some(exe)
}

/// When a recording started (Unix seconds): from its log's header, else
/// from its name ("openDJ 2026-11-16 20.00…").
fn recording_started(audio: &Path) -> Option<i64> {
    use std::io::BufRead;
    let (log, _) = opendj_engine::set_timeline::log_paths(audio);
    if let Ok(f) = std::fs::File::open(&log) {
        let mut line = String::new();
        if std::io::BufReader::new(f).read_line(&mut line).is_ok() {
            let header: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
            if let Some(t) = header["started"]
                .as_str()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            {
                return Some(t.timestamp());
            }
        }
    }
    let stem = recording_stem(audio);
    let when = stem.strip_prefix("openDJ ")?.get(..16)?;
    let naive = chrono::NaiveDateTime::parse_from_str(when, "%Y-%m-%d %H.%M").ok()?;
    naive
        .and_local_timezone(chrono::Local)
        .earliest()
        .map(|t| t.timestamp())
}

/// The recording's name without its extension or " (part N)".
fn recording_stem(audio: &Path) -> String {
    let (log, _) = opendj_engine::set_timeline::log_paths(audio);
    let name = log.file_name().unwrap_or_default().to_string_lossy();
    name.strip_suffix(".controls.jsonl")
        .unwrap_or(&name)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recordings_are_dated_by_their_log_or_name() {
        let dir = std::env::temp_dir().join(format!("opendj-set-started-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let logged = dir.join("openDJ 2026-11-15 22.14.wav");
        std::fs::write(
            dir.join("openDJ 2026-11-15 22.14.controls.jsonl"),
            "{\"opendj_recording\":1,\"started\":\"2026-11-16T06:14:00+00:00\"}\n",
        )
        .unwrap();
        assert_eq!(recording_started(&logged), Some(1_794_809_640));
        let named = dir.join("openDJ 2026-11-14 21.00.flac");
        assert!(recording_started(&named).is_some());
        assert_eq!(recording_started(&dir.join("Some Mix.mp3")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

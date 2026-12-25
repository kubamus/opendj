//! Settings › Library › Storage: backing up the collection and settings.

use super::*;
use opendj_i18n::{tr, tr_str};

impl Prefs {
    /// Settings › Library › Storage: how often the collection and
    /// settings are backed up, where to, Back up now and Restore.
    pub(super) fn backup_items(&self) -> Vec<PrefItem> {
        let dir = backup::folder();
        let last = dir
            .as_deref()
            .and_then(backup::last_backup)
            .map(|t| {
                let t: chrono::DateTime<chrono::Local> = t.into();
                let today = chrono::Local::now().date_naive();
                if t.date_naive() == today {
                    tr!("Last backup today at {}", t.format("%H:%M"))
                } else {
                    tr!("Last backup {}", t.format("%b %-d at %H:%M"))
                }
            })
            .unwrap_or_else(|| tr_str!("No backups yet").into());
        let pending = settings::config_dir().is_some_and(|d| backup::restore_pending(&d));
        let now_note = if self.backup_running {
            tr!("Backing up…")
        } else if !self.backup_note.is_empty() && !pending {
            self.backup_note.clone()
        } else {
            last
        };
        vec![
            item("backups", HEADING, &tr!("Backups"), ""),
            PrefItem {
                choices: strings(&[tr!("Off"), tr!("Daily"), tr!("Weekly")]),
                chosen: backup::every_choice() as i32,
                ..item(
                    backup::EVERY_KEY,
                    MENU,
                    &tr!("Back up"),
                    &tr!(
                        "Your library (cues, tags, crates, playlists) and settings. The newest \
                         {} backups are kept. Sign-ins stay out.",
                        backup::KEEP
                    ),
                )
            },
            folder_list(
                backup::FOLDER_KEY,
                tr_str!("Backup folder"),
                tr_str!("Pick a cloud folder to keep backups off this computer."),
                &dir.into_iter().collect::<Vec<_>>(),
                true,
                false,
            ),
            PrefItem {
                action: if self.backup_running {
                    ""
                } else {
                    tr_str!("Back up now")
                }
                .into(),
                ..item("backup_now", BUTTON, &tr!("Back up now"), &now_note)
            },
            PrefItem {
                action: if pending {
                    tr_str!("Cancel")
                } else {
                    tr_str!("Restore…")
                }
                .into(),
                ..item(
                    "backup_restore",
                    BUTTON,
                    &tr!("Restore a backup"),
                    &if pending && !self.backup_note.is_empty() {
                        self.backup_note.clone()
                    } else if pending {
                        "A backup is restored when openDJ next starts.".to_string()
                    } else {
                        tr!(
                            "Replaces the library and settings. How things are now is backed up \
                         first."
                        )
                    },
                )
            },
        ]
    }

    pub(super) fn backup_pressed(&mut self, id: &str) -> bool {
        match id {
            "backup_now" if !self.backup_running => {
                self.backup_running = true;
                let tx = self.backup_tx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(match backup::back_up_now() {
                        Ok(path) => tr!(
                            "Saved {}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        ),
                        Err(e) => tr!("Couldn't back up: {}", e),
                    });
                });
            }
            "backup_now" => {}
            "backup_restore" => {
                let config = settings::config_dir();
                if let Some(d) = config.as_deref().filter(|d| backup::restore_pending(d)) {
                    backup::cancel_restore(d);
                    self.backup_note.clear();
                } else {
                    choose(
                        "backup_restore",
                        tr_str!("Choose an openDJ backup (.opendjbackup)"),
                        false,
                        self.chosen_tx.clone(),
                    );
                    return true;
                }
            }
            _ => return false,
        }
        self.refresh();
        true
    }
}

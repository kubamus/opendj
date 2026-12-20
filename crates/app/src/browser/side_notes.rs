//! The side panel's Notes tab: one plain text pad, kept in `notes.txt` in
//! openDJ's settings folder. The page saves it a moment after typing
//! stops (see `NotesUi`).

use std::path::PathBuf;

use slint::ComponentHandle;

use super::Browser;
use crate::{AppWindow, NotesUi};

fn notes_file() -> Option<PathBuf> {
    crate::settings::config_dir().map(|d| d.join("notes.txt"))
}

/// The pad's text as last saved in `path`.
fn read_notes(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// Keeps `text` as the pad's text in `path`: written beside, then moved
/// over, so a crash mid-write never loses what was there.
fn write_notes(path: &std::path::Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let part = path.with_extension("txt.part");
    let written = std::fs::write(&part, text).and_then(|_| std::fs::rename(&part, path));
    if let Err(e) = written {
        eprintln!("can't save the notes: {e}");
    }
}

impl Browser {
    pub(super) fn install_notes(
        app: &AppWindow,
        _with: &(impl Fn(&dyn Fn(&mut Browser)) + Clone + 'static),
    ) {
        let ui = app.global::<NotesUi>();
        if let Some(path) = notes_file() {
            ui.set_text(read_notes(&path).into());
            ui.on_save(move |text| write_notes(&path, &text));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_round_trip() {
        let dir = std::env::temp_dir().join(format!("opendj-notes-{}", std::process::id()));
        let path = dir.join("notes.txt");
        assert_eq!(read_notes(&path), "");
        write_notes(&path, "First dance 19:30\n- no line dances");
        assert_eq!(read_notes(&path), "First dance 19:30\n- no line dances");
        write_notes(&path, "");
        assert_eq!(read_notes(&path), "");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

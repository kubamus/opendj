//! Paths that came from another computer: a library backed up on Windows
//! and restored on Linux or a Mac (or the other way round) names its files
//! with the other system's folders and separators. [`move_roots`] points
//! the tracks under a folder of the old computer at the same folder on
//! this one.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::Error;

/// The parts of a path written on any system: `D:\Music\a.mp3` and
/// `/Volumes/Music/a.mp3` both split, whatever system reads them.
pub fn parts(path: &str) -> Vec<&str> {
    path.split(['/', '\\']).filter(|p| !p.is_empty()).collect()
}

/// The file name at the end of a path written on any system.
pub fn file_name(path: &str) -> Option<&str> {
    parts(path).last().copied()
}

/// Whether `path` was written on Windows: a drive (`D:\`, `D:/`) or a
/// share (`\\server\music`).
pub fn is_windows_path(path: &str) -> bool {
    let b = path.as_bytes();
    (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':') || path.starts_with("\\\\")
}

/// Whether `path` is absolute on the system that wrote it.
pub fn is_absolute_anywhere(path: &str) -> bool {
    path.starts_with('/') || is_windows_path(path)
}

/// `path` moved from under `from` to under `to`, or `None` when it isn't
/// under `from`. Windows folders match in any case, as Windows does.
pub fn rebase(path: &str, from: &str, to: &Path) -> Option<PathBuf> {
    let (p, f) = (parts(path), parts(from));
    if f.is_empty() || p.len() <= f.len() {
        return None;
    }
    let any_case = is_windows_path(from) || is_windows_path(path);
    let same = p.iter().zip(&f).all(|(a, b)| {
        if any_case {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    });
    if !same {
        return None;
    }
    let mut out = to.to_path_buf();
    for part in &p[f.len()..] {
        out.push(part);
    }
    Some(out)
}

/// Points the tracks (and the files noted for them) under each `from`
/// folder at the same place under its `to` folder, in the library at
/// `db`. Returns how many tracks moved. A track whose new path another
/// track already has stays where it was.
pub fn move_roots(db: &Path, moves: &[(String, PathBuf)]) -> Result<usize, Error> {
    if moves.is_empty() {
        return Ok(0);
    }
    let mut conn = Connection::open(db)?;
    let tx = conn.transaction()?;
    let mut moved = 0;
    for (table, column) in [
        ("tracks", "path"),
        ("inbox_log", "path"),
        ("track_aliases", "path"),
    ] {
        let exists: bool = tx
            .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1")?
            .exists([table])?;
        if !exists {
            continue;
        }
        let paths: Vec<String> = tx
            .prepare(&format!("SELECT {column} FROM {table}"))?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut update = tx.prepare(&format!(
            "UPDATE OR IGNORE {table} SET {column} = ?1 WHERE {column} = ?2"
        ))?;
        for old in paths {
            let Some(new) = moves.iter().find_map(|(from, to)| rebase(&old, from, to)) else {
                continue;
            };
            let changed = update.execute([new.to_string_lossy().as_ref(), old.as_str()])?;
            if table == "tracks" {
                moved += changed;
            }
        }
    }
    tx.commit()?;
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_paths_from_any_system() {
        assert_eq!(
            parts(r"D:\Music\prep\Song.flac"),
            ["D:", "Music", "prep", "Song.flac"]
        );
        assert_eq!(parts("/Volumes/Music/a.mp3"), ["Volumes", "Music", "a.mp3"]);
        assert_eq!(file_name(r"D:\Music\prep\Song.flac"), Some("Song.flac"));
        assert!(is_windows_path(r"D:\Music"));
        assert!(is_windows_path(r"\\nas\music"));
        assert!(!is_windows_path("/home/dj/Music"));
        assert!(is_absolute_anywhere(r"C:/x"));
        assert!(!is_absolute_anywhere("Music/x"));
    }

    #[test]
    fn rebases_a_windows_path_onto_this_computer() {
        let to = Path::new("/home/dj/Music");
        let mut want = to.to_path_buf();
        want.push("prep");
        want.push("Song.flac");
        assert_eq!(
            rebase(r"D:\Music\prep\Song.flac", r"D:\Music", to),
            Some(want.clone())
        );
        // Windows folders match in any case.
        assert_eq!(
            rebase(r"d:\music\prep\Song.flac", r"D:\Music", to),
            Some(want)
        );
        assert_eq!(rebase(r"E:\Music\prep\Song.flac", r"D:\Music", to), None);
        // A folder that only starts the same isn't the same folder.
        assert_eq!(rebase(r"D:\Musical\Song.flac", r"D:\Music", to), None);
        // The folder itself isn't a track under it.
        assert_eq!(rebase(r"D:\Music", r"D:\Music", to), None);
    }

    #[test]
    fn mac_folders_keep_their_case() {
        let to = Path::new("/media/dj/Music");
        assert!(rebase("/Volumes/Music/a.mp3", "/Volumes/Music", to).is_some());
        assert_eq!(rebase("/volumes/music/a.mp3", "/Volumes/Music", to), None);
    }

    #[test]
    fn moves_the_tracks_under_a_folder() {
        let dir = std::env::temp_dir().join(format!("opendj-portable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("library.sqlite");
        drop(crate::Library::open(&db).unwrap());
        let conn = Connection::open(&db).unwrap();
        for p in [
            r"D:\Music\prep\a.flac",
            r"D:\Music\b.flac",
            r"E:\Other\c.flac",
        ] {
            conn.execute("INSERT INTO tracks (path) VALUES (?1)", [p])
                .unwrap();
        }
        drop(conn);
        let to = dir.join("Music");
        let moved = move_roots(&db, &[(r"D:\Music".to_string(), to.clone())]).unwrap();
        assert_eq!(moved, 2);
        let conn = Connection::open(&db).unwrap();
        let paths: Vec<String> = conn
            .prepare("SELECT path FROM tracks ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(
            paths,
            [
                to.join("prep")
                    .join("a.flac")
                    .to_string_lossy()
                    .into_owned(),
                to.join("b.flac").to_string_lossy().into_owned(),
                r"E:\Other\c.flac".to_string(),
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

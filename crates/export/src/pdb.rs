//! `export.pdb` and `exportExt.pdb`, the Device Library the CDJ-3000,
//! CDJ-2000NXS2 and older players read, written with rbox's DeviceSQL engine.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rbox_devlib::binary::{PlaylistEntryRow, Row, StandardRow};
use rbox_devlib::models::{DevPlaylistContent, NewDevContent};
use rbox_devlib::{DeviceLibrary, LibraryCreateOptions};

use crate::layout;
use crate::model::{ListRow, Model, MASTER_DB_ID};
use crate::Error;

/// Ids of named rows (artists, albums, genres, labels, keys) made on first use.
struct Names {
    ids: HashMap<String, i64>,
}

impl Names {
    fn new() -> Self {
        Self {
            ids: HashMap::new(),
        }
    }

    fn get(
        &mut self,
        name: &str,
        create: impl FnOnce(&str, i64) -> rbox_devlib::Result<i64>,
    ) -> Result<i64, Error> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(0);
        }
        if let Some(&id) = self.ids.get(name) {
            return Ok(id);
        }
        let id = create(name, self.ids.len() as i64 + 1)?;
        self.ids.insert(name.to_string(), id);
        Ok(id)
    }
}

/// Writes both files into `dir` (a fresh `PIONEER/rekordbox` folder).
pub fn write(dir: &Path, model: &Model) -> Result<(), Error> {
    write_with(dir, model, append_entries)
}

/// Fills a new, empty playlist with these tracks, in order.
type AddEntries = fn(&mut DeviceLibrary, i64, &[i64]) -> Result<(), Error>;

/// [`write`], with the way playlists are filled given, for the tests.
fn write_with(dir: &Path, model: &Model, add_entries: AddEntries) -> Result<(), Error> {
    let options = LibraryCreateOptions::new(&model.date, &model.device_name, MASTER_DB_ID);
    let mut db = DeviceLibrary::create(dir, &options)?;

    for id in 1..=model.artworks as i64 {
        let made = db.create_artwork(layout::rooted(
            &layout::artwork(id as u32, 'a', false),
            model.export_dir,
        ))?;
        debug_assert_eq!(made.id, id);
    }

    let mut artists = Names::new();
    let mut albums: HashMap<(String, i64), i64> = HashMap::new();
    let mut genres = Names::new();
    let mut labels = Names::new();
    let mut keys = Names::new();
    for (i, t) in model.tracks.iter().enumerate() {
        let artist_id = artists.get(&t.artist, |n, _| Ok(db.create_artist(n)?.id))?;
        let remixer_id = artists.get(&t.remixer, |n, _| Ok(db.create_artist(n)?.id))?;
        let composer_id = artists.get(&t.composer, |n, _| Ok(db.create_artist(n)?.id))?;
        let album = t.album.trim();
        let album_id = if album.is_empty() {
            0
        } else {
            match albums.get(&(album.to_string(), artist_id)) {
                Some(&id) => id,
                None => {
                    let id = db.create_album(album, Some(artist_id))?.id;
                    albums.insert((album.to_string(), artist_id), id);
                    id
                }
            }
        };
        let genre_id = genres.get(&t.genre, |n, _| Ok(db.create_genre(n)?.id))?;
        let label_id = labels.get(&t.label, |n, _| Ok(db.create_label(n)?.id))?;
        let key_id = keys.get(&t.key, |n, next| Ok(db.create_key(n, next)?.id))?;

        let mut row = NewDevContent::new(&t.path);
        row.artist_id = artist_id;
        row.album_id = album_id;
        row.genre_id = genre_id;
        row.label_id = label_id;
        row.key_id = key_id;
        row.artwork_id = t.artwork;
        row.composer_id = composer_id;
        row.remixer_id = remixer_id;
        row.master_content_id = t.library_id;
        row.master_db_id = MASTER_DB_ID;
        row.sample_rate = t.sample_rate;
        row.file_size = t.file_size;
        row.bitrate = t.bitrate;
        row.bpmx100 = t.bpmx100;
        row.length = t.length;
        row.track_no = t.track_number;
        row.disc_no = t.disc_number;
        row.play_count = t.play_count;
        row.release_year = t.year;
        row.bit_depth = t.bit_depth;
        row.color_id = t.colour_id;
        row.rating = t.rating;
        row.file_type = t.file_type;
        row.title = t.title.clone();
        row.comment = t.comment.clone();
        row.mix_name = t.mix_name.clone();
        // Players show and sort string 15 as DATE ADDED; rbox calls it
        // `analysis_date`, after crate-digger. rekordbox writes the date
        // added in string 10 (`date_added`) too.
        row.date_added = t.date_added.clone();
        row.analysis_date = t.date_added.clone();
        row.analysis_path = t.anlz_path.clone();
        row.isrc = valid_isrc(&t.isrc);
        // Players load hot cues with the track only when this says "ON"
        // (as rbxport found); OneLibrary has its own flag for it.
        row.hot_cue_auto_load = "ON".into();
        let made = db.insert_content(row)?;
        if made.id != i as i64 + 1 {
            return Err(Error::Other(format!(
                "track {} got id {} in export.pdb",
                i + 1,
                made.id
            )));
        }
    }

    let mut ids = Vec::with_capacity(model.lists.len());
    for list in &model.lists {
        check_list(list, model.tracks.len())?;
        let parent = list.parent.map(|p| ids[p]);
        let made = if list.folder {
            db.create_playlist_folder(&list.name, parent, None)?
        } else {
            db.create_playlist(&list.name, parent, None)?
        };
        add_entries(&mut db, made.id, &list.tracks)?;
        ids.push(made.id);
    }

    db.save()?;
    Ok(())
}

/// What rbox would check again for every entry it adds, checked once: only
/// a playlist holds tracks, each of them on the stick (ids 1 to `tracks`) and
/// there once.
fn check_list(list: &ListRow, tracks: usize) -> Result<(), Error> {
    let wrong = |why: &str| Err(Error::Other(format!("list \"{}\" {why}", list.name)));
    if list.folder && !list.tracks.is_empty() {
        return wrong("is a folder with tracks of its own");
    }
    let mut seen = HashSet::new();
    for &track in &list.tracks {
        if track < 1 || track > tracks as i64 {
            return wrong("holds a track that isn't on the stick");
        }
        if !seen.insert(track) {
            return wrong("holds a track twice");
        }
    }
    Ok(())
}

/// Appends entries to a new playlist that passed [`check_list`]. rbox's
/// `create_playlist_content` reads every entry already written for each one
/// it adds, which took over a minute for 200 lists of 100. One commit per
/// row, as it does, so the files come out byte for byte the same.
fn append_entries(db: &mut DeviceLibrary, playlist: i64, tracks: &[i64]) -> Result<(), Error> {
    let id = |id: i64| u32::try_from(id).map_err(|_| Error::Other("id out of range".into()));
    for (position, &track) in (DevPlaylistContent::START_SEQ..).zip(tracks) {
        let row = PlaylistEntryRow {
            position,
            track_id: id(track)?,
            playlist_id: id(playlist)?,
        };
        let mut tx = db.standard_mut().transaction();
        tx.insert(
            DevPlaylistContent::TABLE,
            &Row::Standard(StandardRow::PlaylistEntry(row)),
        )?;
        tx.commit()?;
    }
    Ok(())
}

/// The ISRC when it is one (twelve letters and digits), else empty: the
/// format has room for nothing else.
pub fn valid_isrc(isrc: &str) -> String {
    let isrc: String = isrc.chars().filter(|c| *c != '-').collect();
    if isrc.len() == 12 && isrc.chars().all(|c| c.is_ascii_alphanumeric()) {
        isrc.to_ascii_uppercase()
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Instant;

    use super::*;
    use crate::model::TrackRow;

    /// The reference: every entry through rbox, with its checks.
    fn through_rbox(db: &mut DeviceLibrary, playlist: i64, tracks: &[i64]) -> Result<(), Error> {
        for &track in tracks {
            db.create_playlist_content(playlist, track, None)?;
        }
        Ok(())
    }

    fn model(tracks: usize, lists: Vec<ListRow>) -> Model {
        Model {
            device_name: "STICK".into(),
            date: "2026-01-02".into(),
            export_dir: "PIONEER",
            tracks: (1..=tracks)
                .map(|i| TrackRow {
                    path: format!("/Contents/Artist/Album/{i}.mp3"),
                    anlz_path: format!("/PIONEER/USBANLZ/P000/{i:08X}/ANLZ0000.DAT"),
                    title: format!("Title {i}"),
                    artist: format!("Artist {}", i % 7),
                    date_added: "2026-01-02".into(),
                    ..TrackRow::default()
                })
                .collect(),
            lists,
            ..Model::default()
        }
    }

    fn list(name: &str, parent: Option<usize>, tracks: Vec<i64>) -> ListRow {
        ListRow {
            name: name.into(),
            parent,
            folder: false,
            tracks,
        }
    }

    fn folder(name: &str, parent: Option<usize>) -> ListRow {
        ListRow {
            folder: true,
            ..list(name, parent, Vec::new())
        }
    }

    /// Both files as written with `add_entries`.
    fn written(model: &Model, add_entries: AddEntries) -> [Vec<u8>; 2] {
        let dir = tempfile::tempdir().unwrap();
        write_with(dir.path(), model, add_entries).unwrap();
        ["export.pdb", "exportExt.pdb"].map(|name| fs::read(dir.path().join(name)).unwrap())
    }

    #[test]
    fn playlists_come_out_as_rbox_writes_them() {
        let all: Vec<i64> = (1..=200).collect();
        // 1,000 entries of 12 bytes: several 4 KB pages.
        let model = model(
            200,
            vec![
                folder("Gigs", None),
                folder("2026", Some(0)),
                list("All", Some(1), all.clone()),
                list("Empty", Some(1), Vec::new()),
                list("Backwards", Some(0), all.iter().rev().copied().collect()),
                list("Few", None, vec![7, 3, 200]),
                list("Again", None, all.clone()),
                list("Odd", None, all.iter().step_by(2).copied().collect()),
                list("More", None, all.clone()),
                list("Last", None, all[..97].to_vec()),
            ],
        );
        let [pdb, ext] = written(&model, append_entries);
        let [expected_pdb, expected_ext] = written(&model, through_rbox);
        // Not assert_eq: a failure would print both files.
        assert!(pdb == expected_pdb, "export.pdb differs");
        assert!(ext == expected_ext, "exportExt.pdb differs");
    }

    #[test]
    fn lists_that_cannot_be_on_a_stick_are_refused() {
        let full_folder = ListRow {
            tracks: vec![1],
            ..folder("Folder", None)
        };
        for (bad, why) in [
            (full_folder, "is a folder with tracks"),
            (list("Gone", None, vec![1, 3]), "isn't on the stick"),
            (list("Zero", None, vec![0]), "isn't on the stick"),
            (list("Twice", None, vec![2, 1, 2]), "holds a track twice"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let error = write(dir.path(), &model(2, vec![bad])).unwrap_err();
            assert!(error.to_string().contains(why), "{error}");
        }
    }

    /// `cargo test --release -p opendj-export playlist_bench -- --ignored --nocapture`,
    /// sized by `PDB_BENCH_TRACKS`, `PDB_BENCH_LISTS` and `PDB_BENCH_PER_LIST`.
    #[test]
    #[ignore = "a benchmark"]
    fn playlist_bench() {
        let size = |name: &str, default: usize| {
            std::env::var(name).map_or(default, |v| v.parse().expect("a number"))
        };
        let tracks = size("PDB_BENCH_TRACKS", 1000);
        let lists = size("PDB_BENCH_LISTS", 200);
        let per_list = size("PDB_BENCH_PER_LIST", 100).min(tracks);
        let model = model(
            tracks,
            (0..lists)
                .map(|l| {
                    let ids = (0..per_list).map(|i| ((l * per_list + i) % tracks + 1) as i64);
                    list(&format!("List {l}"), None, ids.collect())
                })
                .collect(),
        );
        let time = |add_entries| {
            let start = Instant::now();
            let files = written(&model, add_entries);
            (start.elapsed().as_secs_f64(), files)
        };
        let (reference, expected) = time(through_rbox);
        let (appended, files) = time(append_entries);
        println!(
            "{tracks} tracks, {lists} lists of {per_list}: \
             through rbox {reference:.2} s, pdb::write {appended:.2} s"
        );
        assert!(files == expected, "the files differ");
    }
}

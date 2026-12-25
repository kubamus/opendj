//! openDJ's music collection for the Tracklist: the library's tracks, read
//! once on a thread of their own, their album covers, and a song turned
//! into a clip for the Arrangement, warped to its beat grid.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use opendj_engine::beats::BeatGrid;
use opendj_engine::key::Key;
use opendj_studio_engine::arrangement::Placed;
use opendj_studio_engine::clip::{AudioClip, Clip, Track};

/// A track in the collection.
#[derive(Clone, Debug, Default)]
pub struct Song {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub bpm: f64,
    pub key: String,
    pub duration: f64,
    pub grid: BeatGrid,
}

impl Song {
    fn from_track(t: opendj_engine::track::Track) -> Option<Song> {
        let opendj_engine::track::Source::File(path) = t.source else {
            return None;
        };
        let grid = if t.grid.is_empty() && t.bpm > 0.0 {
            BeatGrid::constant(t.bpm, t.first_beat)
        } else {
            t.grid
        };
        let title = if t.title.is_empty() {
            path.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            t.title
        };
        Some(Song {
            path,
            title,
            artist: t.artist,
            album: t.album,
            genre: t.genre,
            bpm: t.bpm,
            key: t.key,
            duration: t.duration,
            grid,
        })
    }

    /// The song's key, when the library knows it.
    pub fn key(&self) -> Option<Key> {
        Key::parse(&self.key)
    }

    /// The key as the collection shows it (Camelot).
    pub fn key_text(&self) -> String {
        self.key().map_or_else(|| self.key.clone(), Key::camelot)
    }

    /// The song as a clip, from its first beat to its end, warped to its
    /// beat grid so it plays at the set's tempo. Its audio isn't read yet:
    /// see [`load`].
    pub fn placed(&self, tempo: f64) -> Placed {
        let (warp, beats) = warp(&self.grid, self.duration);
        let beats = if warp.is_empty() {
            (self.duration * tempo / 60.0).max(1.0)
        } else {
            beats
        };
        let name = if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} – {}", self.artist, self.title)
        };
        let mut clip = Clip::new(&name, beats, Vec::new());
        clip.audio = Some(AudioClip {
            path: self.path.clone(),
            data: None,
            stream: None,
            warp,
            start: 0.0,
            gain: 1.0,
            vinyl: false,
            pitch: 0.0,
            begin: None,
            once: false,
        });
        Placed::new(0.0, beats, clip)
    }
}

/// Warp markers for a file with beat grid `grid` lasting `duration`
/// seconds: clip beat 0 on the first beat, one marker where each tempo
/// section starts, one at the end. Also the clip's length, whole beats.
/// None (empty) when the grid is unknown.
pub fn warp(grid: &BeatGrid, duration: f64) -> (Vec<(f64, f64)>, f64) {
    if grid.is_empty() || duration <= 0.0 {
        return (Vec::new(), 0.0);
    }
    let first = grid.first_beat();
    let b0 = grid.beat_at(first);
    let mut w = vec![(0.0, first)];
    for m in grid.markers() {
        if m.seconds > first + 1e-6 && m.seconds < duration {
            w.push((grid.beat_at(m.seconds) - b0, m.seconds));
        }
    }
    let end = grid.beat_at(duration) - b0;
    if end > w.last().map_or(0.0, |p| p.0) + 1e-6 {
        w.push((end, duration));
    }
    if w.len() < 2 {
        return (Vec::new(), 0.0);
    }
    (w, end.floor().max(1.0))
}

/// Reads `placed`'s audio (from disk as it plays, for a long file). False
/// when the file can't be read.
pub fn load(placed: &mut Placed) -> bool {
    let mut t = Track::new("", opendj_studio_engine::clip::Sound::Audio, Vec::new());
    t.arrangement.push(placed.clone());
    let ok = opendj_studio_engine::als::decode_audio(std::slice::from_mut(&mut t)).is_empty();
    if let Some(p) = t.arrangement.pop() {
        *placed = p;
    }
    ok
}

/// What the Collection pane shows: words to find, and the chips.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub words: String,
    /// Within 3 BPM of this tempo.
    pub bpm: Option<f64>,
    /// Mixes with this key.
    pub key: Option<Key>,
    pub genre: Option<String>,
}

/// How far from the BPM chip's tempo a song may be.
pub const BPM_RANGE: f64 = 3.0;

impl Filter {
    pub fn matches(&self, s: &Song) -> bool {
        if let Some(bpm) = self.bpm {
            if s.bpm <= 0.0 || (s.bpm - bpm).abs() > BPM_RANGE + 1e-9 {
                return false;
            }
        }
        if let Some(k) = self.key {
            if !s.key().is_some_and(|sk| sk.compatible(k)) {
                return false;
            }
        }
        if let Some(g) = &self.genre {
            if !s.genre.eq_ignore_ascii_case(g) {
                return false;
            }
        }
        let words = self.words.to_lowercase();
        words.split_whitespace().all(|w| {
            [&s.title, &s.artist, &s.album, &s.genre]
                .iter()
                .any(|f| f.to_lowercase().contains(w))
        })
    }
}

// ------------------------------------------------------------ the library

static VERSION: AtomicU64 = AtomicU64::new(0);

/// Goes up when the collection or a cover has been read, so the pane
/// redraws.
pub fn version() -> u64 {
    VERSION.load(Ordering::Relaxed)
}

/// The collection, with an index by file.
pub struct Songs {
    pub list: Vec<Song>,
    by_path: HashMap<PathBuf, usize>,
}

impl Songs {
    pub fn new(mut list: Vec<Song>) -> Songs {
        list.sort_by(|a, b| {
            (a.artist.to_lowercase(), a.title.to_lowercase())
                .cmp(&(b.artist.to_lowercase(), b.title.to_lowercase()))
        });
        let by_path = list
            .iter()
            .enumerate()
            .map(|(i, s)| (s.path.clone(), i))
            .collect();
        Songs { list, by_path }
    }

    pub fn find(&self, path: &Path) -> Option<&Song> {
        self.by_path.get(path).map(|&i| &self.list[i])
    }

    /// The genres, A to Z.
    pub fn genres(&self) -> Vec<String> {
        let mut g: Vec<String> = self
            .list
            .iter()
            .map(|s| s.genre.trim().to_string())
            .filter(|g| !g.is_empty())
            .collect();
        g.sort_by_key(|a| a.to_lowercase());
        g.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        g
    }
}

/// The collection once it has been read (the first ask starts reading
/// it); empty when openDJ has no library here.
pub fn songs() -> Option<Arc<Songs>> {
    static SONGS: OnceLock<Mutex<Option<Arc<Songs>>>> = OnceLock::new();
    static STARTED: OnceLock<()> = OnceLock::new();
    let cell = SONGS.get_or_init(Default::default);
    STARTED.get_or_init(|| {
        let _ = std::thread::Builder::new()
            .name("studio-collection".into())
            .spawn(move || {
                let list = read_library().unwrap_or_default();
                if let Ok(mut c) = SONGS.get_or_init(Default::default).lock() {
                    *c = Some(Arc::new(Songs::new(list)));
                }
                VERSION.fetch_add(1, Ordering::Relaxed);
            });
    });
    cell.lock().ok()?.clone()
}

/// Finds a song's file again after the music moved: by its file name,
/// then its cleaned-up name, then its artist and title, among the
/// collection's files. Reads the collection now if it isn't read yet.
pub fn relinker() -> impl Fn(&Path, &str, &str) -> Option<PathBuf> {
    let list = match songs() {
        Some(s) => s.list.clone(),
        None => read_library().unwrap_or_default(),
    };
    let mut index = opendj_library::relocate::Index::new(std::iter::empty());
    for s in &list {
        index.know(&s.path, &s.artist, &s.title, s.duration);
    }
    move |path, artist, title| match index.find(path, artist, title, 0.0) {
        opendj_library::relocate::Lookup::Found(f) => Some(f.path),
        _ => None,
    }
}

/// The files a playlist file (.m3u or .m3u8) lists, in order: its lines
/// that aren't comments, relative ones from the playlist's folder.
pub fn read_playlist(path: &Path) -> Result<Vec<PathBuf>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let folder = path.parent().unwrap_or(Path::new(""));
    Ok(text
        .lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}'))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let l = l.strip_prefix("file://").unwrap_or(l);
            let p = PathBuf::from(l);
            if p.is_absolute() {
                p
            } else {
                folder.join(p)
            }
        })
        .collect())
}

/// The songs at `paths`, from the collection (its beat grids warp them)
/// or, for a file it hasn't got, from the file alone (unwarped); a file
/// that moved is found again by its name. Files that can't be found are
/// left out and named.
pub fn songs_at(paths: &[PathBuf]) -> (Vec<Song>, Vec<String>) {
    let list = read_library().unwrap_or_default();
    let mut index = opendj_library::relocate::Index::new(std::iter::empty());
    for s in &list {
        index.know(&s.path, &s.artist, &s.title, s.duration);
    }
    let known = Songs::new(list);
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    for path in paths {
        if let Some(s) = known.find(path) {
            found.push(s.clone());
            continue;
        }
        if !path.is_file() {
            let moved = match index.find(path, "", "", 0.0) {
                opendj_library::relocate::Lookup::Found(f) => known.find(&f.path).cloned(),
                _ => None,
            };
            match moved {
                Some(s) => found.push(s),
                None => missing.push(path.display().to_string()),
            }
            continue;
        }
        let duration = opendj_engine::decode::Decoder::open(path)
            .ok()
            .and_then(|d| d.frames())
            .map_or(0.0, |(rate, frames)| frames as f64 / rate.max(1) as f64);
        found.push(Song {
            path: path.clone(),
            title: path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            duration,
            ..Song::default()
        });
    }
    (found, missing)
}

fn read_library() -> Option<Vec<Song>> {
    let path = opendj_library::default_path(&crate::settings::config_dir()?);
    if !path.exists() {
        return None;
    }
    let lib = opendj_library::Library::open(&path).ok()?;
    let tracks = lib.tracks(|p| p.exists()).ok()?;
    Some(tracks.into_iter().filter_map(Song::from_track).collect())
}

// ------------------------------------------------------------ covers

/// Covers' longest side, in pixels.
pub const COVER_SIZE: u32 = 96;

pub type Pixels = slint::SharedPixelBuffer<slint::Rgba8Pixel>;

enum Cover {
    Reading,
    Done(Option<Pixels>),
}

fn covers() -> &'static Mutex<HashMap<PathBuf, Cover>> {
    static COVERS: OnceLock<Mutex<HashMap<PathBuf, Cover>>> = OnceLock::new();
    COVERS.get_or_init(Default::default)
}

/// `path`'s album cover when it has been read (the first ask starts
/// reading it); None while reading or when it has none.
pub fn cover(path: &Path, album: &str) -> Option<Pixels> {
    let mut c = covers().lock().ok()?;
    match c.get(path) {
        Some(Cover::Done(p)) => return p.clone(),
        Some(Cover::Reading) => return None,
        None => {}
    }
    c.insert(path.to_path_buf(), Cover::Reading);
    drop(c);
    if let Some(q) = cover_queue() {
        let _ = q
            .lock()
            .map(|q| q.send((path.to_path_buf(), album.to_string())));
    }
    None
}

type CoverJob = (PathBuf, String);

/// Covers are read one at a time on a thread of their own.
fn cover_queue() -> Option<&'static Mutex<std::sync::mpsc::Sender<CoverJob>>> {
    static QUEUE: OnceLock<Option<Mutex<std::sync::mpsc::Sender<CoverJob>>>> = OnceLock::new();
    QUEUE
        .get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<CoverJob>();
            std::thread::Builder::new()
                .name("studio-covers".into())
                .spawn(move || {
                    for (path, album) in rx {
                        let px = opendj_engine::cover::find_sized(&path, &album, COVER_SIZE)
                            .filter(|c| c.rgba.len() == (c.width * c.height * 4) as usize)
                            .map(|c| Pixels::clone_from_slice(&c.rgba, c.width, c.height));
                        if let Ok(mut c) = covers().lock() {
                            c.insert(path, Cover::Done(px));
                        }
                        VERSION.fetch_add(1, Ordering::Relaxed);
                    }
                })
                .ok()
                .map(|_| Mutex::new(tx))
        })
        .as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, bpm: f64, key: &str, genre: &str) -> Song {
        Song {
            path: format!("/m/{title}.mp3").into(),
            title: title.into(),
            artist: "Oda Wren".into(),
            genre: genre.into(),
            bpm,
            key: key.into(),
            duration: 300.0,
            grid: BeatGrid::constant(bpm, 0.3),
            ..Song::default()
        }
    }

    #[test]
    fn a_song_is_warped_from_its_first_beat() {
        let s = song("Drift", 120.0, "8A", "House");
        let p = s.placed(124.0);
        let a = p.clip.audio.as_ref().expect("audio");
        assert_eq!(a.warp.first(), Some(&(0.0, 0.3)));
        // 299.7 s at 120 BPM, whole beats.
        assert_eq!(p.length, 599.0);
        assert_eq!(a.warp.last().map(|w| w.1), Some(300.0));
        // It plays at the set's tempo, whatever its own.
        assert!((a.seconds(8.0, 124.0).0 - 4.3).abs() < 1e-9);
    }

    #[test]
    fn a_song_without_a_grid_plays_at_its_own_speed() {
        let mut s = song("Raw", 0.0, "", "");
        s.grid = BeatGrid::default();
        let p = s.placed(120.0);
        assert!(p.clip.audio.as_ref().is_some_and(|a| a.warp.is_empty()));
        assert_eq!(p.length, 600.0);
    }

    #[test]
    fn the_chips_narrow_the_collection() {
        let all = [
            song("A", 124.0, "8A", "House"),
            song("B", 128.0, "8A", "House"),
            song("C", 123.0, "3B", "Techno"),
            song("D", 122.0, "9A", "house"),
        ];
        let names = |f: &Filter| -> String {
            all.iter()
                .filter(|s| f.matches(s))
                .map(|s| s.title.as_str())
                .collect()
        };
        let mut f = Filter {
            bpm: Some(124.0),
            ..Filter::default()
        };
        assert_eq!(names(&f), "ACD");
        f.key = Key::parse("8A");
        assert_eq!(names(&f), "AD");
        f.genre = Some("House".into());
        assert_eq!(names(&f), "AD");
        f.words = "wren".into();
        assert_eq!(names(&f), "AD");
        f.words = "nobody".into();
        assert_eq!(names(&f), "");
    }

    #[test]
    fn genres_are_listed_once() {
        let s = Songs::new(vec![
            song("A", 1.0, "", "House"),
            song("B", 1.0, "", "house"),
            song("C", 1.0, "", "Disco"),
        ]);
        assert_eq!(s.genres(), ["Disco", "House"]);
        assert!(s.find(Path::new("/m/C.mp3")).is_some());
    }
}

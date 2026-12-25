//! Brings a Traktor library into the collection at start, when the DJ turns
//! it on in Settings > Library: the tracks in `collection.nml` with their
//! tags, hot cues, saved loops and beat grid, and the playlist tree, folders
//! within folders as Traktor has them. It only reads the file, never writes
//! it.
//!
//! `collection.nml` is XML. Each `COLLECTION/ENTRY` is a track: `LOCATION`
//! names its file (`VOLUME`, `DIR` with `/:` between folders, `FILE`),
//! `INFO` its tags, `TEMPO` its tempo, `MUSICAL_KEY` its key (0 to 23), and
//! each `CUE_V2` a cue, loop or grid marker, its `START` and `LEN` in
//! milliseconds. `PLAYLISTS` holds a tree of `NODE`s: `TYPE="FOLDER"` with
//! `SUBNODES`, `TYPE="PLAYLIST"` whose `PRIMARYKEY`s name tracks by
//! volume, folder and file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use opendj_engine::beats::{BeatGrid, GridMarker};
use opendj_engine::import::{ImportedEntry, ImportedList, ImportedListKind};
use opendj_engine::{Hotcue, LibraryInfo, Marker, MarkerKind, Source, Track, MEMORY_CUE};
use roxmltree::{Document, Node};

use crate::{ImportPart, ImportedLibrary, LibraryImport, ListGroup};

pub const PLAYLISTS: &str = "playlists";

pub struct Traktor;

/// Traktor's collection where Traktor keeps it, the newest version's (or
/// `OPENDJ_TRAKTOR_COLLECTION`).
pub fn default_database() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("OPENDJ_TRAKTOR_COLLECTION") {
        return Some(PathBuf::from(p));
    }
    let home = opendj_engine::paths::home_dir()?;
    newest_collection(&home.join("Documents").join("Native Instruments"))
}

/// The `collection.nml` of the newest "Traktor x.y.z" folder in `dir`.
fn newest_collection(dir: &Path) -> Option<PathBuf> {
    let mut found: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let version = name.strip_prefix("Traktor")?.trim();
            let file = e.path().join("collection.nml");
            file.is_file().then(|| {
                let v = version
                    .split('.')
                    .map(|n| n.trim().parse().unwrap_or(0))
                    .collect();
                (v, file)
            })
        })
        .collect();
    found.sort();
    found.pop().map(|(_, f)| f)
}

impl LibraryImport for Traktor {
    fn id(&self) -> &str {
        "traktor"
    }

    fn title(&self) -> &str {
        "Traktor"
    }

    fn database(&self) -> Option<PathBuf> {
        default_database()
    }

    fn parts(&self) -> Vec<ImportPart> {
        vec![
            ImportPart::NewTracks,
            ImportPart::HotCues,
            ImportPart::MemoryCues,
            ImportPart::Loops,
            ImportPart::Grids,
            ImportPart::Colors,
            ImportPart::Ratings,
        ]
    }

    fn list_groups(&self) -> Vec<ListGroup> {
        vec![ListGroup {
            id: PLAYLISTS,
            title: "Playlists",
            detail: "Your Traktor playlists, in their folders.",
            on_by_default: true,
        }]
    }

    fn preview(&self, database: &Path) -> Result<String, String> {
        preview(database)
    }

    fn read(&self, database: &Path, groups: &[&str]) -> Result<ImportedLibrary, String> {
        let library = read(database, groups, Path::exists)?;
        eprintln!(
            "Traktor library: {} tracks here, {} lists",
            library.tracks.len(),
            library.lists.len()
        );
        Ok(library)
    }
}

fn load(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("can't read {}: {e}", path.display()))
}

fn document(text: &str) -> Result<Document<'_>, String> {
    let doc = Document::parse(text).map_err(|e| e.to_string())?;
    if !doc.root_element().has_tag_name("NML") {
        return Err("not a Traktor collection (collection.nml)".into());
    }
    Ok(doc)
}

/// "1,204 tracks and 37 playlists."
pub fn preview(path: &Path) -> Result<String, String> {
    let text = load(path)?;
    let doc = document(&text)?;
    let tracks = collection(&doc).count();
    let lists = playlists(&doc, &HashMap::new()).len();
    let n = |count: usize, one: &str, many: &str| {
        format!("{count} {}", if count == 1 { one } else { many })
    };
    Ok(format!(
        "{} and {}.",
        n(tracks, "track", "tracks"),
        n(lists, "playlist", "playlists")
    ))
}

/// The tracks whose files `exists` says are here, and the playlists in
/// `groups`.
pub fn read(
    path: &Path,
    groups: &[&str],
    exists: impl Fn(&Path) -> bool,
) -> Result<ImportedLibrary, String> {
    let text = load(path)?;
    let doc = document(&text)?;
    // Playlists name a track by its key: volume, folders and file.
    let mut files: HashMap<String, PathBuf> = HashMap::new();
    let mut tracks = Vec::new();
    for n in collection(&doc) {
        let Some((key, file)) = location(n, &exists) else {
            continue;
        };
        if exists(&file) {
            tracks.push(track(n, file.clone()));
        }
        files.insert(key, file);
    }
    let lists = if groups.contains(&PLAYLISTS) {
        playlists(&doc, &files)
    } else {
        Vec::new()
    };
    Ok(ImportedLibrary { tracks, lists })
}

fn collection<'a>(doc: &'a Document) -> impl Iterator<Item = Node<'a, 'a>> {
    doc.root_element()
        .children()
        .filter(|n| n.has_tag_name("COLLECTION"))
        .flat_map(|c| c.children().filter(|n| n.has_tag_name("ENTRY")))
}

fn child<'a>(n: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    n.children().find(|c| c.has_tag_name(name))
}

fn text(n: Option<Node>, name: &str) -> String {
    n.and_then(|n| n.attribute(name))
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn number(n: Option<Node>, name: &str) -> Option<f64> {
    n?.attribute(name)?.trim().parse().ok()
}

/// A track's key as playlists name it ("Macintosh HD/:Users/:dj/:a.mp3"),
/// and its file. On a Mac the volume is the disk's name: the startup disk's
/// files are at the path itself, another disk's under /Volumes. On Windows
/// it is the drive ("C:").
fn location(n: Node, exists: &impl Fn(&Path) -> bool) -> Option<(String, PathBuf)> {
    let l = child(n, "LOCATION")?;
    let (volume, dir, file) = (
        l.attribute("VOLUME").unwrap_or_default(),
        l.attribute("DIR").unwrap_or_default(),
        l.attribute("FILE").unwrap_or_default(),
    );
    if file.is_empty() {
        return None;
    }
    let key = format!("{volume}{dir}{file}");
    let path = format!("{}{file}", dir.replace("/:", "/"));
    let drive =
        volume.len() == 2 && volume.ends_with(':') && volume.as_bytes()[0].is_ascii_alphabetic();
    let file = if drive {
        PathBuf::from(format!("{volume}{path}"))
    } else {
        let plain = PathBuf::from(&path);
        let other = Path::new("/Volumes")
            .join(volume)
            .join(path.trim_start_matches('/'));
        if !volume.is_empty() && !exists(&plain) && exists(&other) {
            other
        } else {
            plain
        }
    };
    Some((key, file))
}

/// Traktor's day ("2022/4/9") as a Unix time.
fn day(text: &str) -> Option<i64> {
    let mut parts = text.trim().splitn(3, '/');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    let iso = format!(
        "{:04}-{:02}-{:02}",
        y.parse::<u32>().ok()?,
        m.parse::<u32>().ok()?,
        d.parse::<u32>().ok()?
    );
    crate::virtualdj::lists::day_start(&iso)
}

/// `MUSICAL_KEY`'s value: 0 to 11 the major keys from C, 12 to 23 the
/// minor keys from C minor.
fn key_name(value: f64) -> Option<String> {
    const NOTES: [&str; 12] = [
        "C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B",
    ];
    let v = value as i64;
    if !(0..24).contains(&v) || value.fract() != 0.0 {
        return None;
    }
    let note = NOTES[(v % 12) as usize];
    Some(if v >= 12 {
        format!("{note}m")
    } else {
        note.to_string()
    })
}

/// Traktor's track colours, 1 to 7.
fn color(index: f64) -> Option<u32> {
    match index as i64 {
        1 => Some(0xE5_3935), // red
        2 => Some(0xFB_8C00), // orange
        3 => Some(0xFD_D835), // yellow
        4 => Some(0x43_A047), // green
        5 => Some(0x1E_88E5), // blue
        6 => Some(0x8E_24AA), // violet
        7 => Some(0xD8_1B60), // magenta
        _ => None,
    }
}

// CUE_V2 types.
const CUE: i64 = 0;
const FADE_IN: i64 = 1;
const FADE_OUT: i64 = 2;
const LOAD: i64 = 3;
const GRID: i64 = 4;
const LOOP: i64 = 5;

fn track(n: Node, file: PathBuf) -> Track {
    let info = child(n, "INFO");
    let album = child(n, "ALBUM");
    let bpm = number(child(n, "TEMPO"), "BPM").unwrap_or(0.0).max(0.0);
    let mut hotcues: Vec<Hotcue> = Vec::new();
    let mut markers = Vec::new();
    let mut grid = Vec::new();
    let mut memory = MEMORY_CUE;
    for c in n.children().filter(|c| c.has_tag_name("CUE_V2")) {
        let Some(start) = number(Some(c), "START") else {
            continue;
        };
        let seconds = start / 1000.0;
        let kind = number(Some(c), "TYPE").unwrap_or(0.0) as i64;
        let len = number(Some(c), "LEN").unwrap_or(0.0);
        let end = (kind == LOOP && len > 0.0).then_some((start + len) / 1000.0);
        let name = text(Some(c), "NAME");
        // Traktor names cues it set itself "n.n.", grids "AutoGrid".
        let name = if name == "n.n." || name == "AutoGrid" {
            String::new()
        } else {
            name
        };
        if kind == GRID {
            grid.push(GridMarker {
                seconds,
                bpm: number(child(c, "GRID"), "BPM").unwrap_or(bpm),
            });
        }
        let slot = number(Some(c), "HOTCUE").unwrap_or(-1.0);
        let number = if slot >= 0.0 {
            slot as usize
        } else {
            match kind {
                CUE | LOAD | LOOP => {
                    memory += 1;
                    memory - 1
                }
                FADE_IN | FADE_OUT => {
                    markers.push(Marker {
                        kind: MarkerKind::Automix,
                        seconds,
                        end: None,
                        name: if kind == FADE_IN {
                            "realStart"
                        } else {
                            "fadeStart"
                        }
                        .into(),
                        color: None,
                        detected: false,
                    });
                    continue;
                }
                _ => continue,
            }
        };
        if !hotcues.iter().any(|h| h.number == number) {
            hotcues.push(Hotcue {
                number,
                seconds,
                name,
                end,
                color: None,
            });
        }
    }
    hotcues.sort_by_key(|h| h.number);
    grid.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    let key = number(child(n, "MUSICAL_KEY"), "VALUE")
        .and_then(key_name)
        .unwrap_or_else(|| text(info, "KEY"));
    let duration = number(info, "PLAYTIME_FLOAT")
        .or_else(|| number(info, "PLAYTIME"))
        .unwrap_or(0.0)
        .max(0.0);
    let year = text(info, "RELEASE_DATE")
        .split('/')
        .next()
        .filter(|y| y.len() == 4 && *y != "0000")
        .unwrap_or_default()
        .to_string();
    let mut t = Track {
        id: 0,
        artist: text(Some(n), "ARTIST"),
        title: text(Some(n), "TITLE"),
        album: text(album, "TITLE"),
        genre: text(info, "GENRE"),
        // 0 to 255, 51 a star.
        rating: (number(info, "RANKING").unwrap_or(0.0) / 51.0)
            .round()
            .clamp(0.0, 5.0) as u8,
        bpm,
        key,
        duration,
        first_beat: grid.first().map_or(0.0, |m| m.seconds),
        grid: Default::default(),
        source: Source::File(file),
        waveform: Arc::default(),
        audio: None,
        cover: None,
        info: LibraryInfo {
            comment: text(info, "COMMENT"),
            color: number(info, "COLOR").and_then(color),
            play_count: number(info, "PLAYCOUNT").unwrap_or(0.0).max(0.0) as u32,
            hotcues,
            fixed_grid: !grid.is_empty(),
            year,
            track_number: number(album, "TRACK").unwrap_or(0.0).max(0.0) as u32,
            label: text(info, "LABEL"),
            remixer: text(info, "REMIXER"),
            remix: text(info, "MIX"),
            composer: text(info, "PRODUCER"),
            added: info
                .and_then(|i| i.attribute("IMPORT_DATE"))
                .and_then(day)
                .unwrap_or(0),
            last_played: info.and_then(|i| i.attribute("LAST_PLAYED")).and_then(day),
            markers,
            ..Default::default()
        },
    };
    if !grid.is_empty() {
        t.set_grid(BeatGrid::new(grid));
    }
    to_opendj_timeline(&mut t);
    t
}

/// Moves a track's grid, cues and loops from Traktor's timeline to
/// openDJ's, which for most MP3s runs earlier (see
/// [`opendj_engine::decode::traktor_offset`]).
fn to_opendj_timeline(t: &mut Track) {
    let Source::File(path) = &t.source else {
        return;
    };
    if t.grid.is_empty() && t.info.hotcues.is_empty() && t.info.markers.is_empty() {
        return;
    }
    let lead = opendj_engine::decode::traktor_offset(path);
    t.shift_times(-lead);
}

/// The playlist tree under `$ROOT`, folders within folders, in Traktor's
/// order. Traktor's own lists (`_LOOPS`, `_RECORDINGS`) stay out. Smart
/// lists come in as smart lists when openDJ's search can say their search
/// (see [`smart_query`]); the rest stay out.
fn playlists(doc: &Document, files: &HashMap<String, PathBuf>) -> Vec<ImportedList> {
    let mut out = Vec::new();
    let root = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("PLAYLISTS"))
        .and_then(|p| p.children().find(|n| n.has_tag_name("NODE")));
    if let Some(root) = root {
        walk(root, &mut Vec::new(), files, &mut out);
    }
    out
}

fn walk(
    folder: Node,
    path: &mut Vec<String>,
    files: &HashMap<String, PathBuf>,
    out: &mut Vec<ImportedList>,
) {
    let nodes = folder
        .children()
        .filter(|n| n.has_tag_name("SUBNODES"))
        .flat_map(|s| s.children().filter(|n| n.has_tag_name("NODE")));
    for n in nodes {
        let name = text(Some(n), "NAME");
        match n.attribute("TYPE") {
            Some("FOLDER") => {
                path.push(name);
                walk(n, path, files, out);
                path.pop();
            }
            Some("PLAYLIST") if !name.starts_with('_') => {
                let entries = child(n, "PLAYLIST")
                    .into_iter()
                    .flat_map(|p| p.children().filter(|e| e.has_tag_name("ENTRY")))
                    .filter_map(|e| {
                        let key = child(e, "PRIMARYKEY")?.attribute("KEY")?;
                        let file = files.get(key).cloned().unwrap_or_else(|| {
                            // A track that isn't in the collection: its key
                            // still names the file.
                            let dir = key.find("/:").map_or(key, |i| &key[i..]);
                            PathBuf::from(dir.replace("/:", "/"))
                        });
                        Some(ImportedEntry::new(file, None))
                    })
                    .collect();
                out.push(ImportedList {
                    folders: path.clone(),
                    name,
                    kind: ImportedListKind::List,
                    entries,
                });
            }
            Some("SMARTLIST") => {
                let query = child(n, "SMARTLIST")
                    .and_then(|l| child(l, "SEARCH_EXPRESSION"))
                    .and_then(|e| e.attribute("QUERY"))
                    .and_then(smart_query);
                if let Some(query) = query {
                    out.push(ImportedList {
                        folders: path.clone(),
                        name,
                        kind: ImportedListKind::Smart { query },
                        entries: Vec::new(),
                    });
                }
            }
            _ => {}
        }
    }
}

/// A Traktor smart list's search (`$GENRE % "Techno" AND $BPM > 120`) in
/// openDJ's search syntax, or None when part of it has no match here.
/// Fields are compared with `%` (contains), `==`, `!=`, `<`, `<=`, `>`
/// and `>=`; joined by `AND`, `OR` and `NOT`, in brackets.
pub fn smart_query(text: &str) -> Option<String> {
    let tokens = tokens(text)?;
    let mut at = 0;
    let q = or_expr(&tokens, &mut at)?;
    (at == tokens.len()).then_some(q)
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Field(String),
    Op(&'static str),
    Value(String),
    And,
    Or,
    Not,
    Open,
    Close,
}

fn tokens(text: &str) -> Option<Vec<Tok>> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        match c {
            c if c.is_whitespace() => {
                chars.next();
            }
            '(' => {
                chars.next();
                out.push(Tok::Open);
            }
            ')' => {
                chars.next();
                out.push(Tok::Close);
            }
            '"' => {
                chars.next();
                let mut v = String::new();
                loop {
                    match chars.next()? {
                        '"' => break,
                        c => v.push(c),
                    }
                }
                out.push(Tok::Value(v));
            }
            '%' | '=' | '!' | '<' | '>' => {
                chars.next();
                let eq = chars.peek() == Some(&'=');
                if eq {
                    chars.next();
                }
                out.push(Tok::Op(match (c, eq) {
                    ('%', false) => "%",
                    ('=', true) => "==",
                    ('!', true) => "!=",
                    ('<', false) => "<",
                    ('<', true) => "<=",
                    ('>', false) => ">",
                    ('>', true) => ">=",
                    _ => return None,
                }));
            }
            _ => {
                let mut w = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_whitespace() || "()\"%=!<>".contains(c) {
                        break;
                    }
                    w.push(c);
                    chars.next();
                }
                out.push(match w.to_ascii_uppercase().as_str() {
                    "AND" => Tok::And,
                    "OR" => Tok::Or,
                    "NOT" => Tok::Not,
                    _ if w.starts_with('$') => Tok::Field(w[1..].to_ascii_uppercase()),
                    _ => Tok::Value(w),
                });
            }
        }
    }
    Some(out)
}

/// Terms joined by `OR`.
fn or_expr(t: &[Tok], at: &mut usize) -> Option<String> {
    let mut parts = vec![and_expr(t, at)?];
    while t.get(*at) == Some(&Tok::Or) {
        *at += 1;
        parts.push(and_expr(t, at)?);
    }
    Some(if parts.len() == 1 {
        parts.remove(0)
    } else {
        format!("({})", parts.join(" | "))
    })
}

/// Terms joined by `AND` (or side by side).
fn and_expr(t: &[Tok], at: &mut usize) -> Option<String> {
    let mut parts = vec![not_expr(t, at)?];
    loop {
        match t.get(*at) {
            Some(Tok::And) => *at += 1,
            Some(Tok::Field(_) | Tok::Not | Tok::Open) => {}
            _ => break,
        }
        parts.push(not_expr(t, at)?);
    }
    Some(parts.join(" "))
}

fn not_expr(t: &[Tok], at: &mut usize) -> Option<String> {
    if t.get(*at) == Some(&Tok::Not) {
        *at += 1;
        let inner = not_expr(t, at)?;
        return Some(if inner.starts_with('(') {
            format!("-{inner}")
        } else {
            format!("-({inner})")
        });
    }
    if t.get(*at) == Some(&Tok::Open) {
        *at += 1;
        let inner = or_expr(t, at)?;
        if t.get(*at) != Some(&Tok::Close) {
            return None;
        }
        *at += 1;
        return Some(if inner.starts_with('(') {
            inner
        } else {
            format!("({inner})")
        });
    }
    let (Some(Tok::Field(f)), Some(Tok::Op(op)), Some(Tok::Value(v))) =
        (t.get(*at), t.get(*at + 1), t.get(*at + 2))
    else {
        return None;
    };
    *at += 3;
    term(f, op, v)
}

/// One comparison in openDJ's search.
fn term(field: &str, op: &str, value: &str) -> Option<String> {
    let text_field = match field {
        "ARTIST" => Some("artist"),
        "TITLE" => Some("title"),
        "ALBUM" => Some("album"),
        "GENRE" => Some("genre"),
        "LABEL" => Some("label"),
        "COMMENT" => Some("comment"),
        "REMIXER" => Some("remixer"),
        "COMPOSER" | "PRODUCER" => Some("composer"),
        _ => None,
    };
    let quoted = |v: &str| {
        if v.is_empty() || v.chars().any(|c| c.is_whitespace() || "()|\"".contains(c)) {
            format!("\"{}\"", v.replace('"', ""))
        } else {
            v.to_string()
        }
    };
    if let Some(name) = text_field {
        return match op {
            "%" => Some(format!("{name}:{}", quoted(value))),
            "==" => Some(format!("{name}:={}", quoted(value))),
            "!=" => Some(format!("-{name}:={}", quoted(value))),
            _ => None,
        };
    }
    let (name, number) = match field {
        "BPM" => ("bpm", value.parse::<f64>().ok()?),
        "PLAYCOUNT" => ("played", value.parse::<f64>().ok()?),
        // Traktor keeps 0 to 255; five stars is 255.
        "RATING" => {
            let r: f64 = value.parse().ok()?;
            ("rating", if r > 5.0 { (r / 51.0).round() } else { r })
        }
        _ => return None,
    };
    let n = if number.fract() == 0.0 {
        format!("{}", number as i64)
    } else {
        format!("{number}")
    };
    Some(match op {
        "==" | "%" => format!("{name}:{n}"),
        "!=" => format!("-{name}:{n}"),
        "<" | "<=" | ">" | ">=" => format!("{name}:{op}{n}"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no" ?>
<NML VERSION="19"><HEAD COMPANY="www.native-instruments.com" PROGRAM="Traktor"></HEAD>
<MUSICFOLDERS></MUSICFOLDERS>
<COLLECTION ENTRIES="3">
<ENTRY MODIFIED_DATE="2023/1/5" TITLE="Glue" ARTIST="Bicep">
<LOCATION DIR="/:Users/:dj/:Music/:" FILE="Bicep - Glue.mp3" VOLUME="Macintosh HD" VOLUMEID="abc"></LOCATION>
<ALBUM TRACK="3" TITLE="Bicep"></ALBUM>
<INFO BITRATE="320000" GENRE="Electronic" LABEL="Ninja Tune" COMMENT="nice" KEY="5m" PLAYCOUNT="7" PLAYTIME="269" PLAYTIME_FLOAT="268.900" RANKING="204" IMPORT_DATE="2022/4/9" LAST_PLAYED="2023/1/5" RELEASE_DATE="2017/1/1" COLOR="5" MIX="Original Mix"></INFO>
<TEMPO BPM="120.000000" BPM_QUALITY="100.000000"></TEMPO>
<MUSICAL_KEY VALUE="17"></MUSICAL_KEY>
<CUE_V2 NAME="AutoGrid" DISPL_ORDER="0" TYPE="4" START="25.000" LEN="0.000000" REPEATS="-1" HOTCUE="0"><GRID BPM="120.000000"></GRID></CUE_V2>
<CUE_V2 NAME="Drop" DISPL_ORDER="0" TYPE="0" START="32025.000" LEN="0.000000" REPEATS="-1" HOTCUE="2"></CUE_V2>
<CUE_V2 NAME="n.n." DISPL_ORDER="0" TYPE="5" START="64025.000" LEN="8000.000" REPEATS="-1" HOTCUE="3"></CUE_V2>
<CUE_V2 NAME="Out" DISPL_ORDER="0" TYPE="2" START="200000.000" LEN="0.000000" REPEATS="-1" HOTCUE="-1"></CUE_V2>
<CUE_V2 NAME="Mem" DISPL_ORDER="0" TYPE="0" START="1000.000" LEN="0.000000" REPEATS="-1" HOTCUE="-1"></CUE_V2>
</ENTRY>
<ENTRY TITLE="Other" ARTIST="X">
<LOCATION DIR="/:Music/:" FILE="other.mp3" VOLUME="C:"></LOCATION>
<INFO PLAYTIME="200"></INFO>
</ENTRY>
<ENTRY TITLE="Away" ARTIST="Y">
<LOCATION DIR="/:Music/:" FILE="away.mp3" VOLUME="USB"></LOCATION>
</ENTRY>
</COLLECTION>
<SETS ENTRIES="0"></SETS>
<PLAYLISTS>
<NODE TYPE="FOLDER" NAME="$ROOT"><SUBNODES COUNT="4">
<NODE TYPE="PLAYLIST" NAME="_LOOPS"><PLAYLIST ENTRIES="0" TYPE="LIST" UUID="1"></PLAYLIST></NODE>
<NODE TYPE="PLAYLIST" NAME="Preparation"><PLAYLIST ENTRIES="1" TYPE="LIST" UUID="2">
<ENTRY><PRIMARYKEY TYPE="TRACK" KEY="C:/:Music/:other.mp3"></PRIMARYKEY></ENTRY>
</PLAYLIST></NODE>
<NODE TYPE="FOLDER" NAME="Gigs"><SUBNODES COUNT="2">
<NODE TYPE="FOLDER" NAME="2023"><SUBNODES COUNT="1">
<NODE TYPE="PLAYLIST" NAME="Friday"><PLAYLIST ENTRIES="2" TYPE="LIST" UUID="3">
<ENTRY><PRIMARYKEY TYPE="TRACK" KEY="Macintosh HD/:Users/:dj/:Music/:Bicep - Glue.mp3"></PRIMARYKEY></ENTRY>
<ENTRY><PRIMARYKEY TYPE="TRACK" KEY="USB/:Music/:away.mp3"></PRIMARYKEY></ENTRY>
</PLAYLIST></NODE>
</SUBNODES></NODE>
<NODE TYPE="FOLDER" NAME="Empty"><SUBNODES COUNT="0"></SUBNODES></NODE>
</SUBNODES></NODE>
<NODE TYPE="SMARTLIST" NAME="Techno"><SMARTLIST UUID="4"><SEARCH_EXPRESSION VERSION="1" QUERY="$GENRE % &quot;Techno&quot;"></SEARCH_EXPRESSION></SMARTLIST></NODE>
</SUBNODES></NODE>
</PLAYLISTS>
</NML>"#;

    #[test]
    fn smart_lists_say_their_search() {
        assert_eq!(
            smart_query(r#"$GENRE % "Deep House" AND $BPM >= 120 AND $BPM < 125"#).as_deref(),
            Some(r#"genre:"Deep House" bpm:>=120 bpm:<125"#)
        );
        assert_eq!(
            smart_query(r#"($GENRE == "Techno" OR $GENRE == "House") AND NOT $ARTIST % "x""#)
                .as_deref(),
            Some("(genre:=Techno | genre:=House) -(artist:x)")
        );
        assert_eq!(smart_query("$RATING >= 204").as_deref(), Some("rating:>=4"));
        assert_eq!(
            smart_query(r#"$MYSTERY % "a""#),
            None,
            "a field openDJ lacks"
        );
        assert_eq!(smart_query(r#"$GENRE % "a" AND"#), None);
    }

    /// An MP3 of 40 silent frames (MPEG-1 Layer III, 44.1 kHz) led by an
    /// `Info` frame whose LAME tag names LAME's usual delay of 576.
    fn write_mp3(path: &Path) {
        let frame = || {
            let mut f = vec![0u8; 417];
            f[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
            f
        };
        let mut tag = b"Info".to_vec();
        tag.extend(5u32.to_be_bytes());
        tag.extend(40u32.to_be_bytes());
        tag.extend([0; 100]);
        tag.extend(b"LAME3.100");
        tag.extend([0; 12]);
        tag.extend([0x24, 0x03, 0xe8]);
        let mut data = frame();
        data[36..36 + tag.len()].copy_from_slice(&tag);
        for _ in 0..40 {
            data.extend(frame());
        }
        std::fs::write(path, data).unwrap();
    }

    #[test]
    fn mp3_times_move_to_opendj_timeline() {
        let dir = std::env::temp_dir().join(format!("opendj-traktor-mp3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write_mp3(&dir.join("a.mp3"));
        let folder = format!("{}/", dir.display()).replace('/', "/:");
        let nml = format!(
            r#"<NML VERSION="19"><COLLECTION ENTRIES="1">
<ENTRY TITLE="A"><LOCATION DIR="{folder}" FILE="a.mp3" VOLUME=""></LOCATION>
<TEMPO BPM="120.000000"></TEMPO>
<CUE_V2 NAME="AutoGrid" TYPE="4" START="100.000" LEN="0" HOTCUE="0"><GRID BPM="120.000000"></GRID></CUE_V2>
<CUE_V2 NAME="Drop" TYPE="0" START="1000.000" LEN="0" HOTCUE="1"></CUE_V2>
<CUE_V2 NAME="n.n." TYPE="5" START="2000.000" LEN="500.000" HOTCUE="2"></CUE_V2>
</ENTRY></COLLECTION></NML>"#
        );
        let path = dir.join("collection.nml");
        std::fs::write(&path, nml).unwrap();
        let lib = read(&path, &[], |p: &Path| p.exists()).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        // Traktor counts the Info frame and the 1105-sample delay openDJ cuts.
        let lead = 2257.0 / 44_100.0;
        let t = &lib.tracks[0];
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(close(t.first_beat, 0.1 - lead));
        assert!(close(t.grid.markers()[0].seconds, 0.1 - lead));
        let h = &t.info.hotcues;
        assert!(close(h[1].seconds, 1.0 - lead));
        assert!(close(h[2].seconds, 2.0 - lead));
        assert!(close(h[2].end.unwrap(), 2.5 - lead));
    }

    fn write(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("opendj-traktor-{name}-{}.nml", std::process::id()));
        std::fs::write(&path, NML).unwrap();
        path
    }

    #[test]
    fn reads_a_traktor_collection() {
        let path = write("read");
        let here = |p: &Path| p.starts_with("/Users") || p.starts_with("/Volumes/USB");
        let lib = read(&path, &[PLAYLISTS], here).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(lib.tracks.len(), 2);
        let t = &lib.tracks[0];
        assert!(
            matches!(&t.source, Source::File(p) if p == Path::new("/Users/dj/Music/Bicep - Glue.mp3"))
        );
        assert_eq!((t.artist.as_str(), t.title.as_str()), ("Bicep", "Glue"));
        assert_eq!((t.rating, t.key.as_str(), t.bpm), (4, "Fm", 120.0));
        assert_eq!(t.duration, 268.9);
        let i = &t.info;
        assert_eq!((i.play_count, i.track_number), (7, 3));
        assert_eq!(
            (i.year.as_str(), i.remix.as_str()),
            ("2017", "Original Mix")
        );
        assert_eq!(i.label, "Ninja Tune");
        assert_eq!(i.color, Some(0x1E_88E5));
        assert!(i.added > 0 && i.last_played.is_some());
        assert_eq!(t.grid.markers().len(), 1);
        assert_eq!(t.first_beat, 0.025);
        // The grid marker on pad 1, the cue on pad 3, the loop on pad 4,
        // then a memory cue; the fade out is an Automix point.
        let pads: Vec<(usize, &str, Option<f64>)> = i
            .hotcues
            .iter()
            .map(|h| (h.number, h.name.as_str(), h.end))
            .collect();
        assert_eq!(
            pads,
            [
                (0, "", None),
                (2, "Drop", None),
                (3, "", Some(72.025)),
                (MEMORY_CUE, "Mem", None)
            ]
        );
        assert_eq!(i.markers.len(), 1);
        assert_eq!(i.markers[0].kind, MarkerKind::Automix);
        // A disk other than the startup disk is under /Volumes.
        assert!(
            matches!(&lib.tracks[1].source, Source::File(p) if p == Path::new("/Volumes/USB/Music/away.mp3"))
        );

        // Folders within folders and smart lists; Traktor's own lists left
        // out.
        let lists: Vec<String> = lib
            .lists
            .iter()
            .map(|l| {
                let mut p = l.folders.clone();
                p.push(l.name.clone());
                p.join("/")
            })
            .collect();
        assert_eq!(lists, ["Preparation", "Gigs/2023/Friday", "Techno"]);
        assert_eq!(
            lib.lists[2].kind,
            ImportedListKind::Smart {
                query: "genre:Techno".into()
            }
        );
        assert_eq!(
            lib.lists[0].entries[0].path,
            PathBuf::from("C:/Music/other.mp3")
        );
        let friday: Vec<&Path> = lib.lists[1]
            .entries
            .iter()
            .map(|e| e.path.as_path())
            .collect();
        assert_eq!(
            friday,
            [
                Path::new("/Users/dj/Music/Bicep - Glue.mp3"),
                Path::new("/Volumes/USB/Music/away.mp3")
            ]
        );
    }

    #[test]
    fn previews_and_rejects_other_files() {
        let path = write("preview");
        assert_eq!(preview(&path).unwrap(), "3 tracks and 3 playlists.");
        std::fs::remove_file(&path).ok();
        assert!(document("<DJ_PLAYLISTS/>").is_err());
    }

    #[test]
    fn keys_and_days() {
        assert_eq!(key_name(0.0).as_deref(), Some("C"));
        assert_eq!(key_name(21.0).as_deref(), Some("Am"));
        assert_eq!(key_name(24.0), None);
        assert_eq!(day("1970/1/2"), Some(86_400));
        assert_eq!(day("junk"), None);
    }

    #[test]
    fn finds_the_newest_traktor_folder() {
        let dir = std::env::temp_dir().join(format!("opendj-ni-{}", std::process::id()));
        for v in ["Traktor 3.4.0", "Traktor 3.10.1", "Traktor Kontrol S2"] {
            std::fs::create_dir_all(dir.join(v)).unwrap();
        }
        for v in ["Traktor 3.4.0", "Traktor 3.10.1"] {
            std::fs::write(dir.join(v).join("collection.nml"), "").unwrap();
        }
        assert_eq!(
            newest_collection(&dir),
            Some(dir.join("Traktor 3.10.1").join("collection.nml"))
        );
        std::fs::remove_dir_all(dir).ok();
    }
}

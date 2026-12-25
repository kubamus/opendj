//! Collect All and Save: every file a set plays copied into a `Media`
//! folder beside the set, so the set and that folder can move to another
//! disk or computer and still open whole.
//!
//! Files are found in the set's saved form (every `path` in it), not by
//! walking the types, so a new device that names a file is covered the
//! day it is added. The same audio is copied once, however many paths
//! name it (by SHA-256 of its content); each copy is read back and
//! compared before the set names it; the sources are never touched.
//!
//! A set file names what is in its `Media` folder by its place there,
//! behind [`MARK`]: [`crate::set_file::write`] and `read` swap between
//! that and the full paths the rest of the studio works with.

use crate::set_file::SetFile;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The folder beside the set file that holds its collected files.
pub const FOLDER: &str = "Media";

/// What a path in a set file starts with when it is a place in the set's
/// own folder: `@set/Media/Kick.wav`. A full path on any system never
/// starts with it.
pub const MARK: &str = "@set/";

/// The key every file a set names is saved under.
const KEY: &str = "path";

/// Calls `f` with every file a saved set names.
fn each(value: &mut Value, f: &mut dyn FnMut(&mut String)) {
    match value {
        Value::Object(map) => {
            for (key, v) in map.iter_mut() {
                match v {
                    Value::String(s) if key == KEY => {
                        if !s.is_empty() {
                            f(s)
                        }
                    }
                    _ => each(v, f),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| each(v, f)),
        _ => {}
    }
}

/// The folder a set file sits in.
pub fn folder_of(set_path: &Path) -> PathBuf {
    match set_path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// `path` as a marked place, when it is inside `folder`'s `Media`.
fn marked(path: &str, folder: &Path) -> Option<String> {
    let rest = Path::new(path).strip_prefix(folder.join(FOLDER)).ok()?;
    let mut out = format!("{MARK}{FOLDER}");
    let mut any = false;
    for c in rest.components() {
        let std::path::Component::Normal(part) = c else {
            return None;
        };
        let part = part.to_str()?;
        if part.contains(['/', '\\']) {
            return None;
        }
        out.push('/');
        out.push_str(part);
        any = true;
    }
    any.then_some(out)
}

/// The full path of a marked place in `folder`; None when the text isn't
/// marked or would reach outside the folder.
fn unmarked(text: &str, folder: &Path) -> Option<PathBuf> {
    let rest = text.strip_prefix(MARK)?;
    let mut path = folder.to_path_buf();
    for part in rest.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(['\\', ':']) {
            return None;
        }
        path.push(part);
    }
    Some(path)
}

/// The set as a file in `folder` has it: files in its `Media` by their
/// place there. None when it names none, and the set is written as it is.
pub(crate) fn for_file(set: &SetFile, folder: &Path) -> Result<Option<SetFile>, String> {
    let mut value = serde_json::to_value(set).map_err(|e| e.to_string())?;
    let mut any = false;
    each(&mut value, &mut |s| {
        if let Some(m) = marked(s, folder) {
            *s = m;
            any = true;
        }
    });
    if !any {
        return Ok(None);
    }
    serde_json::from_value(value)
        .map(Some)
        .map_err(|e| e.to_string())
}

/// The set read from a file in `folder`, with its marked places as full
/// paths. A set with none comes back untouched.
pub(crate) fn from_file(set: SetFile, folder: &Path) -> Result<SetFile, String> {
    let mut value = serde_json::to_value(&set).map_err(|e| e.to_string())?;
    let mut any = false;
    each(&mut value, &mut |s| {
        if let Some(p) = unmarked(s, folder).and_then(|p| p.to_str().map(String::from)) {
            *s = p;
            any = true;
        }
    });
    if !any {
        return Ok(set);
    }
    serde_json::from_value(value).map_err(|e| e.to_string())
}

/// What Collect All and Save would do to a set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// The files to copy, with their sizes in bytes.
    pub copy: Vec<(PathBuf, u64)>,
    /// Files the set names that aren't there.
    pub missing: Vec<PathBuf>,
    /// The sizes together (before the same audio under two names is
    /// found, so the copies may take less).
    pub bytes: u64,
}

impl Plan {
    /// "14 files (312 MB)".
    pub fn text(&self) -> String {
        let n = self.copy.len();
        format!(
            "{n} file{} ({})",
            if n == 1 { "" } else { "s" },
            size_text(self.bytes)
        )
    }
}

/// A size as people read it: "312 MB", "1.4 GB".
pub fn size_text(bytes: u64) -> String {
    let mb = bytes as f64 / 1_000_000.0;
    if mb >= 1000.0 {
        format!("{:.1} GB", mb / 1000.0)
    } else if mb >= 10.0 {
        format!("{mb:.0} MB")
    } else if mb >= 0.1 {
        format!("{mb:.1} MB")
    } else {
        format!("{:.0} KB", (bytes as f64 / 1000.0).ceil())
    }
}

/// Every file `set` names, once each, in the order it names them.
pub fn files(set: &SetFile) -> Result<Vec<PathBuf>, String> {
    let mut value = serde_json::to_value(set).map_err(|e| e.to_string())?;
    let mut out: Vec<PathBuf> = Vec::new();
    each(&mut value, &mut |s| {
        let p = PathBuf::from(&*s);
        if !out.contains(&p) {
            out.push(p);
        }
    });
    Ok(out)
}

/// What collecting `set` into `folder` (where its file is) would copy:
/// every file it names that isn't in that folder's `Media` already.
pub fn plan(set: &SetFile, folder: &Path) -> Result<Plan, String> {
    let media = folder.join(FOLDER);
    let mut plan = Plan::default();
    for path in files(set)? {
        if path.starts_with(&media) {
            continue;
        }
        match std::fs::metadata(&path) {
            Ok(m) if m.is_file() => {
                plan.bytes += m.len();
                plan.copy.push((path, m.len()));
            }
            _ => plan.missing.push(path),
        }
    }
    Ok(plan)
}

/// What a copy did.
#[derive(Clone, Debug, Default)]
pub struct Copied {
    /// Where each collected file is now.
    pub moved: HashMap<PathBuf, PathBuf>,
    /// Files that couldn't be copied, and why.
    pub failed: Vec<(PathBuf, String)>,
    /// Bytes written (the same audio twice is written once).
    pub written: u64,
}

impl Copied {
    /// For the status line, after the set's name: what was collected,
    /// what wasn't copied and why, and what wasn't found (`missing`).
    pub fn text(&self, missing: &[PathBuf]) -> String {
        let mut parts = Vec::new();
        let n = self.moved.len();
        if n > 0 {
            parts.push(format!(
                "{n} file{} in {FOLDER}",
                if n == 1 { "" } else { "s" }
            ));
        }
        if let Some((p, why)) = self.failed.first() {
            parts.push(format!(
                "{} not copied ({}: {why})",
                self.failed.len(),
                file_name(p)
            ));
        }
        if let Some(text) = missing_text(missing) {
            parts.push(text);
        }
        parts.join(" · ")
    }
}

/// "2 not found (Kick.wav, …)", or None when nothing is missing.
pub fn missing_text(missing: &[PathBuf]) -> Option<String> {
    let first = missing.first()?;
    Some(format!(
        "{} not found ({}{})",
        missing.len(),
        file_name(first),
        if missing.len() > 1 { ", …" } else { "" }
    ))
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into())
}

type Hash = [u8; 32];

fn hash_file(path: &Path) -> std::io::Result<Hash> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().into())
}

/// A file name that is valid on Windows, macOS and Linux alike.
pub fn safe_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    while out.ends_with(['.', ' ']) {
        out.pop();
    }
    let stem = out
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if out.is_empty() || reserved {
        out.insert(0, '_');
    }
    out
}

/// `name` with eight characters of the content's hash before its
/// extension: the name a file takes when another file has its own.
fn hashed_name(name: &str, hash: &Hash) -> String {
    let tag: String = hash[..4].iter().map(|b| format!("{b:02x}")).collect();
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem}-{tag}.{ext}"),
        _ => format!("{name}-{tag}"),
    }
}

/// Copies the plan's files into `folder`'s `Media`, calling `progress`
/// with the bytes read so far. A file that fails is left out and the rest
/// go on; nothing but `Media` is written to.
pub fn copy(plan: &Plan, folder: &Path, progress: &dyn Fn(u64)) -> Result<Copied, String> {
    let media = folder.join(FOLDER);
    std::fs::create_dir_all(&media).map_err(|e| format!("{}: {e}", media.display()))?;
    // What Media holds already: by content, and its names without case
    // (two names that differ only by case are one file on most disks).
    let mut by_hash: HashMap<Hash, PathBuf> = HashMap::new();
    let mut names: HashMap<String, Hash> = HashMap::new();
    let listing = std::fs::read_dir(&media).map_err(|e| format!("{}: {e}", media.display()))?;
    for entry in listing.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(COPYING) {
            // Left by a copy that was cut off.
            let _ = std::fs::remove_file(&path);
            continue;
        }
        if let Ok(h) = hash_file(&path) {
            names.insert(name.to_lowercase(), h);
            by_hash.entry(h).or_insert(path);
        }
    }
    let mut out = Copied::default();
    let mut read = 0u64;
    for (source, size) in &plan.copy {
        let name = safe_name(&file_name(source));
        let temp = media.join(format!("{COPYING}{name}"));
        match copy_one(source, &temp, &|n| progress(read + n)) {
            Ok(hash) => {
                if let Some(there) = by_hash.get(&hash) {
                    // The same audio is in Media already.
                    let _ = std::fs::remove_file(&temp);
                    out.moved.insert(source.clone(), there.clone());
                } else {
                    // Another file has its name (one Media couldn't
                    // read counts too): it takes a name of its own.
                    let taken =
                        names.contains_key(&name.to_lowercase()) || media.join(&name).exists();
                    let name = if taken {
                        hashed_name(&name, &hash)
                    } else {
                        name
                    };
                    let dest = media.join(&name);
                    let renamed = if dest.exists() {
                        Err(std::io::Error::other("its name is taken in Media"))
                    } else {
                        std::fs::rename(&temp, &dest)
                    };
                    match renamed {
                        Ok(()) => {
                            names.insert(name.to_lowercase(), hash);
                            by_hash.insert(hash, dest.clone());
                            out.written += size;
                            out.moved.insert(source.clone(), dest);
                        }
                        Err(e) => {
                            let _ = std::fs::remove_file(&temp);
                            out.failed.push((source.clone(), e.to_string()));
                        }
                    }
                }
            }
            Err(e) => {
                let _ = std::fs::remove_file(&temp);
                out.failed.push((source.clone(), e));
            }
        }
        read += size;
        progress(read);
    }
    Ok(out)
}

/// What a copy under way is named with in front, until it is checked and
/// renamed.
const COPYING: &str = ".opendj-copying-";

/// How much is copied at a time, and the pause after each.
const BLOCK: usize = 1 << 20;
const REST: std::time::Duration = std::time::Duration::from_millis(4);

/// Copies `source` to `temp`, flushed to the disk, then reads `temp` back
/// and compares; returns the content's hash.
fn copy_one(source: &Path, temp: &Path, progress: &dyn Fn(u64)) -> Result<Hash, String> {
    let mut from = std::fs::File::open(source).map_err(|e| e.to_string())?;
    let mut to = std::fs::File::create(temp).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; BLOCK];
    let mut done = 0u64;
    loop {
        let n = from.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        to.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        progress(done);
        // The set may be playing long files from the same disk: the copy
        // leaves it room between blocks (about 250 MB a second at most).
        std::thread::sleep(REST);
    }
    to.sync_all().map_err(|e| e.to_string())?;
    drop(to);
    let hash: Hash = hasher.finalize().into();
    if hash_file(temp).map_err(|e| e.to_string())? != hash {
        return Err("the copy differs from the file".into());
    }
    Ok(hash)
}

/// `set` naming each collected file where it is now.
pub fn apply(set: &SetFile, moved: &HashMap<PathBuf, PathBuf>) -> Result<SetFile, String> {
    let mut value = serde_json::to_value(set).map_err(|e| e.to_string())?;
    each(&mut value, &mut |s| {
        if let Some(to) = moved.get(Path::new(&*s)).and_then(|p| p.to_str()) {
            *s = to.to_string();
        }
    });
    serde_json::from_value(value).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrangement::Placed;
    use crate::clip::{AudioClip, Clip, DeviceInfo, Kit, Pad, Sound, Track};
    use crate::devices::Settings;
    use crate::set_file;
    use std::sync::Arc;

    fn audio(path: &Path) -> Clip {
        let mut clip = Clip::new("clip", 4.0, vec![]);
        clip.audio = Some(AudioClip {
            path: path.to_path_buf(),
            data: None,
            stream: None,
            warp: Vec::new(),
            start: 0.0,
            gain: 1.0,
            vinyl: false,
            pitch: 0.0,
            begin: None,
            once: false,
        });
        clip
    }

    fn device(settings: Settings) -> DeviceInfo {
        DeviceInfo {
            name: "Device".into(),
            kind: "Built-in".into(),
            on: true,
            plugin: None,
            builtin: Some(settings),
        }
    }

    /// One of every built-in device that names a file, each on `file`.
    fn devices_with(file: &dyn Fn(&str) -> PathBuf) -> Vec<DeviceInfo> {
        let mut out = Vec::new();
        for (_, settings) in crate::devices::catalog() {
            let mut value = serde_json::to_value(&settings).unwrap();
            let mut n = 0;
            fill(&mut value, &mut |v| {
                n += 1;
                *v = Value::String(
                    file(&format!("dev{}-{n}.wav", out.len()))
                        .to_string_lossy()
                        .into(),
                );
            });
            if n > 0 {
                out.push(device(serde_json::from_value(value).unwrap()));
            }
        }
        out
    }

    /// Calls `f` with every `path` in a saved device, set or not.
    fn fill(value: &mut Value, f: &mut dyn FnMut(&mut Value)) {
        match value {
            Value::Object(map) => {
                for (key, v) in map.iter_mut() {
                    if key == KEY && (v.is_null() || v.is_string()) {
                        f(v)
                    } else {
                        fill(v, f)
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|v| fill(v, f)),
            _ => {}
        }
    }

    /// A set that names files every way a set can.
    fn full_set(file: &dyn Fn(&str) -> PathBuf) -> SetFile {
        let mut a = Track::new("Audio", Sound::Audio, vec![Some(audio(&file("slot.wav")))]);
        a.arrangement = vec![Placed::new(0.0, 4.0, audio(&file("arranged.wav")))];
        a.takes = vec![crate::takes::Take::new(
            "Take 1",
            vec![Placed::new(0.0, 4.0, audio(&file("take.wav")))],
        )];
        let mut original = Track::new("Audio", Sound::Audio, vec![]);
        original.arrangement = vec![Placed::new(0.0, 4.0, audio(&file("frozen-source.wav")))];
        a.frozen = Some(Box::new(original));
        a.devices = devices_with(file);
        let mut drums = Track::new("Drums", Sound::Audio, vec![]);
        drums.kit = Some(Arc::new(Kit {
            pads: vec![Pad {
                note: 36,
                name: "Kick".into(),
                path: file("pad.wav"),
                gain: 1.0,
                pan: 0.0,
                transpose: 0.0,
                velocity: 0.0,
                choke: 0,
                start: 0.0,
                end: None,
                on: true,
                sample: None,
            }],
        }));
        SetFile::new(vec![a, drums], 120.0)
    }

    #[test]
    fn every_way_a_set_names_a_file_is_found() {
        let set = full_set(&|name| PathBuf::from("/samples").join(name));
        let found = files(&set).unwrap();
        for name in [
            "slot.wav",
            "arranged.wav",
            "take.wav",
            "frozen-source.wav",
            "pad.wav",
        ] {
            assert!(
                found.contains(&PathBuf::from("/samples").join(name)),
                "{name} missed"
            );
        }
        // The devices that name files (Simpler, the amp, the cabinet, …).
        assert!(found.len() > 5, "no device's file found: {found:?}");
        // And nothing else in the saved set looks like a file that wasn't
        // found: a device saving a file under another key would show here.
        let text = serde_json::to_string(&set).unwrap();
        let mentions = text.matches("/samples/").count();
        assert_eq!(mentions, found.len(), "a file is named under another key");
    }

    #[test]
    fn collecting_copies_once_checks_and_leaves_the_sources() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        let other = dir.path().join("other");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(outside.join("Kick.wav"), b"kick").unwrap();
        // The same audio under another name, and other audio under the
        // same name (only its case differs).
        std::fs::write(outside.join("Kick copy.wav"), b"kick").unwrap();
        std::fs::write(other.join("kick.wav"), b"another kick").unwrap();
        let folder = dir.path().join("Song");
        std::fs::create_dir_all(&folder).unwrap();
        let mut t = Track::new("Audio", Sound::Audio, vec![]);
        t.slots = vec![
            Some(audio(&outside.join("Kick.wav"))),
            Some(audio(&outside.join("Kick copy.wav"))),
            Some(audio(&other.join("kick.wav"))),
            Some(audio(&outside.join("Gone.wav"))),
        ];
        let set = SetFile::new(vec![t], 120.0);

        let p = plan(&set, &folder).unwrap();
        assert_eq!(p.copy.len(), 3);
        assert_eq!(p.missing, vec![outside.join("Gone.wav")]);
        assert_eq!(p.bytes, 4 + 4 + 12);
        let done = copy(&p, &folder, &|_| {}).unwrap();
        assert!(done.failed.is_empty(), "{:?}", done.failed);
        assert_eq!(done.moved.len(), 3);
        let media = folder.join(FOLDER);
        // The same audio once.
        assert_eq!(
            done.moved[&outside.join("Kick.wav")],
            done.moved[&outside.join("Kick copy.wav")]
        );
        // The other kick kept apart, under a name of its own.
        let second = &done.moved[&other.join("kick.wav")];
        assert_ne!(second, &done.moved[&outside.join("Kick.wav")]);
        assert_eq!(std::fs::read(second).unwrap(), b"another kick");
        assert_eq!(std::fs::read_dir(&media).unwrap().count(), 2);
        // The sources as they were.
        assert_eq!(std::fs::read(outside.join("Kick.wav")).unwrap(), b"kick");
        assert_eq!(
            std::fs::read(other.join("kick.wav")).unwrap(),
            b"another kick"
        );

        let collected = apply(&set, &done.moved).unwrap();
        let paths = files(&collected).unwrap();
        assert!(paths[..2].iter().all(|p| p.starts_with(&media)));
        // The missing file is still named where it was.
        assert!(paths.contains(&outside.join("Gone.wav")));
        // Collecting again copies nothing.
        let again = plan(&collected, &folder).unwrap();
        assert!(again.copy.is_empty());
        // And a set naming the sources again finds the copies by content.
        let redo = copy(&p, &folder, &|_| {}).unwrap();
        assert_eq!(redo.written, 0);
        assert_eq!(std::fs::read_dir(&media).unwrap().count(), 2);
        assert_eq!(
            done.text(&p.missing),
            "3 files in Media · 1 not found (Gone.wav)"
        );
        assert_eq!(
            Copied::default().text(&[PathBuf::from("a.wav"), PathBuf::from("b.wav")]),
            "2 not found (a.wav, …)"
        );
    }

    #[test]
    fn a_collected_set_opens_from_wherever_its_folder_goes() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        let folder = dir.path().join("Song");
        std::fs::create_dir_all(&folder).unwrap();
        let set = full_set(&|name| {
            let p = outside.join(name);
            std::fs::write(&p, name.as_bytes()).unwrap();
            p
        });
        let p = plan(&set, &folder).unwrap();
        let done = copy(&p, &folder, &|_| {}).unwrap();
        let collected = apply(&set, &done.moved).unwrap();
        let path = folder.join("Song.odset");
        set_file::write(&path, &collected).unwrap();
        // The file names nothing by where this folder is.
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains(dir.path().to_str().unwrap()), "{text}");
        assert!(text.contains("@set/Media/slot.wav"));
        assert!(text.contains("\"format\": 2"));

        let moved = dir.path().join("Elsewhere");
        std::fs::rename(&folder, &moved).unwrap();
        std::fs::remove_dir_all(&outside).unwrap();
        let back = set_file::read(&moved.join("Song.odset")).unwrap();
        let named = files(&back).unwrap();
        assert_eq!(named.len(), files(&set).unwrap().len());
        for f in named {
            assert!(f.starts_with(moved.join(FOLDER)), "{}", f.display());
            assert!(f.is_file(), "{} not there", f.display());
        }
    }

    #[test]
    fn a_set_never_collected_is_written_as_before() {
        let dir = tempfile::tempdir().unwrap();
        // Its samples sit beside it, as when a set is saved in a sample
        // folder: they keep their full paths, and the file stays format 1.
        let beside = dir.path().join("loop.wav");
        std::fs::write(&beside, b"loop").unwrap();
        let t = Track::new("Audio", Sound::Audio, vec![Some(audio(&beside))]);
        let set = SetFile::new(vec![t], 120.0);
        let path = dir.path().join("Song.odset");
        set_file::write(&path, &set).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"format\": 1"));
        assert!(!text.contains(MARK));
        assert_eq!(
            files(&set_file::read(&path).unwrap()).unwrap(),
            vec![beside]
        );
    }

    #[test]
    fn paths_from_another_system_are_never_taken_for_places_in_the_folder() {
        let folder = Path::new("/sets/Song");
        for foreign in [
            r"C:\Samples\Kick.wav",
            "/Users/someone/Samples/Kick.wav",
            "Kick.wav",
            "Media/Kick.wav",
            r"\\server\share\Kick.wav",
        ] {
            assert_eq!(unmarked(foreign, folder), None, "{foreign}");
            let t = Track::new("Audio", Sound::Audio, vec![Some(audio(Path::new(foreign)))]);
            let back = from_file(SetFile::new(vec![t], 120.0), folder).unwrap();
            assert_eq!(files(&back).unwrap(), vec![PathBuf::from(foreign)]);
        }
        // A marked place can't climb out of the folder or name a drive.
        for bad in [
            "@set/../secret.wav",
            "@set/Media/../../secret.wav",
            "@set//etc/passwd",
            r"@set/Media\..\x.wav",
            "@set/C:/x.wav",
        ] {
            assert_eq!(unmarked(bad, folder), None, "{bad}");
        }
        assert_eq!(
            unmarked("@set/Media/Kick.wav", folder),
            Some(PathBuf::from("/sets/Song/Media/Kick.wav"))
        );
    }

    #[test]
    fn names_are_safe_on_every_system() {
        assert_eq!(safe_name("Kick: 01?.wav"), "Kick_ 01_.wav");
        assert_eq!(safe_name("con.wav"), "_con.wav");
        assert_eq!(safe_name("COM1"), "_COM1");
        assert_eq!(safe_name("name. "), "name");
        assert_eq!(safe_name("Snare.wav"), "Snare.wav");
        let h = [0xabu8; 32];
        assert_eq!(hashed_name("Kick.wav", &h), "Kick-abababab.wav");
        assert_eq!(hashed_name("Kick", &h), "Kick-abababab");
    }

    #[test]
    fn sizes_read_as_people_say_them() {
        assert_eq!(size_text(312_000_000), "312 MB");
        assert_eq!(size_text(1_400_000_000), "1.4 GB");
        assert_eq!(size_text(2_500_000), "2.5 MB");
        assert_eq!(size_text(40_000), "40 KB");
        let p = Plan {
            copy: vec![(PathBuf::from("a"), 1)],
            missing: vec![],
            bytes: 312_000_000,
        };
        assert_eq!(p.text(), "1 file (312 MB)");
    }
}

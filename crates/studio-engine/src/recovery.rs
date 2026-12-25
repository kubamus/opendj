//! Recovery copies of open sets, for after a crash or a power cut.
//!
//! Each open set gets a folder under the root the app hands over:
//! `set.odset` (the set as [`set_file::write`] saves it), `origin` (the
//! file it was opened from, with that file's length and modified time)
//! and `lock`, which the running app holds with an operating-system file
//! lock. A folder whose lock is free was left by an app that is gone, and
//! [`left_behind`] lists it to be recovered or discarded.
//!
//! [`Writer`] keeps the copy up to date from a thread of its own: the app
//! hands it the newest set whenever something changed, and it writes at
//! most once per interval. Nothing here runs on the audio thread.

use crate::set_file::{self, SetFile};
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

const SET: &str = "set.odset";
const ORIGIN: &str = "origin";
const LOCK: &str = "lock";
/// Where discarded copies wait before they are deleted.
const DISCARDED: &str = "Discarded";
/// Written into a discarded copy: its age counts from this file's time.
const DISCARDED_AT: &str = "discarded";
/// A folder with no copy younger than this may be one a studio is just
/// starting in, between making it and locking it.
const STARTING: Duration = Duration::from_secs(60);
/// How long a discarded copy is kept.
pub const KEEP_DISCARDED: Duration = Duration::from_secs(7 * 24 * 3600);
/// While changes keep coming, the newest is written at most this often.
pub const INTERVAL: Duration = Duration::from_secs(5);

/// The file a set was opened from, as it was then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub path: PathBuf,
    len: u64,
    modified_ms: u128,
}

impl Origin {
    /// `path` as it is on disk now (zeros when it isn't there).
    pub fn of(path: &Path) -> Origin {
        let (len, modified_ms) = stamp(path);
        Origin {
            path: path.to_path_buf(),
            len,
            modified_ms,
        }
    }

    /// Whether the file was written (or removed) since.
    pub fn changed(&self) -> bool {
        stamp(&self.path) != (self.len, self.modified_ms)
    }

    fn text(&self) -> String {
        format!(
            "{}\n{}\n{}\n",
            self.len,
            self.modified_ms,
            self.path.display()
        )
    }

    fn parse(text: &str) -> Option<Origin> {
        let mut lines = text.splitn(3, '\n');
        let len = lines.next()?.parse().ok()?;
        let modified_ms = lines.next()?.parse().ok()?;
        let path = lines.next()?.trim_end_matches('\n');
        (!path.is_empty()).then(|| Origin {
            path: PathBuf::from(path),
            len,
            modified_ms,
        })
    }
}

fn stamp(path: &Path) -> (u64, u128) {
    let Ok(meta) = fs::metadata(path) else {
        return (0, 0);
    };
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis());
    (meta.len(), modified)
}

/// One open set's recovery folder, locked for as long as this lives.
#[derive(Debug)]
pub struct Recovery {
    folder: PathBuf,
    /// Held locked; dropping it frees the lock.
    _lock: File,
}

impl Recovery {
    /// A new, empty folder under `root` for a set opened from `origin`
    /// (none for a set that has no file yet).
    pub fn begin(root: &Path, origin: Option<&Path>) -> Result<Recovery, String> {
        fs::create_dir_all(root).map_err(|e| format!("can't make {}: {e}", root.display()))?;
        let base = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        for n in 0..1000u32 {
            let folder = root.join(format!("{base}-{}-{n}", std::process::id()));
            match fs::create_dir(&folder) {
                Ok(()) => {
                    let lock =
                        lock(&folder)?.ok_or_else(|| format!("{} is in use", folder.display()))?;
                    let recovery = Recovery {
                        folder,
                        _lock: lock,
                    };
                    recovery.set_origin(origin)?;
                    return Ok(recovery);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("can't make {}: {e}", folder.display())),
            }
        }
        Err(format!("no free folder in {}", root.display()))
    }

    /// Notes the file the set now belongs to (after Save As).
    pub fn set_origin(&self, origin: Option<&Path>) -> Result<(), String> {
        let text = origin.map(|p| Origin::of(p).text()).unwrap_or_default();
        let path = self.folder.join(ORIGIN);
        fs::write(&path, text).map_err(|e| format!("can't write {}: {e}", path.display()))
    }

    /// Writes the copy.
    pub fn write(&self, set: &SetFile) -> Result<(), String> {
        set_file::write(&self.folder.join(SET), set)
    }

    /// Whether a copy has been written.
    pub fn has_copy(&self) -> bool {
        self.folder.join(SET).exists()
    }

    /// Removes the copy but keeps the folder and its lock: the set was
    /// saved, and later changes will be written again.
    pub fn saved(&self, origin: Option<&Path>) -> Result<(), String> {
        let _ = fs::remove_file(self.folder.join(SET));
        self.set_origin(origin)
    }

    /// Where an unsaved set's own files (recordings) go meanwhile.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The set was saved or closed on purpose: the folder goes.
    pub fn finish(self) {
        let folder = self.folder.clone();
        // The copy goes first, while the lock is held: if the folder
        // can't be removed just now, what stays is no longer offered.
        let _ = fs::remove_file(folder.join(SET));
        drop(self);
        let _ = fs::remove_dir_all(folder);
    }
}

/// Takes the folder's lock, or `None` when a running app holds it.
fn lock(folder: &Path) -> Result<Option<File>, String> {
    let path = folder.join(LOCK);
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| format!("can't open {}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(format!("can't lock {}: {e}", path.display())),
    }
}

/// A copy left by an app that is no longer running. Holding it keeps
/// another window from offering the same one.
#[derive(Debug)]
pub struct Left {
    recovery: Recovery,
    /// The file the set was opened from, if it had one.
    pub origin: Option<Origin>,
    /// When the copy was last written.
    pub written: SystemTime,
}

impl Left {
    /// Names this copy among those under the root (its folder's name).
    pub fn id(&self) -> String {
        self.recovery
            .folder
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    }

    /// The set's name: its file's, or "Untitled".
    pub fn name(&self) -> String {
        self.origin
            .as_ref()
            .and_then(|o| o.path.file_stem())
            .map_or_else(
                || "Untitled".to_string(),
                |s| s.to_string_lossy().to_string(),
            )
    }

    /// Whether the original was written after the set was opened, so the
    /// copy may be older than what is on disk.
    pub fn original_changed(&self) -> bool {
        self.origin.as_ref().is_some_and(Origin::changed)
    }

    /// Reads the copy.
    pub fn read(&self) -> Result<SetFile, String> {
        set_file::read(&self.recovery.folder.join(SET))
    }

    /// Hands over the copy's folder, still locked, to go on as the
    /// recovered set's own.
    pub fn keep(self) -> Recovery {
        self.recovery
    }

    /// Moves the copy aside; [`empty_discarded`] deletes it later.
    pub fn discard(self, root: &Path) -> Result<(), String> {
        let aside = root.join(DISCARDED);
        fs::create_dir_all(&aside).map_err(|e| format!("can't make {}: {e}", aside.display()))?;
        let folder = self.recovery.folder.clone();
        let name = folder.file_name().unwrap_or_default().to_os_string();
        drop(self);
        let to = aside.join(name);
        fs::rename(&folder, &to).map_err(|e| format!("can't move {}: {e}", folder.display()))?;
        // The wait counts from now, not from when the copy was written.
        let _ = fs::write(to.join(DISCARDED_AT), "");
        Ok(())
    }
}

/// The copies under `root` that no running app holds, oldest first.
/// Folders without a copy (nothing was changed before the app went) are
/// removed on the way.
pub fn left_behind(root: &Path) -> Vec<Left> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut left = Vec::new();
    for entry in entries.flatten() {
        let folder = entry.path();
        if !folder.is_dir() || entry.file_name() == DISCARDED {
            continue;
        }
        let Ok(Some(file)) = lock(&folder) else {
            continue;
        };
        let written = fs::metadata(folder.join(SET)).and_then(|m| m.modified());
        let Ok(written) = written else {
            // Nothing was changed before that studio went. One made a
            // moment ago may be a studio that is just starting.
            let old = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age >= STARTING);
            drop(file);
            if old {
                let _ = fs::remove_dir_all(&folder);
            }
            continue;
        };
        let origin = fs::read_to_string(folder.join(ORIGIN))
            .ok()
            .and_then(|t| Origin::parse(&t));
        left.push(Left {
            recovery: Recovery {
                folder,
                _lock: file,
            },
            origin,
            written,
        });
    }
    left.sort_by_key(|l| l.written);
    left
}

/// Deletes discarded copies older than `keep`.
pub fn empty_discarded(root: &Path, keep: Duration) {
    let Ok(entries) = fs::read_dir(root.join(DISCARDED)) else {
        return;
    };
    for entry in entries.flatten() {
        let old = fs::metadata(entry.path().join(DISCARDED_AT))
            .or_else(|_| entry.metadata())
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= keep);
        if old {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

enum Job {
    Write(Box<SetFile>),
    Saved(Option<PathBuf>, String),
    Finish,
}

/// The set as one line of text, to tell whether it changed.
pub fn text(set: &SetFile) -> String {
    serde_json::to_string(set).unwrap_or_default()
}

/// Writes the newest set handed to it, at most once per interval, on a
/// thread of its own. It compares each set with what is saved or already
/// copied there too, so the app's own thread only hands sets over.
pub struct Writer {
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<Recovery>>,
}

impl Writer {
    /// `saved` is the set's [`text`] as its file has it (empty for a set
    /// that is all unsaved change).
    pub fn start(recovery: Recovery, interval: Duration, saved: String) -> Writer {
        let (jobs, rx) = mpsc::channel::<Job>();
        let thread = std::thread::Builder::new()
            .name("studio-recovery".into())
            .spawn(move || {
                let mut last: Option<Instant> = None;
                let mut waiting: Option<Box<SetFile>> = None;
                // What the file or the copy holds now.
                let mut held = saved;
                loop {
                    // With a set waiting, sleep only until it is due.
                    let due = last.map_or(Duration::ZERO, |l| interval.saturating_sub(l.elapsed()));
                    let job = if waiting.is_some() {
                        match rx.recv_timeout(due) {
                            Ok(job) => Some(job),
                            Err(RecvTimeoutError::Timeout) => None,
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    } else {
                        match rx.recv() {
                            Ok(job) => Some(job),
                            Err(_) => break,
                        }
                    };
                    match job {
                        Some(Job::Write(set)) => {
                            let now = text(&set);
                            if now != held {
                                held = now;
                                waiting = Some(set);
                            }
                        }
                        Some(Job::Finish) => {
                            waiting = None;
                            break;
                        }
                        Some(Job::Saved(origin, text)) => {
                            waiting = None;
                            held = text;
                            if let Err(e) = recovery.saved(origin.as_deref()) {
                                eprintln!("recovery: {e}");
                            }
                        }
                        None => {}
                    }
                    let due = last.is_none_or(|l| l.elapsed() >= interval);
                    if due {
                        if let Some(set) = waiting.take() {
                            if let Err(e) = recovery.write(&set) {
                                eprintln!("recovery: {e}");
                            }
                            last = Some(Instant::now());
                        }
                    }
                }
                // The app is going while a change waits: write it.
                if let Some(set) = waiting {
                    let _ = recovery.write(&set);
                }
                recovery
            })
            .ok();
        Writer {
            jobs: Some(jobs),
            thread,
        }
    }

    /// The set changed: this is its newest state.
    pub fn changed(&self, set: SetFile) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(Job::Write(Box::new(set)));
        }
    }

    /// The set was saved to `origin` as `text`: the copy goes until the
    /// next change.
    pub fn saved(&self, origin: Option<&Path>, text: String) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(Job::Saved(origin.map(Path::to_path_buf), text));
        }
    }

    /// Stops the thread (a waiting change is written first) and hands
    /// the folder back.
    pub fn stop(mut self) -> Option<Recovery> {
        self.jobs = None;
        self.thread.take().and_then(|t| t.join().ok())
    }

    /// The window closed on purpose (saved, or Don't Save): no copy stays.
    pub fn finish(self) {
        if let Some(jobs) = &self.jobs {
            // Nothing more is written: a waiting change would only be
            // deleted again.
            let _ = jobs.send(Job::Finish);
        }
        if let Some(recovery) = self.stop() {
            recovery.finish();
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "opendj-recovery-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn set(tempo: f64) -> SetFile {
        SetFile::new(Vec::new(), tempo)
    }

    #[test]
    fn a_held_lock_is_not_offered_and_a_free_one_is() {
        let root = root("lock");
        let original = root.join("Song.odset");
        set_file::write(&original, &set(120.0)).unwrap();
        let recovery = Recovery::begin(&root, Some(&original)).unwrap();
        recovery.write(&set(128.0)).unwrap();
        assert!(left_behind(&root).is_empty(), "a running app holds it");

        // The app dies without finishing: only the lock goes.
        drop(recovery);
        let left = left_behind(&root);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].name(), "Song");
        assert!(!left[0].original_changed());
        // While one window offers it, another doesn't.
        assert!(left_behind(&root).is_empty());

        let left = left.into_iter().next().unwrap();
        assert_eq!(left.read().unwrap().tempo, 128.0);
        let folder = left.keep();
        assert!(left_behind(&root).is_empty(), "the recovered set holds it");
        folder.finish();
        assert!(left_behind(&root).is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_with_no_copy_is_cleared_away_once_it_is_old() {
        let root = root("empty");
        let recovery = Recovery::begin(&root, None).unwrap();
        let folder = recovery.folder().to_path_buf();
        drop(recovery);
        // Just made: it may be a studio that is starting.
        assert!(left_behind(&root).is_empty());
        assert!(folder.exists());
        let then = SystemTime::now() - 2 * STARTING;
        File::open(&folder).unwrap().set_modified(then).unwrap();
        assert!(left_behind(&root).is_empty());
        assert!(!folder.exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_original_written_since_is_told() {
        let root = root("changed");
        let original = root.join("Song.odset");
        set_file::write(&original, &set(120.0)).unwrap();
        let recovery = Recovery::begin(&root, Some(&original)).unwrap();
        recovery.write(&set(128.0)).unwrap();
        drop(recovery);
        fs::write(&original, "something longer than before, written elsewhere").unwrap();
        let left = left_behind(&root);
        assert!(left[0].original_changed());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_untitled_set_has_no_origin() {
        let root = root("untitled");
        let recovery = Recovery::begin(&root, None).unwrap();
        recovery.write(&set(90.0)).unwrap();
        drop(recovery);
        let left = left_behind(&root);
        assert_eq!(left[0].name(), "Untitled");
        assert!(left[0].origin.is_none());
        assert!(!left[0].original_changed());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn discarded_copies_wait_then_go() {
        let root = root("discard");
        let recovery = Recovery::begin(&root, None).unwrap();
        recovery.write(&set(90.0)).unwrap();
        drop(recovery);
        let left = left_behind(&root).into_iter().next().unwrap();
        left.discard(&root).unwrap();
        assert!(left_behind(&root).is_empty());
        let aside = root.join(DISCARDED);
        assert_eq!(fs::read_dir(&aside).unwrap().count(), 1);
        empty_discarded(&root, KEEP_DISCARDED);
        assert_eq!(fs::read_dir(&aside).unwrap().count(), 1, "kept for now");
        empty_discarded(&root, Duration::ZERO);
        assert_eq!(fs::read_dir(&aside).unwrap().count(), 0);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn saving_removes_the_copy_until_the_next_change() {
        let root = root("saved");
        let original = root.join("Song.odset");
        let recovery = Recovery::begin(&root, None).unwrap();
        recovery.write(&set(90.0)).unwrap();
        set_file::write(&original, &set(90.0)).unwrap();
        recovery.saved(Some(&original)).unwrap();
        assert!(!recovery.has_copy());
        recovery.write(&set(91.0)).unwrap();
        drop(recovery);
        let left = left_behind(&root);
        assert_eq!(left[0].origin.as_ref().unwrap().path, original);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn the_writer_keeps_the_newest_and_limits_its_writes() {
        let root = root("writer");
        let recovery = Recovery::begin(&root, None).unwrap();
        let copy = recovery.folder().join(SET);
        let writer = Writer::start(recovery, Duration::from_millis(300), text(&set(99.0)));
        // The set as saved is no change.
        writer.changed(set(99.0));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!copy.exists());
        writer.changed(set(100.0));
        // The first change is written at once.
        let start = Instant::now();
        while !copy.exists() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(set_file::read(&copy).unwrap().tempo, 100.0);
        // A burst inside the interval: nothing is written until it is due.
        for tempo in [101.0, 102.0, 103.0] {
            writer.changed(set(tempo));
        }
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(set_file::read(&copy).unwrap().tempo, 100.0);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(set_file::read(&copy).unwrap().tempo, 103.0);
        // A change still waiting when the app goes is written on the way.
        writer.changed(set(104.0));
        let recovery = writer.stop().unwrap();
        assert_eq!(set_file::read(&copy).unwrap().tempo, 104.0);
        // Saved: the copy goes, and the same set again writes nothing.
        let writer = Writer::start(recovery, Duration::from_millis(10), String::new());
        writer.saved(None, text(&set(104.0)));
        writer.changed(set(104.0));
        std::thread::sleep(Duration::from_millis(100));
        assert!(!copy.exists());
        // Finishing drops a change that still waits.
        writer.changed(set(105.0));
        writer.changed(set(106.0));
        writer.finish();
        assert!(!copy.exists());
        let _ = fs::remove_dir_all(root);
    }
}

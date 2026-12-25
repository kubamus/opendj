//! File › Collect All and Save: the plan and the copy run on their own
//! threads with the status line following along (see
//! `opendj_studio_engine::collect` for what is copied and how). The
//! window's thread then saves the set as it is by then, naming the
//! copies, and opens it again.

use opendj_studio_engine::collect::{self, Copied, Plan};
use opendj_studio_engine::set_file::SetFile;
use std::path::PathBuf;
use std::sync::Mutex;

/// What a pick of the menu item found, until the window's thread asks
/// about it: the plan, and the set file it is for.
static PLANNED: Mutex<Option<Result<(Plan, PathBuf), String>>> = Mutex::new(None);
/// A copy that finished, until the window's thread takes it: what was
/// copied, the files that weren't found, and the set file it was for.
static DONE: Mutex<Option<Finished>> = Mutex::new(None);
static BUSY: Mutex<bool> = Mutex::new(false);

pub type Finished = Result<(Copied, Vec<PathBuf>, PathBuf), String>;

/// Whether a plan or a copy is running, or a finished copy waits to be
/// saved.
pub fn busy() -> bool {
    BUSY.lock().map(|b| *b).unwrap_or(false)
}

fn set_busy(on: bool) {
    if let Ok(mut b) = BUSY.lock() {
        *b = on;
    }
}

/// Finds what collecting `set` (saved at `path`) would copy, on a thread
/// (a sleeping disk may take a while to say how big a file is), then
/// calls `done` there; [`planned`] has the outcome.
pub fn plan(set: SetFile, path: PathBuf, done: impl FnOnce() + Send + 'static) {
    set_busy(true);
    std::thread::spawn(move || {
        let result = collect::plan(&set, &collect::folder_of(&path)).map(|p| (p, path));
        if let Ok(mut p) = PLANNED.lock() {
            *p = Some(result);
        }
        set_busy(false);
        done();
    });
}

/// The plan that was just made.
pub fn planned() -> Option<Result<(Plan, PathBuf), String>> {
    PLANNED.lock().ok().and_then(|mut p| p.take())
}

/// Copies `plan`'s files into the Media folder beside `path` on a
/// thread, then calls `done` there; [`take`] has the outcome. [`busy`]
/// stays on until the window's thread calls [`finish`].
pub fn start(plan: Plan, path: PathBuf, done: impl FnOnce() + Send + 'static) {
    set_busy(true);
    std::thread::spawn(move || {
        let total = plan.bytes.max(1);
        let last = std::cell::Cell::new(u64::MAX);
        let result = collect::copy(&plan, &collect::folder_of(&path), &|read| {
            let percent = read * 100 / total;
            if last.replace(percent) != percent {
                crate::export::say(format!("Collecting files: {percent}%"));
            }
        });
        crate::export::say(String::new());
        if let Ok(mut d) = DONE.lock() {
            *d = Some(result.map(|c| (c, plan.missing, path)));
        }
        done();
    });
}

/// The copy that just finished.
pub fn take() -> Option<Finished> {
    DONE.lock().ok().and_then(|mut d| d.take())
}

/// Puts a finished copy back, to save it once a recording, freeze or
/// export is through.
pub fn put_back(done: Finished) {
    if let Ok(mut d) = DONE.lock() {
        *d = Some(done);
    }
}

/// The copy was saved, or given up on.
pub fn finish() {
    set_busy(false);
}

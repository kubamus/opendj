//! Plugin windows for helpers that run inside openDJ (see
//! [`crate::client::IN_PROCESS`]). There is no helper window to open them
//! in, so a plugin whose window openDJ asks for is queued here instead, and
//! the app shows it in its own UI (on iOS, the Audio Unit's view controller
//! in a sheet; see `au::request_view`). Closing either side closes both.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::effects::MainThread;
use crate::shm;

/// A plugin window openDJ asked for.
pub struct Request {
    /// The plugin's own handle (an Audio Unit's `AudioUnit`).
    unit: usize,
    title: String,
    /// openDJ took the window back (its control was switched off, or the
    /// plugin was unloaded): the app closes it.
    taken_back: AtomicBool,
    /// The DJ closed it in the app.
    dismissed: AtomicBool,
}

impl Request {
    /// The plugin's own handle, for the app to show its view.
    pub fn unit(&self) -> *mut std::ffi::c_void {
        self.unit as *mut std::ffi::c_void
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// Whether the app should close the window now.
    pub fn taken_back(&self) -> bool {
        self.taken_back.load(Ordering::Acquire)
    }

    /// The app closed the window (the DJ swiped it away).
    pub fn dismissed(&self) {
        self.dismissed.store(true, Ordering::Release);
    }

    pub(crate) fn close(&self) {
        self.taken_back.store(true, Ordering::Release);
    }
}

static PENDING: Mutex<Vec<Arc<Request>>> = Mutex::new(Vec::new());

/// The windows asked for since the last call, for the app's UI thread.
pub fn take() -> Vec<Arc<Request>> {
    PENDING
        .lock()
        .map(|mut p| std::mem::take(&mut *p))
        .unwrap_or_default()
}

/// Keeps `view` in step with openDJ's ask for the plugin's window (see
/// `shm::Header::editor`), as the helper's window does for a helper
/// process. On the helper's main thread.
pub(crate) fn follow(
    view: &mut Option<Arc<Request>>,
    m: &mut dyn MainThread,
    h: &shm::Header,
    title: &str,
) {
    let asked = h.editor.load(Ordering::Acquire) == 1;
    match view {
        None if asked => match m.native_unit() {
            Some(unit) => {
                let r = Arc::new(Request {
                    unit,
                    title: title.to_string(),
                    taken_back: AtomicBool::new(false),
                    dismissed: AtomicBool::new(false),
                });
                if let Ok(mut p) = PENDING.lock() {
                    p.push(r.clone());
                }
                *view = Some(r);
                h.editor_shown.store(1, Ordering::Release);
            }
            None => {
                // No window of its own: let go of the ask, as a helper does.
                h.editor_shown.store(2, Ordering::Release);
                h.editor.store(0, Ordering::Release);
            }
        },
        Some(r) if !asked => {
            r.close();
            *view = None;
            h.editor_shown.store(0, Ordering::Release);
        }
        Some(r) if r.dismissed.load(Ordering::Acquire) => {
            *view = None;
            h.editor_shown.store(0, Ordering::Release);
            h.editor.store(0, Ordering::Release);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Unit;
    impl MainThread for Unit {
        fn idle(&mut self) {}
        fn native_unit(&self) -> Option<usize> {
            Some(42)
        }
    }

    #[test]
    fn asking_queues_the_window_and_closing_lets_go() {
        let dir = std::env::temp_dir().join(format!("views-{}", std::process::id()));
        let shm = shm::Shm::create(&dir, 64, 48_000).unwrap();
        let h = shm.header();
        let mut view = None;
        let mut m = Unit;
        follow(&mut view, &mut m, h, "Synth");
        assert!(view.is_none(), "nothing asked yet");
        h.editor.store(1, Ordering::Release);
        follow(&mut view, &mut m, h, "Synth");
        let r = view.clone().expect("a window");
        assert_eq!(r.unit() as usize, 42);
        assert!(take().iter().any(|p| Arc::ptr_eq(p, &r)));
        assert_eq!(h.editor_shown.load(Ordering::Acquire), 1);
        // The DJ swipes it away: openDJ's ask is let go.
        r.dismissed();
        follow(&mut view, &mut m, h, "Synth");
        assert!(view.is_none());
        assert_eq!(h.editor.load(Ordering::Acquire), 0);
        // Asked again, then taken back by openDJ: the app is told.
        h.editor.store(1, Ordering::Release);
        follow(&mut view, &mut m, h, "Synth");
        let r = view.clone().unwrap();
        h.editor.store(0, Ordering::Release);
        follow(&mut view, &mut m, h, "Synth");
        assert!(r.taken_back() && view.is_none());
        let _ = std::fs::remove_file(&dir);
    }

    #[test]
    fn a_plugin_without_a_window_says_so() {
        struct None_;
        impl MainThread for None_ {
            fn idle(&mut self) {}
        }
        let dir = std::env::temp_dir().join(format!("views-none-{}", std::process::id()));
        let shm = shm::Shm::create(&dir, 64, 48_000).unwrap();
        let h = shm.header();
        h.editor.store(1, Ordering::Release);
        let mut view = None;
        follow(&mut view, &mut None_, h, "Gain");
        assert!(view.is_none());
        assert_eq!(h.editor.load(Ordering::Acquire), 0);
        assert_eq!(h.editor_shown.load(Ordering::Acquire), 2);
        let _ = std::fs::remove_file(&dir);
    }
}

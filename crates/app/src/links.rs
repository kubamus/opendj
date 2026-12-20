//! `opendj://` links (add-skin-gallery 2.2): opendj.app's Get in openDJ
//! button opens `opendj://skin/<slug>`, which `gallery::open_link` handles.
//!
//! How a link arrives:
//! - macOS: an Apple event to the running app (or the one it starts);
//!   Info.plist's CFBundleURLTypes names the scheme (bundle-macos.sh).
//! - Windows: `openDJ.exe <link>`, registered by the setup (opendj.iss).
//!   The link is written to the inbox, then the single-instance check
//!   brings a running openDJ forward and this one ends.
//! - Linux: `opendj <link>` from the .desktop file's `x-scheme-handler`.
//!   With openDJ running (its pid file names a live openDJ), the link is
//!   written to the inbox and this one ends.
//!
//! The inbox is `<config>/Skins/.links`, one link a line; the running app
//! reads it at start and every second (one file check).

use std::path::PathBuf;

use slint::ComponentHandle;

use crate::AppWindow;

fn inbox() -> Option<PathBuf> {
    crate::skins::dir().map(|d| d.join(".links"))
}

/// The `opendj://` links among the arguments.
fn links_in_args() -> Vec<String> {
    std::env::args()
        .skip(1)
        .filter(|a| a.starts_with("opendj://"))
        .collect()
}

/// Leaves a link for the running openDJ (or this one, once started).
fn post(link: &str) {
    let Some(path) = inbox() else { return };
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
    use std::io::Write as _;
    let done = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut f| writeln!(f, "{}", link.trim()));
    if let Err(e) = done {
        eprintln!("links: can't leave {link} for openDJ: {e}");
    }
}

/// First thing at start: the links in the arguments go to the inbox.
/// False when openDJ already runs (Linux), so this one should end.
pub fn early() -> bool {
    let links = links_in_args();
    for l in &links {
        post(l);
    }
    #[cfg(target_os = "linux")]
    {
        if !links.is_empty() && running::other() {
            return false;
        }
        running::mark();
    }
    true
}

/// The links waiting in the inbox, which is emptied.
fn take() -> Vec<String> {
    let Some(path) = inbox() else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let _ = std::fs::remove_file(&path);
    let mut out: Vec<String> = Vec::new();
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !out.iter().any(|o| o == l) {
            out.push(l.to_string());
        }
    }
    out
}

fn open_waiting(app: &AppWindow) {
    for link in take() {
        crate::gallery::open_link(app, &link);
    }
}

/// With the window up: opens what's waiting, watches the inbox, and on
/// macOS takes links from Apple events.
pub fn install(app: &AppWindow) {
    open_waiting(app);
    let weak = app.as_weak();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(1),
        move || {
            let waiting = inbox().is_some_and(|p| p.exists());
            if let (true, Some(app)) = (waiting, weak.upgrade()) {
                open_waiting(&app);
            }
        },
    );
    std::mem::forget(timer);
    #[cfg(target_os = "macos")]
    {
        let weak = app.as_weak();
        mac::install(move |link| {
            if let Some(app) = weak.upgrade() {
                crate::gallery::open_link(&app, &link);
            }
        });
    }
}

/// Linux: whether another openDJ runs, by its pid file.
#[cfg(target_os = "linux")]
mod running {
    use std::path::PathBuf;

    fn file() -> Option<PathBuf> {
        crate::settings::config_dir().map(|d| d.join("opendj.pid"))
    }

    /// Another live process of this program wrote the pid file.
    pub fn other() -> bool {
        let Some(pid) = file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|t| t.trim().parse::<u32>().ok())
        else {
            return false;
        };
        if pid == std::process::id() {
            return false;
        }
        let exe = |p: &str| std::fs::read_link(format!("/proc/{p}/exe")).ok();
        let theirs = exe(&pid.to_string());
        theirs.is_some() && theirs == exe("self")
    }

    /// Notes this process as the running openDJ.
    pub fn mark() {
        if let Some(f) = file() {
            let _ = std::fs::create_dir_all(f.parent().unwrap_or(&f));
            let _ = std::fs::write(f, std::process::id().to_string());
        }
    }
}

/// macOS: `opendj://` links come as kAEGetURL Apple events.
#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
    use objc2_foundation::{NSObject, NSString};

    /// 'GURL': kInternetEventClass and kAEGetURL.
    const GET_URL: u32 = u32::from_be_bytes(*b"GURL");
    /// '----': keyDirectObject, the link.
    const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

    thread_local! {
        static OPEN: RefCell<Option<Box<dyn Fn(String)>>> = RefCell::new(None);
        static TARGET: RefCell<Option<Retained<LinkTarget>>> = const { RefCell::new(None) };
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and this class
        // doesn't implement Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "OpenDJLinkTarget"]
        struct LinkTarget;

        impl LinkTarget {
            #[unsafe(method(handleGetURLEvent:withReplyEvent:))]
            fn handle_get_url(&self, event: &AnyObject, _reply: Option<&AnyObject>) {
                // SAFETY: `event` is the NSAppleEventDescriptor the event
                // manager passes; both methods exist on it and return an
                // object or nil.
                let link: Option<Retained<NSString>> = unsafe {
                    let param: Option<Retained<AnyObject>> =
                        msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT];
                    match param {
                        Some(p) => msg_send![&*p, stringValue],
                        None => None,
                    }
                };
                if let Some(link) = link {
                    let link = link.to_string();
                    OPEN.with_borrow(|o| {
                        if let Some(open) = o.as_ref() {
                            open(link);
                        }
                    });
                }
            }
        }
    );

    pub fn install(open: impl Fn(String) + 'static) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Some(class) = AnyClass::get(c"NSAppleEventManager") else {
            return;
        };
        OPEN.with_borrow_mut(|o| *o = Some(Box::new(open)));
        // SAFETY: a plain NSObject subclass, made on the main thread.
        let target: Retained<LinkTarget> = unsafe { msg_send![LinkTarget::alloc(mtm), init] };
        // SAFETY: the selector is one LinkTarget implements, with the
        // arguments the Apple event manager passes; the target is kept
        // alive in TARGET for the life of the app. AEEventClass and
        // AEEventID are 32-bit codes.
        unsafe {
            let manager: Retained<AnyObject> = msg_send![class, sharedAppleEventManager];
            let _: () = msg_send![
                &*manager,
                setEventHandler: &*target,
                andSelector: sel!(handleGetURLEvent:withReplyEvent:),
                forEventClass: GET_URL,
                andEventID: GET_URL
            ];
        }
        TARGET.with_borrow_mut(|t| *t = Some(target));
    }
}

//! App Sandbox file access for openDJ Lite on macOS: the system's open
//! panel, and security-scoped bookmarks so a folder the DJ picked once (the
//! music folder on an SD card, say) stays readable after a restart without
//! asking again. Elsewhere, and in the full app, nothing here does anything.
//!
//! Settings, the library, the analysis cache and recordings need no code:
//! under the sandbox the home folder is the app's container, so
//! `~/Library/Application Support` and `~/Library/Caches` land there, and
//! the container's `Music` is the real `~/Music` with the music-folder
//! entitlement.

use std::path::PathBuf;

/// Whether the open panel here replaces the file dialog.
pub const PANEL: bool = cfg!(all(target_os = "macos", feature = "lite"));

/// Opens every saved bookmark for the rest of the run, so the folders
/// picked in earlier runs can be read. Call once at start, before the
/// library is scanned.
pub fn open_saved() {
    #[cfg(all(target_os = "macos", feature = "lite"))]
    for (path, saved) in crate::settings::bookmarks() {
        match mac::open_bookmark(&saved) {
            Some((now, fresh)) => {
                let now = now.to_string_lossy();
                if now != path {
                    eprintln!("sandbox: {path} is now {now}");
                }
                if let Some(fresh) = fresh {
                    crate::settings::set_bookmark(&now, Some(&fresh));
                }
            }
            None => eprintln!("sandbox: can't open {path} again; pick it again in Settings"),
        }
    }
}

/// Keeps a file dragged in from Finder readable after a restart. The drop
/// opens it only until openDJ Lite quits, so its bookmark is saved now,
/// while it can still be made, and [`open_saved`] opens it on later runs.
/// Nothing to do for a file in a folder already kept (a music folder
/// picked in the open panel).
pub fn keep(path: &std::path::Path) {
    #[cfg(all(target_os = "macos", feature = "lite"))]
    {
        let kept = crate::settings::bookmarks();
        if covered(path, kept.iter().map(|(p, _)| std::path::Path::new(p))) {
            return;
        }
        match mac::file_bookmark(path) {
            Some(b) => crate::settings::set_bookmark(&path.to_string_lossy(), Some(&b)),
            None => eprintln!("sandbox: no bookmark for {}", path.display()),
        }
    }
    #[cfg(not(all(target_os = "macos", feature = "lite")))]
    let _ = path;
}

/// Whether `path` is one of `kept` or inside one of them.
#[cfg_attr(not(all(target_os = "macos", feature = "lite")), allow(dead_code))]
fn covered<'a>(
    path: &std::path::Path,
    mut kept: impl Iterator<Item = &'a std::path::Path>,
) -> bool {
    kept.any(|k| path.starts_with(k))
}

/// Shows the open panel on the main thread and hands the picked path to
/// `picked` on a background thread, saving its bookmark first.
pub fn open_panel(prompt: &str, folder: bool, picked: impl FnOnce(PathBuf) + Send + 'static) {
    #[cfg(all(target_os = "macos", feature = "lite"))]
    {
        let prompt = prompt.to_string();
        let _ = slint::invoke_from_event_loop(move || {
            let Some((path, bookmark)) = mac::open_panel(&prompt, folder) else {
                return;
            };
            match bookmark {
                Some(b) => crate::settings::set_bookmark(&path.to_string_lossy(), Some(&b)),
                None => eprintln!("sandbox: no bookmark for {}", path.display()),
            }
            std::thread::spawn(move || picked(path));
        });
    }
    #[cfg(not(all(target_os = "macos", feature = "lite")))]
    let _ = (prompt, folder, picked);
}

/// Opens a web page in the browser: in openDJ Lite on macOS through
/// NSWorkspace, since the sandboxed app starts no other programs.
pub fn open_url(url: &str) -> bool {
    #[cfg(all(target_os = "macos", feature = "lite"))]
    return mac::open_url(url);
    #[cfg(not(all(target_os = "macos", feature = "lite")))]
    crate::spotify::open_in_browser(url)
}

#[cfg(test)]
mod tests {
    use super::covered;
    use std::path::Path;

    #[test]
    fn a_file_in_a_kept_folder_needs_no_bookmark_of_its_own() {
        let kept = [Path::new("/Volumes/Music/Collection")];
        let inside = Path::new("/Volumes/Music/Collection/Library/Maya.flac");
        assert!(covered(inside, kept.into_iter()));
        let outside = Path::new("/Volumes/Music/Inbox/Maya.flac");
        assert!(!covered(outside, kept.into_iter()));
        // Not fooled by a shared prefix of the name.
        let sibling = Path::new("/Volumes/Music/Collection 2/Maya.flac");
        assert!(!covered(sibling, kept.into_iter()));
    }
}

#[cfg(all(target_os = "macos", feature = "lite"))]
mod mac {
    use std::path::PathBuf;

    use base64::Engine as _;
    use objc2::rc::Retained;
    use objc2::runtime::Bool;
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSOpenPanel;
    use objc2_foundation::{
        NSData, NSString, NSURLBookmarkCreationOptions, NSURLBookmarkResolutionOptions, NSURL,
    };

    /// `NSModalResponseOK`: the panel's Open button.
    const OK: isize = 1;

    /// Opens `url` with the system's handler for it (the browser).
    #[allow(unused_unsafe)]
    pub fn open_url(url: &str) -> bool {
        let Some(url) = (unsafe { NSURL::URLWithString(&NSString::from_str(url)) }) else {
            return false;
        };
        unsafe { objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&url) }
    }

    /// Shows the open panel for a folder or a file. Returns the path picked
    /// and its bookmark, or `None` if it was cancelled. Main thread only.
    pub fn open_panel(prompt: &str, folder: bool) -> Option<(PathBuf, Option<String>)> {
        let mtm = MainThreadMarker::new()?;
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseDirectories(folder);
        panel.setCanChooseFiles(!folder);
        panel.setAllowsMultipleSelection(false);
        panel.setCanCreateDirectories(true);
        panel.setMessage(Some(&NSString::from_str(prompt)));
        if panel.runModal() != OK {
            return None;
        }
        let url = panel.URL()?;
        let path = PathBuf::from(url.path()?.to_string());
        Some((path, bookmark(&url)))
    }

    /// A security-scoped bookmark of the file at `path`, which the app can
    /// read now (dropped from Finder this run).
    #[allow(unused_unsafe)]
    pub fn file_bookmark(path: &std::path::Path) -> Option<String> {
        // SAFETY: a plain constructor on a valid string.
        let url = unsafe { NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy())) };
        bookmark(&url)
    }

    /// A security-scoped bookmark of `url`, as base64 for settings.json.
    fn bookmark(url: &NSURL) -> Option<String> {
        let data = url
            .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
                NSURLBookmarkCreationOptions::WithSecurityScope,
                None,
                None,
            )
            .ok()?;
        Some(base64::engine::general_purpose::STANDARD.encode(data.to_vec()))
    }

    /// Opens a saved bookmark until the app quits. Returns the path now (the
    /// folder may have moved) and a fresh bookmark when the saved one is
    /// stale.
    pub fn open_bookmark(saved: &str) -> Option<(PathBuf, Option<String>)> {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(saved)
            .ok()?;
        let data = NSData::with_bytes(&bytes);
        let mut stale = Bool::NO;
        // SAFETY: `data` and `stale` outlive the call.
        let url: Retained<NSURL> = unsafe {
            NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
                &data,
                NSURLBookmarkResolutionOptions::WithSecurityScope,
                None,
                &mut stale,
            )
        }
        .ok()?;
        // SAFETY: a plain call on a resolved URL; access lasts until exit.
        if !unsafe { url.startAccessingSecurityScopedResource() } {
            return None;
        }
        let path = PathBuf::from(url.path()?.to_string());
        let fresh = if stale.as_bool() {
            bookmark(&url)
        } else {
            None
        };
        Some((path, fresh))
    }
}

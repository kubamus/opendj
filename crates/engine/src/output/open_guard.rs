//! A driver that takes openDJ down as it opens doesn't do so on every start.
//!
//! An ASIO driver runs inside openDJ's own process: one that crashes as its
//! stream opens, or in its first callbacks, ends openDJ without a word. The
//! device stays saved in the settings, so the next start opens it again and
//! crashes again, until the settings file is deleted by hand.
//!
//! So, while openDJ opens an ASIO device and for its first seconds of
//! playing, a small file in the settings folder names it ([`arm`]). Once it
//! has played that long, or openDJ quits on its own, the file goes
//! ([`disarm`]). A start that finds the file still there knows the last run
//! ended while opening those devices, and starts without them
//! ([`recover`]): the master on the system's default output, the other
//! outputs and inputs on them left out.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use super::{AudioSetup, Role};

/// How long a device opened plays before it counts as safe.
pub(crate) const HOLD: Duration = Duration::from_secs(5);

/// The file, once the app has said where it goes (see [`set_guard_file`]).
fn file() -> Option<&'static Path> {
    FILE.get().map(PathBuf::as_path)
}

static FILE: OnceLock<PathBuf> = OnceLock::new();

/// The devices named in the file now.
fn armed() -> std::sync::MutexGuard<'static, Vec<String>> {
    static ARMED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    ARMED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where the file goes: in the settings folder. Call it once, before the
/// engine starts; without it nothing is guarded.
pub fn set_guard_file(path: PathBuf) {
    let _ = FILE.set(path);
}

/// Names `devices` in the file, with those already there, before they
/// open.
pub(crate) fn arm<'a>(devices: impl IntoIterator<Item = &'a str>) {
    let Some(path) = file() else {
        return;
    };
    let mut armed = armed();
    let before = armed.len();
    for d in devices {
        if !d.is_empty() && !armed.iter().any(|a| a == d) {
            armed.push(d.to_string());
        }
    }
    if armed.len() != before {
        write(path, &armed);
    }
}

/// The devices opened have played long enough, or openDJ is quitting:
/// the file goes.
pub(crate) fn disarm() {
    let Some(path) = file() else {
        return;
    };
    let mut armed = armed();
    if !armed.is_empty() {
        armed.clear();
        let _ = std::fs::remove_file(path);
    }
}

/// Whether devices are named in the file now.
pub(crate) fn is_armed() -> bool {
    !armed().is_empty()
}

fn write(path: &Path, devices: &[String]) {
    if let Err(e) = std::fs::write(path, devices.join("\n")) {
        eprintln!("audio output: can't write {}: {e}", path.display());
    }
}

/// The devices the last run was opening when it ended, if it ended so;
/// the file goes either way. Call it before the engine starts, after
/// [`set_guard_file`].
pub fn crashed_opening() -> Vec<String> {
    let Some(path) = file() else {
        return Vec::new();
    };
    read_and_remove(path)
}

fn read_and_remove(path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let _ = std::fs::remove_file(path);
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// `setup` without `devices`: a master on one of them plays on the
/// system's default output's first pair instead, and the other outputs
/// and inputs on them are left out. Whether anything changed.
pub fn recover(setup: &mut AudioSetup, devices: &[String]) -> bool {
    let on = |d: &str| devices.iter().any(|x| x == d);
    let before = (setup.routes.len(), setup.inputs.len());
    let mut moved = false;
    setup.routes.retain_mut(|r| {
        if !on(&r.device) {
            return true;
        }
        if r.role == Role::Master {
            r.device.clear();
            r.pair = 0;
            moved = true;
            return true;
        }
        false
    });
    setup.inputs.retain(|r| !on(&r.device));
    moved || before != (setup.routes.len(), setup.inputs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::{InputRole, InputRoute, Route};

    fn route(role: Role, device: &str, pair: u16) -> Route {
        Route {
            role,
            device: device.into(),
            pair,
        }
    }

    const S4: &str = "ASIO: Traktor Kontrol S4 MK3 ASIO";
    const FOCUSRITE: &str = "ASIO: Focusrite USB ASIO";

    #[test]
    fn the_master_moves_to_the_default_and_the_rest_on_the_driver_goes() {
        let mut setup = AudioSetup {
            routes: vec![
                route(Role::Master, S4, 0),
                route(Role::Headphones, S4, 1),
                route(Role::Booth, FOCUSRITE, 0),
            ],
            inputs: vec![InputRoute {
                role: InputRole::Microphone,
                device: S4.into(),
                channel: 0,
                mono: true,
            }],
            ..AudioSetup::default()
        };
        assert!(recover(&mut setup, &[S4.to_string()]));
        assert_eq!(
            setup.routes,
            vec![route(Role::Master, "", 0), route(Role::Booth, FOCUSRITE, 0)]
        );
        assert!(setup.inputs.is_empty());
    }

    #[test]
    fn a_setup_without_the_devices_stays_as_it_is() {
        let mut setup = AudioSetup {
            routes: vec![route(Role::Master, "", 0), route(Role::Headphones, S4, 1)],
            ..AudioSetup::default()
        };
        let before = setup.clone();
        assert!(!recover(&mut setup, &[FOCUSRITE.to_string()]));
        assert_eq!(setup, before);
    }

    #[test]
    fn the_file_names_the_devices_once_and_goes_when_read() {
        let dir = std::env::temp_dir().join(format!("opendj-open-guard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("audio-opening");
        write(&path, &[S4.to_string(), FOCUSRITE.to_string()]);
        assert_eq!(read_and_remove(&path), [S4, FOCUSRITE]);
        assert!(!path.exists());
        // A clean last run left no file: nothing to leave out.
        assert!(read_and_remove(&path).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

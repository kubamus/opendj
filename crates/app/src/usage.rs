//! Weekly usage stats: anonymous totals that say which layouts, controllers
//! and features are used, how much, and how stable the audio is, so work
//! goes where it matters.
//!
//! On by default; Settings › Privacy turns it off, and so do
//! `DO_NOT_TRACK=1`, `OPENDJ_NO_STATS=1` and a build without the
//! `usage-stats` feature. Counters live in memory and in `usage.json`
//! beside the settings. At most once a week, at start or later when no
//! deck plays, one HTTPS request sends the week's totals to opendj.app and
//! the counters start again. Only counts, buckets and names from fixed
//! lists are sent: no track, path, search, device name, install ID or
//! machine ID. [`payload`] is the exact text, shown by "See what's sent".
//!
//! Nothing here runs on the audio thread: [`Sample`] is read from the
//! controls once a minute on the UI thread.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::diagnostics::VERSION;
use crate::settings;

/// The setting the Settings switch turns; on when missing.
pub const KEY: &str = "usage_stats";

/// Where the totals go. website/functions/api/usage.js answers it.
const ENDPOINT: &str = "https://opendj.app/api/usage";

/// The payload's shape, so the endpoint can turn away old or new ones.
const SCHEMA: u32 = 1;

const WEEK: u64 = 7 * 24 * 3600;

/// How often [`Sample`] is taken, and so how many seconds each sample of a
/// playing deck counts for.
pub const SAMPLE_EVERY: Duration = Duration::from_secs(60);

/// A set at least this long counts as a long set.
const LONG_SET: u64 = 30 * 60;

/// Features counted when seen in use; the endpoint takes no others.
pub const FEATURES: [&str; 8] = [
    "automix",
    "sync",
    "loops",
    "slip",
    "slicer",
    "sampler",
    "recording",
    "external_mixer",
];

/// The layouts, by their names in Settings › Appearance.
pub const LAYOUTS: [&str; 7] = [
    "Player",
    "2-Deck",
    "4-Deck",
    "Prep",
    "2-Deck Basic",
    "4-Deck Compact",
    "4-Deck Grid",
];

/// A controller running a mapping that isn't one of openDJ's own.
const OTHER_CONTROLLER: &str = "other";

/// The most controller names one payload carries.
const MAX_CONTROLLERS: usize = 8;

/// What the controls say right now, read once a minute.
#[derive(Debug, Default, Clone)]
pub struct Sample {
    /// A deck is playing.
    pub playing: bool,
    /// The layout on screen, by its name in [`LAYOUTS`].
    pub layout: Option<&'static str>,
    /// Features in use now, from [`FEATURES`].
    pub features: Vec<&'static str>,
    /// Running controllers: a bundled mapping's name, or None for one
    /// of the DJ's own mappings.
    pub controllers: Vec<Option<String>>,
    /// `[App],audio_latency_overload_count`: dropouts since the audio
    /// started.
    pub dropouts: u64,
}

/// The week's counters, as saved in usage.json.
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
struct Counters {
    /// When these counters started (Unix seconds).
    since: u64,
    /// When openDJ first counted on this computer (Unix seconds), for the
    /// weeks-since-install bucket.
    first_seen: u64,
    seconds_played: u64,
    long_sets: u32,
    /// The set playing now, in seconds; a gap of a sample ends it.
    #[serde(default)]
    set_seconds: u64,
    layouts: BTreeSet<String>,
    features: BTreeSet<String>,
    controllers: BTreeSet<String>,
    dropouts: u64,
    /// The engine's dropout count at the last sample, to count the rise.
    #[serde(default)]
    last_dropouts: u64,
}

static COUNTERS: Mutex<Option<Counters>> = Mutex::new(None);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Whether this build can count at all: off without the `usage-stats`
/// feature, or with `DO_NOT_TRACK` or `OPENDJ_NO_STATS` set to anything but
/// "0" or "".
pub fn allowed() -> bool {
    if !cfg!(feature = "usage-stats") {
        return false;
    }
    let set = |k: &str| std::env::var(k).is_ok_and(|v| !v.is_empty() && v != "0");
    !set("DO_NOT_TRACK") && !set("OPENDJ_NO_STATS")
}

/// Whether usage stats are counted and sent.
pub fn enabled() -> bool {
    // Lite counts nothing until the DJ says yes.
    allowed() && settings::flag(KEY, !crate::edition::LITE)
}

/// openDJ Lite asks before counting anything: whether the question is still
/// open (no answer saved, and nothing else has turned stats off).
pub fn needs_consent() -> bool {
    crate::edition::LITE && allowed() && settings::load()[KEY].is_null()
}

/// Shows openDJ Lite's one-time question when it is still open, and saves
/// the answer.
pub fn ask_consent(app: &crate::AppWindow) {
    use slint::ComponentHandle;
    let prompt = app.global::<crate::StatsPrompt>();
    for allow in [true, false] {
        let weak = app.as_weak();
        let answer = move || {
            set_enabled(allow);
            if let Some(app) = weak.upgrade() {
                app.global::<crate::StatsPrompt>().set_open(false);
            }
        };
        if allow {
            prompt.on_allow(answer);
        } else {
            prompt.on_decline(answer);
        }
    }
    prompt.set_open(needs_consent());
}

/// Turns usage stats on or off. Off deletes the counters and sends nothing
/// more.
pub fn set_enabled(on: bool) {
    settings::set(KEY, json!(on));
    if !on {
        *COUNTERS.lock().unwrap() = None;
        if let Some(path) = file() {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn file() -> Option<PathBuf> {
    settings::config_dir().map(|d| d.join("usage.json"))
}

fn load() -> Counters {
    let at = now();
    let saved = file()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Counters>(&b).ok());
    saved.unwrap_or(Counters {
        since: at,
        first_seen: at,
        ..Default::default()
    })
}

fn save(c: &Counters) {
    let Some(path) = file() else {
        return;
    };
    if let Ok(text) = serde_json::to_vec(c) {
        // Written beside and renamed, so a crash never leaves half a file.
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Runs `f` on the counters, loading them first if need be.
fn with<R>(f: impl FnOnce(&mut Counters) -> R) -> R {
    let mut guard = COUNTERS.lock().unwrap();
    let c = guard.get_or_insert_with(load);
    f(c)
}

impl Counters {
    fn add(&mut self, s: &Sample, seconds: u64) {
        if s.playing {
            self.seconds_played += seconds;
            let before = self.set_seconds;
            self.set_seconds += seconds;
            if before < LONG_SET && self.set_seconds >= LONG_SET {
                self.long_sets += 1;
            }
        } else {
            self.set_seconds = 0;
        }
        if let Some(l) = s.layout.filter(|l| LAYOUTS.contains(l)) {
            self.layouts.insert(l.to_string());
        }
        for f in s.features.iter().filter(|f| FEATURES.contains(f)) {
            self.features.insert(f.to_string());
        }
        for c in &s.controllers {
            if self.controllers.len() >= MAX_CONTROLLERS {
                break;
            }
            let name = c
                .as_deref()
                .filter(|n| controller_name_ok(n))
                .unwrap_or(OTHER_CONTROLLER);
            self.controllers.insert(name.to_string());
        }
        // The engine's count only rises while the audio runs, and starts
        // again with it.
        self.dropouts += if s.dropouts >= self.last_dropouts {
            s.dropouts - self.last_dropouts
        } else {
            s.dropouts
        };
        self.last_dropouts = s.dropouts;
    }

    /// Ready to send: a week since the counters started.
    fn due(&self, at: u64) -> bool {
        at.saturating_sub(self.since) >= WEEK
    }

    /// Starts a new week, keeping only what spans weeks.
    fn reset(&mut self, at: u64) {
        *self = Counters {
            since: at,
            first_seen: self.first_seen,
            last_dropouts: self.last_dropouts,
            set_seconds: self.set_seconds,
            ..Default::default()
        };
    }
}

/// A mapping name is sent only as the plain words of a bundled mapping.
fn controller_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " .+-&()/'".contains(c))
}

/// Counts one minute's sample. Saves now and then, so a crash loses little.
pub fn sample(s: &Sample) {
    if !enabled() {
        return;
    }
    let c = with(|c| {
        c.add(s, SAMPLE_EVERY.as_secs());
        c.clone()
    });
    save(&c);
}

fn bucket(n: u64, edges: &[(u64, &'static str)], top: &'static str) -> &'static str {
    edges
        .iter()
        .find(|(below, _)| n < *below)
        .map_or(top, |(_, name)| name)
}

fn minutes_bucket(seconds: u64) -> &'static str {
    bucket(
        seconds / 60,
        &[(1, "0"), (60, "1-59"), (300, "60-299"), (1200, "300-1199")],
        "1200+",
    )
}

fn weeks_bucket(seconds: u64) -> &'static str {
    bucket(seconds / WEEK, &[(1, "1"), (4, "2-4"), (12, "5-12")], "13+")
}

fn dropouts_bucket(n: u64) -> &'static str {
    bucket(n, &[(1, "0"), (10, "1-9"), (100, "10-99")], "100+")
}

fn crashes_bucket(n: u64) -> &'static str {
    bucket(n, &[(1, "0"), (2, "1"), (6, "2-5")], "6+")
}

/// Crash reports written since `since`.
fn crashes_since(since: u64) -> u64 {
    let Some(dir) = crate::diagnostics::logs_dir() else {
        return 0;
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("crash-"))
        .filter_map(|e| e.metadata().ok()?.modified().ok())
        .filter_map(|t| t.duration_since(UNIX_EPOCH).ok())
        .filter(|d| d.as_secs() >= since)
        .count() as u64
}

/// "release" for a tagged build, "dev" for main's builds and source.
fn channel() -> &'static str {
    if VERSION.contains("-dev") {
        "dev"
    } else {
        "release"
    }
}

/// What this computer runs, beyond the counters.
#[derive(Debug, Clone, PartialEq)]
struct Setup {
    buffer: Option<u32>,
    sample_rate: Option<u32>,
    graphics: Option<&'static str>,
    crashes: u64,
}

fn setup(since: u64) -> Setup {
    let audio = settings::audio_setup();
    Setup {
        buffer: audio.buffer_frames,
        sample_rate: audio.sample_rate,
        graphics: crate::diagnostics::graphics_backend(),
        crashes: crashes_since(since),
    }
}

fn build(c: &Counters, setup: &Setup, at: u64) -> Value {
    let list = |s: &BTreeSet<String>| s.iter().cloned().collect::<Vec<_>>();
    json!({
        "schema": SCHEMA,
        "version": VERSION,
        "channel": channel(),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "install_age": weeks_bucket(at.saturating_sub(c.first_seen)),
        "minutes_played": minutes_bucket(c.seconds_played),
        "long_sets": c.long_sets.min(20),
        "layouts": list(&c.layouts),
        "features": list(&c.features),
        "controllers": list(&c.controllers),
        "buffer": setup.buffer,
        "sample_rate": setup.sample_rate,
        "graphics": setup.graphics,
        "dropouts": dropouts_bucket(c.dropouts),
        "crashes": crashes_bucket(setup.crashes),
    })
}

/// The exact text the next send carries, for "See what's sent".
pub fn payload() -> String {
    let c = with(|c| c.clone());
    let value = build(&c, &setup(c.since), now());
    serde_json::to_string_pretty(&value).unwrap_or_default()
}

/// Sends the week's totals if a week has passed and no deck plays. The
/// request runs on its own thread; the counters start again once it is
/// answered (or refused), and a network or server error tries again at
/// the next check.
pub fn send_if_due(playing: bool) {
    if !enabled() || playing {
        return;
    }
    static SENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let at = now();
    let Some(c) = with(|c| c.due(at).then(|| c.clone())) else {
        return;
    };
    if SENDING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let body = build(&c, &setup(c.since), at);
    std::thread::spawn(move || {
        if post(&body) && enabled() {
            let c = with(|c| {
                c.reset(at);
                c.clone()
            });
            save(&c);
        }
        SENDING.store(false, std::sync::atomic::Ordering::SeqCst);
    });
}

fn post(body: &Value) -> bool {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent(format!("openDJ/{VERSION}"))
        .build()
        .into();
    match agent.post(ENDPOINT).send_json(body) {
        Ok(_) => true,
        Err(e) => {
            eprintln!("usage stats: {e}");
            finished(&e)
        }
    }
}

/// Whether a failed send still ends the week. A refusal (4xx) won't change
/// on a retry, so the week is dropped rather than sent again every minute;
/// a network error or a server error (5xx) tries again at the next check.
fn finished(e: &ureq::Error) -> bool {
    matches!(e, ureq::Error::StatusCode(code) if (400..500).contains(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counters() -> Counters {
        Counters {
            since: 1_000,
            first_seen: 1_000,
            ..Default::default()
        }
    }

    #[test]
    fn playing_adds_minutes_and_long_sets() {
        let mut c = counters();
        let playing = Sample {
            playing: true,
            ..Default::default()
        };
        for _ in 0..31 {
            c.add(&playing, 60);
        }
        assert_eq!(c.seconds_played, 31 * 60);
        assert_eq!(c.long_sets, 1);
        c.add(&Sample::default(), 60);
        assert_eq!(c.set_seconds, 0);
        assert_eq!(c.long_sets, 1);
    }

    #[test]
    fn only_listed_names_are_kept() {
        let mut c = counters();
        c.add(
            &Sample {
                layout: Some("Not a layout"),
                features: vec!["automix", "my track title"],
                controllers: vec![
                    Some("Pioneer DDJ-FLX4".into()),
                    None,
                    Some("/Users/dj/my mapping.xml\n".into()),
                ],
                ..Default::default()
            },
            60,
        );
        assert!(c.layouts.is_empty());
        assert_eq!(c.features, BTreeSet::from(["automix".to_string()]));
        assert_eq!(
            c.controllers,
            BTreeSet::from(["Pioneer DDJ-FLX4".to_string(), "other".to_string()])
        );
    }

    #[test]
    fn dropouts_count_the_rise_and_survive_a_restart_of_the_audio() {
        let mut c = counters();
        for n in [3, 5, 2] {
            c.add(
                &Sample {
                    dropouts: n,
                    ..Default::default()
                },
                60,
            );
        }
        assert_eq!(c.dropouts, 3 + 2 + 2);
    }

    #[test]
    fn due_after_a_week_and_reset_keeps_first_seen() {
        let mut c = counters();
        c.seconds_played = 600;
        assert!(!c.due(1_000 + WEEK - 1));
        assert!(c.due(1_000 + WEEK));
        c.reset(1_000 + WEEK);
        assert_eq!(c.since, 1_000 + WEEK);
        assert_eq!(c.first_seen, 1_000);
        assert_eq!(c.seconds_played, 0);
    }

    #[test]
    fn payload_has_only_the_known_fields() {
        let mut c = counters();
        c.seconds_played = 90 * 60;
        c.features.insert("sync".into());
        let setup = Setup {
            buffer: Some(256),
            sample_rate: Some(48_000),
            graphics: Some("Metal"),
            crashes: 1,
        };
        let v = build(&c, &setup, 1_000 + 3 * WEEK);
        let keys: BTreeSet<&str> = v.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        assert_eq!(
            keys,
            BTreeSet::from([
                "schema",
                "version",
                "channel",
                "os",
                "arch",
                "install_age",
                "minutes_played",
                "long_sets",
                "layouts",
                "features",
                "controllers",
                "buffer",
                "sample_rate",
                "graphics",
                "dropouts",
                "crashes",
            ])
        );
        assert_eq!(v["minutes_played"], "60-299");
        assert_eq!(v["install_age"], "2-4");
        assert_eq!(v["crashes"], "1");
        assert_eq!(v["features"], json!(["sync"]));
    }

    #[test]
    fn a_refusal_ends_the_week_but_a_network_error_does_not() {
        assert!(finished(&ureq::Error::StatusCode(400)));
        assert!(finished(&ureq::Error::StatusCode(413)));
        assert!(!finished(&ureq::Error::StatusCode(503)));
        assert!(!finished(&ureq::Error::ConnectionFailed));
    }

    #[test]
    fn buckets() {
        assert_eq!(minutes_bucket(0), "0");
        assert_eq!(minutes_bucket(59 * 60), "1-59");
        assert_eq!(minutes_bucket(100_000), "1200+");
        assert_eq!(dropouts_bucket(0), "0");
        assert_eq!(dropouts_bucket(10), "10-99");
        assert_eq!(crashes_bucket(7), "6+");
        assert_eq!(weeks_bucket(0), "1");
        assert_eq!(weeks_bucket(20 * WEEK), "13+");
    }
}

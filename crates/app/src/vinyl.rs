//! Timecode vinyl (DVS) as saved: each deck's record and how it is set up,
//! for Settings › Audio › Vinyl and for the engine at start (see
//! [`opendj_engine::vinyl`]). The deck's timecode input itself is an input
//! route ([`InputRole::Vinyl1`] to `Vinyl4`) among the other inputs.

use opendj_i18n::{tr_static, tr_str};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use opendj_control::ControlRegistry;
use opendj_engine::vinyl::{scope, VinylScope};
use opendj_engine::{AudioEngine, AudioSetup, InputRole, VinylSetup, NUM_DECKS};
use serde_json::{json, Value};
use slint::ComponentHandle;

use crate::{settings, AppWindow, Preferences, VinylScopeUi};

/// The record a deck starts with: Serato Control Vinyl, side A, the most
/// common control record.
pub const DEFAULT_TIMECODE: &str = "serato_2a";

/// A mixer or interface with built-in DVS inputs: which input channels carry
/// each deck's timecode, so one pick sets up every deck.
#[derive(Debug, PartialEq)]
pub struct MixerPreset {
    pub name: &'static str,
    /// Lower-case pieces of the device's name as the system lists it.
    pub matches: &'static [&'static str],
    /// The first input channel (0-based) of each deck's stereo pair.
    pub firsts: &'static [u16],
    /// Whether the signal arrives at phono level (no preamp in between).
    pub phono: bool,
    /// What to set on the hardware, shown after the pick.
    pub hint: &'static str,
}

/// Mixers with a known timecode layout, from their manuals.
pub const MIXERS: &[MixerPreset] = &[
    // Sixty-Eight manual 2.5: USB-1 to USB-4 record = inputs 1 to 4, pre-source.
    MixerPreset {
        name: "Rane Sixty-Eight",
        matches: &["sixty-eight", "sixty eight", "sl68"],
        firsts: &[0, 2, 4, 6],
        phono: false,
        hint: tr_static!("Set each channel's rear switch to PH for turntables or CD for CDJs."),
    },
    // Xone:24C user guide: DVS PRO mode sends CH1 RCA to USB in 1/2, CH2 to 3/4.
    MixerPreset {
        name: "Allen & Heath Xone:24C (DVS Pro mode)",
        matches: &["xone:24c", "xone 24c", "xone24c"],
        firsts: &[0, 2],
        phono: true,
        hint: tr_static!(
            "Set the CH1 and CH2 USB switches to PH for turntables, LN for CDJs, \
               and Input level to match."
        ),
    },
    // Same guide, STREAM mode: CH1 to USB in 3/4, CH2 to 5/6.
    MixerPreset {
        name: "Allen & Heath Xone:24C (Stream mode)",
        matches: &["xone:24c", "xone 24c", "xone24c"],
        firsts: &[2, 4],
        phono: true,
        hint: tr_static!(
            "Set the CH1 and CH2 USB switches to PH for turntables, LN for CDJs, \
               and Input level to match."
        ),
    },
    // DJM setting utility: USB channel outputs 1/2 and 3/4 carry CH1 and CH2
    // control tone.
    MixerPreset {
        name: "Pioneer DJ DJM-S11",
        matches: &["djm-s11"],
        firsts: &[0, 2],
        phono: false,
        hint: tr_static!(
            "In the DJM Setting Utility set USB outputs 1/2 and 3/4 to PHONO or CD \
               control tone, and the channel selectors to USB."
        ),
    },
    MixerPreset {
        name: "Pioneer DJ DJM-S9",
        matches: &["djm-s9"],
        firsts: &[0, 2],
        phono: false,
        hint: tr_static!(
            "In the DJM Setting Utility set USB outputs 1/2 and 3/4 to PHONO or CD \
               control tone, and the channel selectors to USB."
        ),
    },
    MixerPreset {
        name: "Pioneer DJ DJM-250MK2",
        matches: &["djm-250mk2"],
        firsts: &[0, 2],
        phono: false,
        hint: tr_static!(
            "In the DJM Setting Utility set USB outputs 1/2 and 3/4 to PHONO or CD \
               control tone, and the channel selectors to USB."
        ),
    },
    MixerPreset {
        name: "Pioneer DJ DJM-450",
        matches: &["djm-450"],
        firsts: &[0, 2],
        phono: false,
        hint: tr_static!(
            "In the DJM Setting Utility set USB outputs 1/2 and 3/4 to PHONO or CD \
               control tone, and the channel selectors to USB."
        ),
    },
    // Traktor Audio 6 / 10: inputs A to D are stereo pairs in order.
    MixerPreset {
        name: "Native Instruments Traktor Audio 10",
        matches: &["traktor audio 10"],
        firsts: &[0, 2, 4, 6],
        phono: false,
        hint: tr_static!("Set each input to Phono or Line in the Traktor Audio control panel."),
    },
    MixerPreset {
        name: "Native Instruments Traktor Audio 6",
        matches: &["traktor audio 6"],
        firsts: &[0, 2],
        phono: false,
        hint: tr_static!("Set each input to Phono or Line in the Traktor Audio control panel."),
    },
];

/// The connected input device a preset is for, among `devices` (names as
/// the system lists them).
pub fn preset_device<'a>(preset: &MixerPreset, devices: &'a [String]) -> Option<&'a str> {
    devices
        .iter()
        .find(|d| {
            let d = d.to_lowercase();
            preset.matches.iter().any(|m| d.contains(m))
        })
        .map(String::as_str)
}

/// One deck's vinyl settings.
#[derive(Clone, Debug, PartialEq)]
pub struct DeckVinyl {
    /// `vinylcontrol_enabled` at start: the record drives the deck.
    pub enabled: bool,
    pub timecode: String,
    pub rpm45: bool,
    pub phono: bool,
    /// Seconds of record before the track starts.
    pub lead_in: f64,
    /// `vinylcontrol_mode`: 0 absolute, 1 relative, 2 constant.
    pub mode: u8,
    /// `vinylcontrol_cueing`: 0 off, 1 cue point, 2 hot cue.
    pub cueing: u8,
}

impl Default for DeckVinyl {
    fn default() -> Self {
        Self {
            enabled: false,
            timecode: DEFAULT_TIMECODE.to_string(),
            rpm45: false,
            phono: false,
            lead_in: 0.0,
            mode: 0,
            cueing: 0,
        }
    }
}

impl DeckVinyl {
    /// What the engine's decoder needs.
    pub fn setup(&self) -> VinylSetup {
        VinylSetup {
            timecode: self.timecode.clone(),
            rpm45: self.rpm45,
            phono: self.phono,
            lead_in: self.lead_in,
        }
    }

    fn from_json(v: &Value) -> Self {
        let d = Self::default();
        Self {
            enabled: v["enabled"].as_bool().unwrap_or(d.enabled),
            timecode: v["timecode"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(DEFAULT_TIMECODE)
                .to_string(),
            rpm45: v["rpm45"].as_bool().unwrap_or(d.rpm45),
            phono: v["phono"].as_bool().unwrap_or(d.phono),
            lead_in: v["lead_in"].as_f64().unwrap_or(d.lead_in).max(0.0),
            mode: v["mode"].as_u64().unwrap_or(0).min(2) as u8,
            cueing: v["cueing"].as_u64().unwrap_or(0).min(2) as u8,
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "enabled": self.enabled,
            "timecode": self.timecode,
            "rpm45": self.rpm45,
            "phono": self.phono,
            "lead_in": self.lead_in,
            "mode": self.mode,
            "cueing": self.cueing,
        })
    }
}

fn key(deck: usize) -> String {
    format!("vinyl_deck_{}", deck + 1)
}

/// Deck `deck`'s (0 to 3) saved vinyl settings.
pub fn load(deck: usize) -> DeckVinyl {
    settings::read(|v| DeckVinyl::from_json(&v[key(deck)]))
}

pub fn save(deck: usize, vinyl: &DeckVinyl) {
    settings::set(&key(deck), vinyl.to_json());
}

/// Whether deck `deck` has a timecode input in `setup`.
pub fn has_input(setup: &AudioSetup, deck: usize) -> bool {
    setup
        .inputs
        .iter()
        .any(|r| r.role == InputRole::VINYLS[deck])
}

/// Gives each deck with a timecode input its decoder and sets its vinyl
/// controls as saved; a deck without one gets none. Returns what went wrong
/// for each deck that couldn't be set up.
pub fn apply(engine: &AudioEngine, registry: &ControlRegistry) -> Vec<(usize, String)> {
    let setup = settings::audio_setup();
    let mut problems = Vec::new();
    for deck in 0..NUM_DECKS {
        let vinyl = load(deck);
        if let Err(e) = apply_deck(engine, registry, deck, &vinyl, &setup) {
            problems.push((deck, e));
        }
    }
    problems
}

/// Sets up deck `deck` for `vinyl` (see [`apply`]).
pub fn apply_deck(
    engine: &AudioEngine,
    registry: &ControlRegistry,
    deck: usize,
    vinyl: &DeckVinyl,
    setup: &AudioSetup,
) -> Result<(), String> {
    let group = format!("[Channel{}]", deck + 1);
    let set = |item: &str, value: f64| {
        if let Some(c) = registry.get(&group, item) {
            c.set(value);
        }
    };
    set("vinylcontrol_mode", vinyl.mode as f64);
    set("vinylcontrol_cueing", vinyl.cueing as f64);
    let wired = has_input(setup, deck);
    let result = engine.set_vinyl(deck, wired.then(|| vinyl.setup()).as_ref());
    set(
        "vinylcontrol_enabled",
        if vinyl.enabled && wired && result.is_ok() {
            1.0
        } else {
            0.0
        },
    );
    result
}

/// The deck Settings › Audio › Vinyl shows, whose scope is drawn.
static SCOPE_DECK: AtomicUsize = AtomicUsize::new(0);

/// Draws deck `deck`'s scope from now on.
pub fn show_scope(deck: usize) {
    SCOPE_DECK.store(deck.min(NUM_DECKS - 1), Ordering::Relaxed);
}

/// The scope's path in a 100 by 100 box: the input's frames, left across
/// and right up, scaled to their loudest so a quiet phono signal still
/// shows its shape.
fn scope_path(frames: &[[f32; 2]]) -> String {
    let peak = frames
        .iter()
        .flat_map(|f| f.iter())
        .fold(0.0f32, |p, v| p.max(v.abs()));
    if peak < 1e-4 {
        return String::new();
    }
    let k = 40.0 / peak;
    let mut path = String::with_capacity(frames.len() * 14);
    for (i, [l, r]) in frames.iter().enumerate() {
        let (x, y) = (50.0 + l * k, 50.0 - r * k);
        path.push_str(if i == 0 { "M " } else { " L " });
        path.push_str(&format!("{x:.1} {y:.1}"));
    }
    path
}

/// The line beside the scope: the speed and level read.
fn reading(scope: &VinylScope) -> String {
    let db = scope.level_db();
    if !db.is_finite() || db < -60.0 {
        return tr_str!("No signal").to_string();
    }
    format!(
        "Speed {:+.1} %\nLevel {db:.0} dB",
        (scope.pitch() - 1.0) * 100.0
    )
}

/// Keeps the scope drawn while Settings › Audio › Vinyl shows, 25 times a
/// second. Keep the timer.
pub fn install_scope(app: &AppWindow, page: i32, tab: i32) -> slint::Timer {
    let timer = slint::Timer::default();
    let weak = app.as_weak();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(40),
        move || {
            let Some(app) = weak.upgrade() else {
                return;
            };
            let g = app.global::<Preferences>();
            let ui = app.global::<VinylScopeUi>();
            if !(g.get_open() && g.get_page() == page && g.get_tab() == tab) {
                return;
            }
            let s = scope(SCOPE_DECK.load(Ordering::Relaxed));
            ui.set_commands(scope_path(&s.frames()).into());
            ui.set_reading(reading(s).into());
        },
    );
    timer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixer_presets_find_their_device_and_fit_the_decks() {
        let devices = vec![
            "MacBook Pro Microphone".to_string(),
            "Rane SIXTY-EIGHT".to_string(),
            "XONE:24C".to_string(),
        ];
        let by = |n: &str| MIXERS.iter().find(|m| m.name.contains(n)).unwrap();
        assert_eq!(
            preset_device(by("Sixty-Eight"), &devices),
            Some("Rane SIXTY-EIGHT")
        );
        assert_eq!(preset_device(by("Stream"), &devices), Some("XONE:24C"));
        assert_eq!(preset_device(by("DJM-S11"), &devices), None);
        for m in MIXERS {
            assert!(
                !m.firsts.is_empty() && m.firsts.len() <= NUM_DECKS,
                "{}",
                m.name
            );
            assert!(m.firsts.iter().all(|f| f % 2 == 0), "{}", m.name);
        }
    }

    #[test]
    fn settings_round_trip_and_fill_in_defaults() {
        let v = DeckVinyl {
            enabled: true,
            timecode: "traktor_a".into(),
            rpm45: true,
            phono: true,
            lead_in: 5.0,
            mode: 1,
            cueing: 2,
        };
        assert_eq!(DeckVinyl::from_json(&v.to_json()), v);
        assert_eq!(DeckVinyl::from_json(&Value::Null), DeckVinyl::default());
        assert_eq!(
            DeckVinyl::from_json(&json!({ "mode": 9, "lead_in": -3.0 })),
            DeckVinyl {
                mode: 2,
                ..DeckVinyl::default()
            }
        );
    }

    #[test]
    fn the_scope_draws_a_ring_scaled_to_the_signal() {
        assert_eq!(scope_path(&[[0.0; 2]; 8]), "");
        // A quiet quadrature signal still fills the box.
        let frames: Vec<[f32; 2]> = (0..4)
            .map(|i| {
                let a = i as f32 * std::f32::consts::FRAC_PI_2;
                [0.01 * a.cos(), 0.01 * a.sin()]
            })
            .collect();
        assert_eq!(
            scope_path(&frames),
            "M 90.0 50.0 L 50.0 10.0 L 10.0 50.0 L 50.0 90.0"
        );
    }
}

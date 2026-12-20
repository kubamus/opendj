//! Audio plugins: on iPadOS, the AUv3 effects and instruments installed
//! from the App Store (RemoteFM1, say). They run inside the app (iPadOS
//! starts no helper programs; each AUv3 runs in its own process anyway),
//! through the same plugin host as the desktop's, so the FX slots load the
//! effects after the built-in ones and the Synth channel, `[Instrument1]`,
//! plays an instrument. A plugin's sound is kept between launches, and so
//! is the Synth channel's pick.
//!
//! On the desktop the same runs with `OPENDJ_PLUGINS_IN_PROCESS=1`, on
//! the plugin host's test effects and openDJ FM, to try it without an
//! iPad.

use std::path::PathBuf;

use opendj_control::{ControlHandle, ControlRegistry};
use opendj_engine::plugins::{Descriptor, Plugin, PluginEntry};
use opendj_engine::AudioEngine;

/// The Synth channel.
pub const SYNTH: &str = "[Instrument1]";

/// The plugins found, as the engine lists them.
#[derive(Default)]
pub struct Found {
    pub effects: Vec<PluginEntry>,
    pub instruments: Vec<PluginEntry>,
}

/// Splits the plugins `scan` found into effects and instruments, each A to
/// Z, after openDJ's own instrument.
fn sorted(descriptors: Vec<Descriptor>) -> Found {
    let mut found = Found::default();
    found.instruments.push(PluginEntry {
        key: format!("builtin:{}", opendj_engine::plugins::fm::ID),
        name: opendj_engine::plugins::fm::NAME.into(),
        plugin: Plugin::Builtin {
            id: opendj_engine::plugins::fm::ID.into(),
        },
    });
    let mut by_name = descriptors;
    by_name.sort_by_key(|d| d.name.to_lowercase());
    for d in by_name {
        let entry = PluginEntry {
            key: format!("au:{}", d.id),
            name: d.name.clone(),
            plugin: Plugin::Au { id: d.id.clone() },
        };
        if d.is_instrument() {
            found.instruments.push(entry);
        } else if d.is_audio_effect() {
            found.effects.push(entry);
        }
    }
    found
}

/// The installed Audio Units.
#[cfg(target_os = "ios")]
fn installed() -> Found {
    sorted(opendj_plugin_host::au::scan())
}

/// The plugin host's test effects, to try plugins on the desktop.
#[cfg(not(target_os = "ios"))]
fn installed() -> Found {
    let mut found = sorted(Vec::new());
    for (id, instrument) in [("test-gain", false), ("test-synth", true)] {
        let entry = PluginEntry {
            key: format!("test:{id}"),
            name: id.into(),
            plugin: Plugin::Test(id.into()),
        };
        if instrument {
            found.instruments.push(entry);
        } else {
            found.effects.push(entry);
        }
    }
    found
}

/// Where each plugin's sound is kept.
fn sound_folder() -> Option<PathBuf> {
    Some(
        opendj_engine::paths::config_base()?
            .join(opendj_engine::paths::app_folder_name())
            .join("tablet-plugin-sounds"),
    )
}

/// The plugins, given to the engine, and the Synth channel's pick.
pub struct Plugins {
    pub found: Found,
    instrument: ControlHandle,
    saved: f64,
}

impl Plugins {
    /// Finds the plugins and hands them to the engine; none when it can't
    /// run plugins. The Synth channel gets its last pick back.
    pub fn start(engine: &AudioEngine, registry: &ControlRegistry) -> Self {
        let instrument = registry
            .get(SYNTH, "instrument")
            .unwrap_or_else(|| registry.free(SYNTH, "instrument"));
        let found = if engine.plugins_available() {
            installed()
        } else {
            Found::default()
        };
        if let Some(folder) = sound_folder() {
            engine.set_plugin_sound_folder(folder);
        }
        engine.set_plugins(found.effects.clone());
        engine.set_instruments(found.instruments.clone());
        let picked = crate::settings::synth()
            .and_then(|key| found.instruments.iter().position(|e| e.key == key))
            .map_or(0.0, |i| (i + 1) as f64);
        instrument.set(picked);
        Self {
            found,
            instrument,
            saved: picked,
        }
    }

    /// The effects' names, for the FX picker.
    pub fn effect_names(&self) -> Vec<String> {
        self.found.effects.iter().map(|e| e.name.clone()).collect()
    }

    /// The instruments' names, for the Synth channel's picker.
    pub fn instrument_names(&self) -> Vec<String> {
        self.found
            .instruments
            .iter()
            .map(|e| e.name.clone())
            .collect()
    }

    /// Keeps the Synth channel's pick for the next launch, when it changed.
    pub fn keep(&mut self) {
        let now = self.instrument.get();
        if now == self.saved {
            return;
        }
        self.saved = now;
        let key = (now as usize)
            .checked_sub(1)
            .and_then(|i| self.found.instruments.get(i))
            .map(|e| e.key.clone());
        crate::settings::set_synth(key.as_deref());
    }
}

/// The plugin views openDJ asks for, shown as sheets over the app (see
/// `opendj_plugin_host::views`).
#[cfg(target_os = "ios")]
pub use ios::show_views;

/// The desktop shows no plugin views here.
#[cfg(not(target_os = "ios"))]
pub fn show_views() {
    drop(opendj_plugin_host::views::take());
}

#[cfg(target_os = "ios")]
mod ios {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::sync::{Arc, Mutex};

    use objc2::rc::Retained;
    use objc2::MainThreadMarker;
    use objc2_ui_kit::{UIModalPresentationStyle, UIViewController};
    use opendj_plugin_host::views::Request;

    /// View controllers the units handed over: (unit, view controller,
    /// retained, or null for none).
    static ARRIVED: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

    struct Shown {
        request: Arc<Request>,
        /// None while the unit hasn't answered.
        view: Option<Retained<UIViewController>>,
    }

    thread_local! {
        static SHOWN: RefCell<Vec<Shown>> = const { RefCell::new(Vec::new()) };
    }

    /// Where a sheet goes: over whatever is showing now.
    fn top(mtm: MainThreadMarker) -> Option<Retained<UIViewController>> {
        let mut vc = crate::folder::root_view_controller(mtm)?;
        while let Some(next) = vc.presentedViewController() {
            vc = next;
        }
        Some(vc)
    }

    /// From the frame timer: asks new units for their views, shows those
    /// that arrived as sheets, and closes either side when the other does.
    pub fn show_views() {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        SHOWN.with(|shown| {
            let mut shown = shown.borrow_mut();
            for request in opendj_plugin_host::views::take() {
                let unit = request.unit() as usize;
                let arrived = move |vc: *mut c_void| {
                    if let Ok(mut a) = ARRIVED.lock() {
                        a.push((unit, vc as usize));
                    }
                };
                // SAFETY: the unit lives until the request is taken back,
                // and openDJ asked for its window just now.
                let asked =
                    unsafe { opendj_plugin_host::au::request_view(request.unit(), arrived) };
                match asked {
                    Ok(()) => shown.push(Shown {
                        request,
                        view: None,
                    }),
                    Err(e) => {
                        eprintln!("plugin view: {e}");
                        request.dismissed();
                    }
                }
            }
            let arrived = ARRIVED
                .lock()
                .map(|mut a| std::mem::take(&mut *a))
                .unwrap_or_default();
            for (unit, vc) in arrived {
                // SAFETY: `request_view` retained it for us.
                let vc = unsafe { Retained::from_raw(vc as *mut UIViewController) };
                let Some(s) = shown
                    .iter_mut()
                    .find(|s| s.view.is_none() && s.request.unit() as usize == unit)
                else {
                    continue;
                };
                let Some(vc) = vc else {
                    s.request.dismissed();
                    continue;
                };
                if s.request.taken_back() {
                    continue;
                }
                vc.setModalPresentationStyle(UIModalPresentationStyle::PageSheet);
                vc.setTitle(Some(&objc2_foundation::NSString::from_str(
                    s.request.title(),
                )));
                match top(mtm) {
                    Some(over) => {
                        over.presentViewController_animated_completion(&vc, true, None);
                        s.view = Some(vc);
                    }
                    None => s.request.dismissed(),
                }
            }
            shown.retain(|s| {
                let Some(vc) = &s.view else {
                    // Still waiting for the unit, unless openDJ gave up.
                    return !s.request.taken_back();
                };
                if s.request.taken_back() {
                    vc.dismissViewControllerAnimated_completion(true, None);
                    return false;
                }
                // Swiped away.
                if vc.presentingViewController().is_none() {
                    s.request.dismissed();
                    return false;
                }
                true
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(name: &str, feature: &str) -> Descriptor {
        Descriptor {
            id: format!("aumu:{name}:Test"),
            name: name.into(),
            vendor: "Test".into(),
            version: "1".into(),
            features: vec![feature.into()],
        }
    }

    #[test]
    fn effects_and_instruments_apart_a_to_z() {
        let found = sorted(vec![
            unit("Zeta", "audio-effect"),
            unit("RemoteFM1", "instrument"),
            unit("alpha", "audio-effect"),
        ]);
        let names = |l: &[PluginEntry]| l.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&found.effects), ["alpha", "Zeta"]);
        assert_eq!(names(&found.instruments), ["openDJ FM", "RemoteFM1"]);
        assert_eq!(found.instruments[1].key, "au:aumu:RemoteFM1:Test");
    }

    #[test]
    fn plugin_effects_follow_the_built_in_ones() {
        // The FX picker's names are the built-in effects, then the
        // plugins, by `loaded_effect`.
        assert_eq!(
            opendj_engine::AVAILABLE_EFFECTS.len() + 1,
            opendj_engine::PLUGIN_BASE
        );
    }
}

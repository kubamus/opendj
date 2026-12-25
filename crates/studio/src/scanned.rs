//! The plug-ins openDJ's scan found (Settings › Plugins keeps them in
//! `audio-plugins.json`), for the browser's Plug-ins list. The studio never
//! scans: it reads what openDJ found, so a plug-in that crashes while it is
//! looked at never takes the studio down either.

use opendj_plugin_host::Plugin;
use serde_json::Value;

use crate::clip::{DeviceInfo, PluginFormat, PluginRef};

/// Every plug-in in openDJ's scan list, by name: instruments and effects.
pub fn load() -> Vec<DeviceInfo> {
    crate::settings::config_dir()
        .map(|d| d.join("audio-plugins.json"))
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .map(|v| from_json(&v))
        .unwrap_or_default()
}

/// The devices a scan list holds (Pure Data patches aren't in it).
pub fn from_json(v: &Value) -> Vec<DeviceInfo> {
    // The list is read in one place, shared with `opendj plugins check`.
    opendj_plugin_host::scan_list::targets(v)
        .into_iter()
        .filter_map(|t| {
            let format = match t.plugin {
                Plugin::Vst3 { file, id } => PluginFormat::Vst3File { file, id },
                Plugin::Clap { file, id } => PluginFormat::Clap { file, id },
                Plugin::Au { id } => PluginFormat::Au(id),
                _ => return None,
            };
            Some(DeviceInfo {
                name: t.name.clone(),
                kind: t.format.into(),
                on: true,
                plugin: Some(PluginRef {
                    name: t.name,
                    vendor: t.vendor,
                    format,
                    instrument: t.instrument,
                    state: None,
                }),
                builtin: None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_scan_list() {
        let v = serde_json::json!({
            "files": [
                {"path": "/p/Delay.clap", "found": [
                    {"id": "com.x.delay", "name": "Delay", "vendor": "X", "features": ["audio-effect"]}
                ]},
                {"path": "/p/Synth.vst3", "found": [
                    {"id": "ABCD", "name": "Analog", "vendor": "Y", "features": ["instrument", "synth"]}
                ]},
                {"path": "/p/Broken.clap", "found": [], "error": "crashed"}
            ],
            "audio_units": [
                {"id": "aufx:dely:appl", "name": "AUDelay", "vendor": "Apple", "features": []}
            ]
        });
        let found = from_json(&v);
        let names: Vec<_> = found
            .iter()
            .map(|d| (d.name.as_str(), d.kind.as_str()))
            .collect();
        assert_eq!(
            names,
            [("Analog", "VST3"), ("AUDelay", "AU"), ("Delay", "CLAP")]
        );
        let p = found[0].plugin.as_ref().unwrap();
        assert!(p.instrument);
        assert_eq!(
            p.format,
            PluginFormat::Vst3File {
                file: "/p/Synth.vst3".into(),
                id: "ABCD".into()
            }
        );
        assert!(!found[2].plugin.as_ref().unwrap().instrument);
    }
}

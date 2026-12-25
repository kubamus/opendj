//! The plug-ins openDJ's scan found, as Settings › Plugins keeps them in
//! `audio-plugins.json` in the settings folder. Read here for Studio's
//! browser and for `opendj plugins check`.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::Plugin;

/// The scan list's file name in the settings folder.
pub const FILE: &str = "audio-plugins.json";

/// The scan list in `config_dir`, if openDJ has scanned.
pub fn read(config_dir: &Path) -> Option<Value> {
    let bytes = std::fs::read(config_dir.join(FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// One plug-in of the scan list.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub name: String,
    pub vendor: String,
    /// "CLAP", "VST3" or "AU".
    pub format: &'static str,
    pub plugin: Plugin,
    pub instrument: bool,
}

/// The plug-ins a scan list (`audio-plugins.json`) holds, by name. Pure
/// Data patches aren't in it.
pub fn targets(list: &Value) -> Vec<Target> {
    let mut out = Vec::new();
    let rows = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let target = |d: &Value, format: &'static str, plugin: Plugin| {
        let s = |k: &str| d[k].as_str().unwrap_or_default().to_string();
        Target {
            name: s("name"),
            vendor: s("vendor"),
            format,
            plugin,
            instrument: d["features"]
                .as_array()
                .is_some_and(|a| a.iter().any(|f| f.as_str() == Some("instrument"))),
        }
    };
    for f in rows(&list["files"]) {
        let Some(file) = f["path"].as_str().map(PathBuf::from) else {
            continue;
        };
        let vst3 = crate::client::is_vst3(&file);
        for d in rows(&f["found"]) {
            let Some(id) = d["id"].as_str().map(String::from) else {
                continue;
            };
            let file = file.clone();
            out.push(if vst3 {
                target(&d, "VST3", Plugin::Vst3 { file, id })
            } else {
                target(&d, "CLAP", Plugin::Clap { file, id })
            });
        }
    }
    for d in rows(&list["audio_units"]) {
        if let Some(id) = d["id"].as_str() {
            out.push(target(&d, "AU", Plugin::Au { id: id.into() }));
        }
    }
    out.sort_by_key(|t| (t.name.to_lowercase(), t.format));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_scan_list_gives_each_format() {
        let list = json!({
            "files": [
                {"path": "/p/Synth.clap", "found": [
                    {"id": "com.x.synth", "name": "Synth", "vendor": "X", "features": ["instrument"]}
                ]},
                {"path": "/p/Verb.vst3", "found": [
                    {"id": "ABCDEF", "name": "Verb", "vendor": "Y", "features": ["audio-effect"]}
                ]},
                {"path": "/p/Broken.clap", "found": [], "error": "crashed"}
            ],
            "audio_units": [{"id": "aufx:dely:appl", "name": "AUDelay", "vendor": "Apple"}]
        });
        let found = targets(&list);
        assert_eq!(
            found
                .iter()
                .map(|t| (t.name.as_str(), t.format))
                .collect::<Vec<_>>(),
            [("AUDelay", "AU"), ("Synth", "CLAP"), ("Verb", "VST3")]
        );
        assert!(found[1].instrument && !found[2].instrument);
    }
}

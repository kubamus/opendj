//! Settings › Plugins (CLAP, VST3 and AU) and each add-on's own settings page.

use super::*;
use opendj_i18n::{tr, tr_str};

/// How the plugin list is narrowed; kept while Settings is open.
#[derive(Default)]
pub(super) struct PluginView {
    /// The format chips that are on ("CLAP", "VST3", "AU", "Pd"); none is all.
    pub(super) formats: Vec<String>,
    pub(super) search: String,
    /// Makers opened in the list.
    pub(super) open: std::collections::HashSet<String>,
}

/// The formats Settings › Plugins › Instruments offers to prefer: AU only
/// on a Mac, and nothing but AU in openDJ Lite.
pub(super) fn offered_formats() -> Vec<&'static str> {
    crate::instruments::FORMATS
        .into_iter()
        .filter(|f| cfg!(target_os = "macos") || *f != "AU")
        .filter(|f| !crate::edition::LITE || *f == "AU")
        .collect()
}

/// Settings key: the plugin formats in use (Settings › Instruments &
/// plugins › Setup), one or more of [`offered_formats`].
pub(super) const FORMATS_ON: &str = "plugin_formats_on";
pub(super) use crate::audio_plugins::SCAN_ON_START;

/// The plugin formats in use, in [`offered_formats`]' order: the
/// preferred format alone until some are picked.
pub(super) fn formats_on() -> Vec<String> {
    let saved = settings::load()[FORMATS_ON].clone();
    let on: Vec<String> = offered_formats()
        .into_iter()
        .filter(|f| {
            saved
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v.as_str() == Some(*f)))
        })
        .map(String::from)
        .collect();
    if on.is_empty() {
        vec![crate::instruments::preferred_format()]
    } else {
        on
    }
}

/// Turns format `f` on or off; one stays on. The first on is the format
/// the Jam column prefers.
pub(super) fn toggle_format(f: &str) {
    let mut on = formats_on();
    if let Some(i) = on.iter().position(|x| x == f) {
        if on.len() > 1 {
            on.remove(i);
        }
    } else {
        on.push(f.to_string());
    }
    let on: Vec<String> = offered_formats()
        .into_iter()
        .filter(|x| on.iter().any(|o| o == x))
        .map(String::from)
        .collect();
    settings::set(FORMATS_ON, json!(on));
    if let Some(first) = on.first() {
        settings::set(crate::instruments::PREFERRED_FORMAT, json!(first));
    }
}

/// Each plugin once: in the first format in use it comes in, else in the
/// format it has (shown dimmed, with that format beside it).
pub(super) fn one_each(list: &[Found], on: &[String]) -> Vec<Found> {
    let rank = |f: &Found| {
        on.iter().position(|x| x == f.format).unwrap_or(
            on.len()
                + ["CLAP", "VST3", "AU", "Pd"]
                    .iter()
                    .position(|x| *x == f.format)
                    .unwrap_or(4),
        )
    };
    let mut best: std::collections::BTreeMap<(String, String), Found> = Default::default();
    for f in list {
        let key = (f.vendor.trim().to_lowercase(), f.name.trim().to_lowercase());
        match best.get(&key) {
            Some(b) if rank(b) <= rank(f) => {}
            _ => {
                best.insert(key, f.clone());
            }
        }
    }
    best.into_values().collect()
}

/// The formats in `list`, in the chips' order.
pub(super) fn plugin_formats(list: &[Found]) -> Vec<String> {
    ["CLAP", "VST3", "AU", "Pd"]
        .into_iter()
        .filter(|f| list.iter().any(|p| p.format == *f))
        .map(String::from)
        .collect()
}

/// `list` narrowed to `formats` (none is all) and to plugins whose name or
/// maker has every word of `search`, by maker, makers and plugins A to Z.
pub(super) fn plugin_groups(
    list: &[Found],
    formats: &[String],
    search: &str,
) -> Vec<(String, Vec<Found>)> {
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    // By the maker's name in lower case, so "FabFilter" and "fabfilter"
    // are one maker, shown as first spelt.
    let mut groups: std::collections::BTreeMap<String, (String, Vec<Found>)> = Default::default();
    for f in list {
        if !formats.is_empty() && !formats.iter().any(|x| x == f.format) {
            continue;
        }
        let maker = match f.vendor.trim() {
            "" => tr_str!("Other").to_string(),
            v => v.to_string(),
        };
        let text = format!("{} {}", f.name, maker).to_lowercase();
        if !words.iter().all(|w| text.contains(w.as_str())) {
            continue;
        }
        groups
            .entry(maker.to_lowercase())
            .or_insert_with(|| (maker, Vec::new()))
            .1
            .push(f.clone());
    }
    groups
        .into_values()
        .map(|(maker, mut fs)| {
            fs.sort_by(|a, b| {
                (a.name.to_lowercase(), a.format).cmp(&(b.name.to_lowercase(), b.format))
            });
            (maker, fs)
        })
        .collect()
}

impl Prefs {
    /// Settings › Plugins. Effects and Instruments: Scan, then the plugins
    /// by maker, narrowed by format chips and a search, each with a tick.
    /// Folders: where plugins are looked for, Scan, and files that couldn't
    /// be read, with Retry. `tab` None is everything, one row per plugin,
    /// for a search of all of Settings.
    pub(super) fn audio_plugin_page(&self, tab: Option<usize>) -> Vec<PrefItem> {
        let p = self.audio_plugins.borrow();
        if !p.available() {
            return vec![item(
                "",
                NOTE,
                &tr!("Plugins"),
                &tr!("This copy of openDJ came without its plugin helper (opendj-plugin-host), so CLAP, VST3 and Audio Unit plugins can't run."),
            )];
        }
        let effects = p.effects();
        let instruments = p.instruments();
        let failures = p.failures();
        let shown = p.shown();
        let note = if !p.note.is_empty() {
            p.note.clone()
        } else if effects.is_empty() && instruments.is_empty() {
            tr!("Nothing is looked at until you press Scan.")
        } else {
            format!(
                "{} effects and {} instruments known from the last scan.",
                effects.len(),
                instruments.len()
            )
        };
        let scan = PrefItem {
            action: if p.scanning() { "" } else { tr_str!("Scan") }.into(),
            value: if p.scanning() {
                // Just the count: the file's name is in the line below.
                note.split(':').next().unwrap_or_default().into()
            } else {
                "".into()
            },
            ..item(
                "audio_plugins_scan",
                BUTTON,
                &tr!("Scan for plugins"),
                &note,
            )
        };
        let mut items = Vec::new();
        if tab.is_none_or(|t| t == FOLDERS_TAB) {
            let offered = offered_formats();
            let on = formats_on();
            items.push(PrefItem {
                choices: strings(&offered),
                chosen: offered
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| on.iter().any(|x| x == *f))
                    .map(|(i, _)| 1 << i)
                    .sum(),
                ..item(FORMATS_ON, FILTER_BAR, &tr!("Formats"), "")
            });
            if !crate::edition::LITE {
                items.push(folder_list(
                PLUGIN_FOLDERS_LIST,
                tr_str!("Plugin folders"),
                tr_str!("Where openDJ looks for .clap and .vst3 plugins, besides the system's own plugin \
                 folders."),
                &p.folders(),
                false,
                false,
            ));
            }
            items.push(scan.clone());
            items.push(PrefItem {
                on: settings::load()[SCAN_ON_START].as_bool().unwrap_or(false),
                ..item(
                    SCAN_ON_START,
                    SWITCH,
                    &tr!("Scan when openDJ starts"),
                    &tr!(
                        "Looks for new or updated plugins in the background at start-up, so they \
                     show up without pressing Scan. Only changed files are opened."
                    ),
                )
            });
            if !failures.is_empty() {
                let n = failures.len();
                items.push(PrefItem {
                    action: tr!("Details…").into(),
                    ..item(
                        "audio_plugin_errors",
                        BUTTON,
                        &format!(
                            "{n} {} couldn't be loaded",
                            if n == 1 { "plugin" } else { "plugins" }
                        ),
                        "",
                    )
                });
            }
        }
        let Some(tab) = tab else {
            for e in effects.iter().chain(&instruments) {
                items.push(PrefItem {
                    on: shown.contains(&e.key),
                    ..item(
                        &format!("audio_plugin_show:{}", e.key),
                        TICK,
                        &format!("{} · {} · {}", e.name, e.vendor, e.format),
                        "",
                    )
                });
            }
            return items;
        };
        if tab == FOLDERS_TAB {
            return items;
        }
        let instrument_tab = tab == 1;
        let list = if instrument_tab {
            &instruments
        } else {
            &effects
        };
        let mut items = Vec::new();
        // The section's title counts what was found; its round ↻ scans
        // again.
        let on = list.iter().filter(|f| shown.contains(&f.key)).count();
        items.push(PrefItem {
            value: if p.scanning() { "" } else { "scan" }.into(),
            ..item(
                "audio_plugins_scan",
                HEADING,
                &if p.scanning() {
                    note.clone()
                } else if instrument_tab {
                    tr!("Plugins · {} found, {} in the Jam list", list.len(), on)
                } else {
                    tr!("Plugins · {} found, {} in every FX list", list.len(), on)
                },
                &if instrument_tab {
                    tr!(
                        "Instruments switched on show in the Jam list and the Instrument input in \
                     the MIC panel."
                    )
                } else {
                    tr!("Effects switched on show in every FX list: decks, Beat FX, Mic and Aux.")
                },
            )
        });
        if list.is_empty() {
            if !p.scanning() {
                items.push(item(
                    "",
                    NOTE,
                    "",
                    &tr!("{} Plugin folders are on the Setup tab.", note),
                ));
            }
            return items;
        }
        let v = &self.plugin_view;
        let on_formats = formats_on();
        let list = &one_each(list, &on_formats);
        items.push(PrefItem {
            value: v.search.as_str().into(),
            ..item(
                "audio_plugin_filter",
                FILTER_BAR,
                "",
                &if instrument_tab {
                    tr!("Search instruments and makers")
                } else {
                    tr!("Search effects and makers")
                },
            )
        });
        let groups = plugin_groups(list, &[], &v.search);
        if groups.is_empty() {
            items.push(item("", NOTE, "", &tr!("Nothing matches.")));
        }
        let searching = !v.search.trim().is_empty();
        for (maker, plugins) in &groups {
            let ticked = plugins.iter().filter(|f| shown.contains(&f.key)).count();
            let open = searching || v.open.contains(maker);
            items.push(PrefItem {
                on: ticked == plugins.len(),
                value: if ticked > 0 && ticked < plugins.len() {
                    "some".into()
                } else {
                    "".into()
                },
                chosen: 1,
                action: if open { "▾" } else { "▸" }.into(),
                ..item(
                    &format!("audio_plugin_maker:{maker}"),
                    TICK,
                    maker,
                    &tr!("{} of {} on", ticked, plugins.len()),
                )
            });
            if !open {
                continue;
            }
            for f in plugins {
                items.push(PrefItem {
                    on: shown.contains(&f.key),
                    chosen: 2,
                    ..item(
                        &format!("audio_plugin_show:{}", f.key),
                        TICK,
                        &f.name,
                        &if f.format == "Pd" || on_formats.iter().any(|x| x == f.format) {
                            String::new()
                        } else {
                            format!("{} only", f.format)
                        },
                    )
                });
            }
        }
        items
    }

    /// The plugin list shown: instruments on Settings › Plugins'
    /// Instruments tab, otherwise effects.
    pub(super) fn plugin_list(&self) -> Vec<Found> {
        let tab = self
            .app
            .upgrade()
            .map_or(0, |a| a.global::<Preferences>().get_tab());
        let p = self.audio_plugins.borrow();
        if tab == 1 {
            p.instruments()
        } else {
            p.effects()
        }
    }

    /// Keyboard shortcuts, each an openDJscript line (see shortcuts.rs).
    pub(super) fn audio_plugin_pressed(&mut self, id: &str) -> bool {
        if let Some(maker) = id
            .strip_prefix("audio_plugin_maker:")
            .and_then(|m| m.strip_suffix("#fold"))
        {
            let open = &mut self.plugin_view.open;
            if !open.remove(maker) {
                open.insert(maker.to_string());
            }
            self.refresh();
            return true;
        }
        let mut p = self.audio_plugins.borrow_mut();
        if id == "audio_plugins_scan" {
            p.start_scan();
        } else if id == "audio_plugin_folder_add" {
            choose(id, "Choose a plugin folder", true, self.chosen_tx.clone());
        } else if let Some(i) = id
            .strip_prefix("audio_plugin_folder_remove:")
            .and_then(|i| i.parse::<usize>().ok())
        {
            let mut folders = p.folders();
            if i < folders.len() {
                folders.remove(i);
            }
            p.set_folders(&folders);
        } else if id == "audio_plugin_errors" {
            let failures = p.failures();
            let text: Vec<String> = failures
                .iter()
                .map(|(path, why)| format!("{}\n    {why}", path.display()))
                .collect();
            if let Some(app) = self.app.upgrade() {
                let g = app.global::<PluginErrors>();
                g.set_title(
                    format!(
                        "{} {} couldn't be loaded",
                        failures.len(),
                        if failures.len() == 1 {
                            "plugin"
                        } else {
                            "plugins"
                        }
                    )
                    .into(),
                );
                g.set_text(text.join("\n\n").into());
                g.set_open(true);
            }
        } else if id == "audio_plugin_errors_close" {
            if let Some(app) = self.app.upgrade() {
                app.global::<PluginErrors>().set_open(false);
            }
        } else if id == "audio_plugin_retry_all" {
            for (path, _) in p.failures() {
                p.retry(&path);
            }
            if let Some(app) = self.app.upgrade() {
                app.global::<PluginErrors>().set_open(false);
            }
        } else {
            return false;
        }
        drop(p);
        self.refresh();
        true
    }

    /// Plugin `index`'s page: its own rows, ids `plugin:<index>:<key>`.
    pub(super) fn plugin_page(&self, index: usize) -> Vec<PrefItem> {
        let Some(plugin) = self.plugins.get(index) else {
            return Vec::new();
        };
        let config = settings::plugin_config(plugin.manifest().id);
        plugin
            .settings()
            .into_iter()
            .map(|s| {
                let id = format!("plugin:{index}:{}", s.key);
                match s.kind {
                    SettingKind::Note => item(&id, NOTE, &s.title, &s.detail),
                    SettingKind::Switch(default) => PrefItem {
                        on: config.is_on(s.key, default),
                        ..item(&id, SWITCH, &s.title, &s.detail)
                    },
                    SettingKind::Folder => PrefItem {
                        value: match config.get(s.key) {
                            "" => opendj_i18n::tr_in!("folder", "Default").into(),
                            set => set.into(),
                        },
                        action: tr!("Choose…").into(),
                        ..item(&id, PATH, &s.title, &s.detail)
                    },
                    kind => PrefItem {
                        value: config.get(s.key).into(),
                        on: kind == SettingKind::Secret,
                        ..item(&id, TEXT, &s.title, &s.detail)
                    },
                }
            })
            .collect()
    }

    /// A value on a plugin's page (`plugin:<index>:<key>`) changed: it's
    /// saved, and the plugin hears of it.
    pub(super) fn set_plugin_value(&mut self, id: &str, value: &str) {
        let mut parts = id.splitn(3, ':');
        let (Some("plugin"), Some(index), Some(key)) = (parts.next(), parts.next(), parts.next())
        else {
            return;
        };
        let Some(plugin) = index
            .parse()
            .ok()
            .and_then(|i: usize| self.plugins.get_mut(i))
        else {
            return;
        };
        let plugin_id = plugin.manifest().id;
        settings::set_plugin_value(plugin_id, key, value);
        plugin.configure(&settings::plugin_config(plugin_id));
        (self.plugin_changed)(plugin_id);
    }
}

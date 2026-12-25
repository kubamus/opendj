//! Skin layouts (openspec/changes/add-skin-layouts): `layouts/<name>.toml`
//! in a skin. Each starts from a built-in layout and changes only what it
//! names: band order, visibility and height, deck part styles, the mixer's
//! knob rows, and typed options. Anything unknown or wrong is a warning
//! with its file and line, and the base layout fills it in.

use crate::check::line_of;

/// The built-in layouts a skin layout can start from, and the app's
/// layout number for each.
pub const LAYOUT_BASES: [(&str, i32); 4] =
    [("2-deck", 0), ("player", 1), ("4-deck", 2), ("lite", 4)];

/// The window's bands, top to bottom in the built-in order. `tools` is
/// the grid editor or Stems bar; `sampler` and `mic` are read but not
/// drawn yet.
pub const LAYOUT_BANDS: [&str; 8] = [
    "top-bar",
    "waveforms",
    "decks",
    "fx-bar",
    "tools",
    "sampler",
    "mic",
    "library",
];

/// Steps a band's `height` can take.
pub const BAND_HEIGHTS: [&str; 4] = ["small", "medium", "large", "xl"];

/// Deck header buttons a layout can ask for.
pub const DECK_HEADER: [&str; 3] = ["key-sync", "beat-sync", "master"];

/// Mixer knob rows a layout can ask for, top to bottom.
pub const MIXER_KNOBS: [&str; 5] = ["trim", "high", "mid", "low", "filter"];

/// The `[deck]` keys that take one of a few words, and those words.
const DECK_CHOICES: [(&str, &[&str]); 3] = [
    ("pads", &["tiles", "bars"]),
    ("transport", &["buttons", "rings"]),
    ("tempo", &["edge", "edge-range", "beside-jog", "hidden"]),
];

/// The `[deck]` keys that are switches.
const DECK_SWITCHES: [&str; 2] = ["pad-times", "jog-bpm"];

/// One band's settings; `None` keeps the base layout's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BandSettings {
    pub show: Option<bool>,
    pub height: Option<String>,
    pub slots: Option<i64>,
}

/// The deck parts' styles; `None` keeps the base layout's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeckStyle {
    pub header: Option<Vec<String>>,
    pub pads: Option<String>,
    pub pad_times: Option<bool>,
    pub transport: Option<String>,
    pub jog_bpm: Option<bool>,
    pub tempo: Option<String>,
    /// `[deck.canvas]`: the deck's parts placed on a background.
    pub canvas: Option<crate::DeckCanvas>,
}

/// A typed option shown in Settings › Appearance.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutOption {
    pub id: String,
    pub label: String,
    /// `switch` or `choice`.
    pub kind: String,
    /// `true`/`false` for a switch, one of `choices` for a choice.
    pub default: String,
    pub choices: Vec<String>,
    /// The setting it changes, such as `band.sampler.show` or `deck.pads`.
    pub controls: String,
}

/// A skin layout as read from its file.
#[derive(Clone, Debug, PartialEq)]
pub struct SkinLayout {
    /// Its path inside the skin, such as `layouts/performance.toml`.
    pub file: String,
    pub name: String,
    /// The built-in layout it starts from (a [`LAYOUT_BASES`] name).
    pub base: String,
    /// Band order, known bands only; empty keeps the base's.
    pub bands: Vec<String>,
    /// Settings by band name.
    pub band: Vec<(String, BandSettings)>,
    pub deck: DeckStyle,
    /// Mixer knob rows; `None` keeps the base's.
    pub mixer_knobs: Option<Vec<String>>,
    pub options: Vec<LayoutOption>,
}

impl SkinLayout {
    /// The app's layout number for its base.
    pub fn base_layout(&self) -> i32 {
        LAYOUT_BASES
            .iter()
            .find(|(n, _)| *n == self.base)
            .map_or(0, |(_, l)| *l)
    }

    /// A band's settings, if the layout has any.
    pub fn band(&self, name: &str) -> Option<&BandSettings> {
        self.band.iter().find(|(n, _)| n == name).map(|(_, b)| b)
    }
}

/// What an option's `controls` can name: `band.<band>.show|height|slots`,
/// `deck.<key>` or `mixer.knobs`, and whether a switch fits it.
fn control_kind(path: &str) -> Option<&'static str> {
    let parts: Vec<&str> = path.split('.').collect();
    match parts.as_slice() {
        ["band", b, "show"] if LAYOUT_BANDS.contains(b) => Some("switch"),
        ["band", b, "height"] if LAYOUT_BANDS.contains(b) => Some("choice"),
        ["band", "sampler", "slots"] => Some("choice"),
        ["deck", k] if DECK_SWITCHES.contains(k) => Some("switch"),
        ["deck", k] if DECK_CHOICES.iter().any(|(n, _)| n == k) => Some("choice"),
        _ => None,
    }
}

/// The values a choice option on `path` may offer.
fn allowed_choices(path: &str) -> Vec<&'static str> {
    let parts: Vec<&str> = path.split('.').collect();
    match parts.as_slice() {
        ["band", _, "height"] => BAND_HEIGHTS.to_vec(),
        ["band", "sampler", "slots"] => vec!["8", "16"],
        ["deck", k] => DECK_CHOICES
            .iter()
            .find(|(n, _)| n == k)
            .map_or(Vec::new(), |(_, w)| w.to_vec()),
        _ => Vec::new(),
    }
}

impl SkinLayout {
    /// The layout with each option set: `value(id)` gives the DJ's pick,
    /// `None` keeps the option's default. A value an option doesn't offer
    /// counts as its default.
    pub fn with_options(&self, value: impl Fn(&str) -> Option<String>) -> SkinLayout {
        let mut l = self.clone();
        for o in &self.options {
            let v = value(&o.id)
                .filter(|v| match o.kind.as_str() {
                    "switch" => v == "true" || v == "false",
                    _ => o.choices.contains(v),
                })
                .unwrap_or_else(|| o.default.clone());
            l.set(&o.controls, &v);
        }
        l
    }

    /// Sets what `path` names (an option's `controls`) to `v`.
    fn set(&mut self, path: &str, v: &str) {
        let on = v == "true";
        let parts: Vec<&str> = path.split('.').collect();
        match parts.as_slice() {
            ["band", b, key] => {
                let i = match self.band.iter().position(|(n, _)| n == b) {
                    Some(i) => i,
                    None => {
                        self.band.push((b.to_string(), BandSettings::default()));
                        self.band.len() - 1
                    }
                };
                let s = &mut self.band[i].1;
                match *key {
                    "show" => s.show = Some(on),
                    "height" => s.height = Some(v.to_string()),
                    "slots" => s.slots = v.parse().ok(),
                    _ => {}
                }
            }
            ["deck", "pad-times"] => self.deck.pad_times = Some(on),
            ["deck", "jog-bpm"] => self.deck.jog_bpm = Some(on),
            ["deck", "pads"] => self.deck.pads = Some(v.to_string()),
            ["deck", "transport"] => self.deck.transport = Some(v.to_string()),
            ["deck", "tempo"] => self.deck.tempo = Some(v.to_string()),
            _ => {}
        }
    }
}

/// Reads a layout file; `file` is its path inside the skin. Returns the
/// layout and its warnings, each `file:line: message`; an error when the
/// file isn't TOML or has no name.
pub fn parse_layout(file: &str, text: &str) -> Result<(SkinLayout, Vec<String>), String> {
    let doc: toml::Table = text.parse().map_err(|e: toml::de::Error| {
        let line = e
            .span()
            .map(|s| text[..s.start.min(text.len())].lines().count().max(1))
            .unwrap_or(0);
        at(file, line, e.message())
    })?;
    let mut warn = Vec::new();
    let line = |section: Option<&str>, key: &str| line_of(text, section, key);
    let name = doc
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("{file}: no name"))?
        .to_string();
    for k in doc.keys() {
        if !["name", "base", "bands", "band", "deck", "mixer", "option"].contains(&k.as_str()) {
            warn.push(at(file, line(None, k), &format!("unknown field {k}")));
        }
    }

    let base = match doc.get("base").and_then(|v| v.as_str()) {
        Some(b) if LAYOUT_BASES.iter().any(|(n, _)| *n == b) => b.to_string(),
        Some(b) => {
            warn.push(at(
                file,
                line(None, "base"),
                &format!(
                    "base \"{b}\" is not {}; using 2-deck",
                    names(&LAYOUT_BASES.map(|b| b.0))
                ),
            ));
            "2-deck".into()
        }
        None => {
            warn.push(at(file, 0, "no base; using 2-deck"));
            "2-deck".into()
        }
    };

    let mut bands = Vec::new();
    for b in strings(&doc, "bands", file, line(None, "bands"), &mut warn) {
        if !LAYOUT_BANDS.contains(&b.as_str()) {
            warn.push(at(
                file,
                line(None, "bands"),
                &format!("unknown band {b} ({})", names(&LAYOUT_BANDS)),
            ));
        } else if bands.contains(&b) {
            warn.push(at(
                file,
                line(None, "bands"),
                &format!("band {b} is listed twice"),
            ));
        } else {
            bands.push(b);
        }
    }

    let mut band = Vec::new();
    if let Some(t) = doc.get("band").and_then(|v| v.as_table()) {
        for (b, v) in t {
            let section = format!("band.{b}");
            let l = |k: &str| line_of(text, Some(&section), k).max(header_line(text, &section));
            if !LAYOUT_BANDS.contains(&b.as_str()) {
                warn.push(at(
                    file,
                    header_line(text, &section),
                    &format!("unknown band {b}"),
                ));
                continue;
            }
            let Some(v) = v.as_table() else { continue };
            let mut s = BandSettings::default();
            for (k, val) in v {
                match (k.as_str(), val) {
                    ("show", toml::Value::Boolean(on)) => s.show = Some(*on),
                    ("height", toml::Value::String(h)) if BAND_HEIGHTS.contains(&h.as_str()) => {
                        if b != "waveforms" {
                            warn.push(at(file, l(k), "height is only read for waveforms so far"));
                        }
                        s.height = Some(h.clone());
                    }
                    ("height", _) => warn.push(at(
                        file,
                        l(k),
                        &format!("height is one of {}", names(&BAND_HEIGHTS)),
                    )),
                    ("slots", toml::Value::Integer(n))
                        if b == "sampler" && (*n == 8 || *n == 16) =>
                    {
                        s.slots = Some(*n)
                    }
                    ("slots", _) if b == "sampler" => warn.push(at(file, l(k), "slots is 8 or 16")),
                    ("show", _) => warn.push(at(file, l(k), "show is true or false")),
                    _ => warn.push(at(file, l(k), &format!("unknown field {k} for band {b}"))),
                }
            }
            band.push((b.clone(), s));
        }
    }

    let mut deck = DeckStyle::default();
    if let Some(t) = doc.get("deck").and_then(|v| v.as_table()) {
        for (k, val) in t {
            let l = line(Some("deck"), k);
            if let Some((_, words)) = DECK_CHOICES.iter().find(|(n, _)| n == k) {
                match val.as_str() {
                    Some(w) if words.contains(&w) => {
                        let w = Some(w.to_string());
                        match k.as_str() {
                            "pads" => deck.pads = w,
                            "transport" => deck.transport = w,
                            _ => deck.tempo = w,
                        }
                    }
                    _ => warn.push(at(file, l, &format!("{k} is one of {}", names(words)))),
                }
            } else if DECK_SWITCHES.contains(&k.as_str()) {
                match val.as_bool() {
                    Some(on) if k == "pad-times" => deck.pad_times = Some(on),
                    Some(on) => deck.jog_bpm = Some(on),
                    None => warn.push(at(file, l, &format!("{k} is true or false"))),
                }
            } else if k == "canvas" {
                match val.as_table() {
                    Some(c) => {
                        let at = |l: usize, m: &str| at(file, l, m);
                        deck.canvas = crate::canvas::read_canvas(c, &base, text, &mut warn, &at);
                    }
                    None => warn.push(at(file, l, "canvas is a [deck.canvas] table")),
                }
            } else if k == "header" {
                let mut header = Vec::new();
                for h in strings(t, "header", file, l, &mut warn) {
                    if DECK_HEADER.contains(&h.as_str()) {
                        header.push(h);
                    } else {
                        warn.push(at(
                            file,
                            l,
                            &format!("unknown header button {h} ({})", names(&DECK_HEADER)),
                        ));
                    }
                }
                deck.header = Some(header);
            } else {
                warn.push(at(file, l, &format!("unknown field {k} in [deck]")));
            }
        }
    }

    let mut mixer_knobs = None;
    if let Some(t) = doc.get("mixer").and_then(|v| v.as_table()) {
        for k in t.keys().filter(|k| *k != "knobs") {
            warn.push(at(
                file,
                line(Some("mixer"), k),
                &format!("unknown field {k} in [mixer]"),
            ));
        }
        if t.contains_key("knobs") {
            let l = line(Some("mixer"), "knobs");
            let mut knobs = Vec::new();
            for k in strings(t, "knobs", file, l, &mut warn) {
                if MIXER_KNOBS.contains(&k.as_str()) && !knobs.contains(&k) {
                    knobs.push(k);
                } else {
                    warn.push(at(
                        file,
                        l,
                        &format!("unknown or repeated knob row {k} ({})", names(&MIXER_KNOBS)),
                    ));
                }
            }
            mixer_knobs = Some(knobs);
        }
    }

    let options = read_options(&doc, file, text, &mut warn);
    Ok((
        SkinLayout {
            file: file.to_string(),
            name,
            base,
            bands,
            band,
            deck,
            mixer_knobs,
            options,
        },
        warn,
    ))
}

/// The `[[option]]` entries.
fn read_options(
    doc: &toml::Table,
    file: &str,
    text: &str,
    warn: &mut Vec<String>,
) -> Vec<LayoutOption> {
    let mut out: Vec<LayoutOption> = Vec::new();
    let Some(list) = doc.get("option").and_then(|v| v.as_array()) else {
        return out;
    };
    // `[[option]]` headers, in order, for line numbers.
    let headers: Vec<usize> = text
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim() == "[[option]]")
        .map(|(i, _)| i + 1)
        .collect();
    for (i, o) in list.iter().enumerate() {
        let l = headers.get(i).copied().unwrap_or(0);
        let Some(o) = o.as_table() else { continue };
        let s = |k: &str| o.get(k).and_then(|v| v.as_str()).map(str::to_string);
        let (Some(id), Some(label), Some(controls)) = (s("id"), s("label"), s("controls")) else {
            warn.push(at(file, l, "an option needs id, label and controls"));
            continue;
        };
        if out.iter().any(|x| x.id == id) {
            warn.push(at(file, l, &format!("option {id} is listed twice")));
            continue;
        }
        let kind = s("kind").unwrap_or_else(|| "switch".into());
        let Some(fits) = control_kind(&controls) else {
            warn.push(at(
                file,
                l,
                &format!("option {id}: can't control {controls}"),
            ));
            continue;
        };
        if kind != "switch" && kind != "choice" {
            warn.push(at(
                file,
                l,
                &format!("option {id}: kind is switch or choice"),
            ));
            continue;
        }
        if kind != fits {
            warn.push(at(
                file,
                l,
                &format!("option {id}: {controls} needs kind = \"{fits}\""),
            ));
            continue;
        }
        let choices: Vec<String> = o
            .get("choices")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| match v {
                        toml::Value::String(s) => Some(s.clone()),
                        toml::Value::Integer(n) => Some(n.to_string()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let default = match o.get("default") {
            Some(toml::Value::Boolean(b)) => b.to_string(),
            Some(toml::Value::String(s)) => s.clone(),
            Some(toml::Value::Integer(n)) => n.to_string(),
            _ if kind == "switch" => "true".into(),
            _ => choices.first().cloned().unwrap_or_default(),
        };
        let allowed = allowed_choices(&controls);
        if let Some(bad) = choices.iter().find(|c| !allowed.contains(&c.as_str())) {
            warn.push(at(
                file,
                l,
                &format!("option {id}: {bad} isn't one of {}", names(&allowed)),
            ));
            continue;
        }
        if kind == "choice" && (choices.is_empty() || !choices.contains(&default)) {
            warn.push(at(
                file,
                l,
                &format!("option {id}: default must be one of choices"),
            ));
            continue;
        }
        if kind == "switch" && default != "true" && default != "false" {
            warn.push(at(
                file,
                l,
                &format!("option {id}: default is true or false"),
            ));
            continue;
        }
        out.push(LayoutOption {
            id,
            label,
            kind,
            default,
            choices,
            controls,
        });
    }
    out
}

/// A list of strings at `key`, warning about anything else.
fn strings(
    t: &toml::Table,
    key: &str,
    file: &str,
    line: usize,
    warn: &mut Vec<String>,
) -> Vec<String> {
    match t.get(key) {
        None => Vec::new(),
        Some(toml::Value::Array(a)) => a
            .iter()
            .filter_map(|v| {
                let s = v.as_str().map(str::to_string);
                if s.is_none() {
                    warn.push(at(file, line, &format!("{key} holds names in quotes")));
                }
                s
            })
            .collect(),
        Some(_) => {
            warn.push(at(
                file,
                line,
                &format!("{key} is a list, such as [\"a\", \"b\"]"),
            ));
            Vec::new()
        }
    }
}

/// The line of a `[section]` header (also `[a.b]`), or 0.
fn header_line(text: &str, section: &str) -> usize {
    text.lines()
        .position(|l| {
            l.trim()
                .strip_prefix('[')
                .and_then(|h| h.strip_suffix(']'))
                .is_some_and(|h| h.trim() == section)
        })
        .map_or(0, |i| i + 1)
}

fn names(list: &[&str]) -> String {
    list.join(", ")
}

fn at(file: &str, line: usize, msg: &str) -> String {
    if line > 0 {
        format!("{file}:{line}: {msg}")
    } else {
        format!("{file}: {msg}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"name = "Performance"
base = "2-deck"
bands = ["top-bar", "fx-bar", "waveforms", "decks", "sampler", "library"]

[band.fx-bar]
show = false
[band.waveforms]
height = "large"
[band.sampler]
slots = 16

[deck]
header = ["key-sync", "beat-sync", "master"]
pads = "bars"
pad-times = false
transport = "rings"
jog-bpm = true
tempo = "beside-jog"

[mixer]
knobs = ["trim", "high", "mid", "low", "filter"]

[[option]]
id = "sampler"
label = "Sampler strip"
kind = "switch"
default = true
controls = "band.sampler.show"
"#;

    #[test]
    fn reads_the_design_sample() {
        let (l, w) = parse_layout("layouts/performance.toml", SAMPLE).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(l.name, "Performance");
        assert_eq!(l.base_layout(), 0);
        assert_eq!(l.bands[1], "fx-bar");
        assert_eq!(l.band("fx-bar").unwrap().show, Some(false));
        assert_eq!(
            l.band("waveforms").unwrap().height.as_deref(),
            Some("large")
        );
        assert_eq!(l.band("sampler").unwrap().slots, Some(16));
        assert_eq!(l.deck.pads.as_deref(), Some("bars"));
        assert_eq!(l.deck.pad_times, Some(false));
        assert_eq!(l.deck.tempo.as_deref(), Some("beside-jog"));
        assert_eq!(l.mixer_knobs.as_ref().unwrap().len(), 5);
        assert_eq!(l.options[0].controls, "band.sampler.show");
        assert_eq!(l.options[0].default, "true");
    }

    #[test]
    fn tempo_takes_the_range_style() {
        let text = "name = \"X\"\nbase = \"2-deck\"\n[deck]\ntempo = \"edge-range\"\n";
        let (l, w) = parse_layout("layouts/x.toml", text).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(l.deck.tempo.as_deref(), Some("edge-range"));
    }

    #[test]
    fn unknown_band_warns_with_its_line_and_still_loads() {
        let text = "name = \"X\"\nbase = \"2-deck\"\nbands = [\"lights\", \"decks\"]\n";
        let (l, w) = parse_layout("layouts/x.toml", text).unwrap();
        assert_eq!(l.bands, vec!["decks"]);
        assert!(
            w[0].starts_with("layouts/x.toml:3: unknown band lights"),
            "{w:?}"
        );
    }

    #[test]
    fn bad_values_fall_back_with_warnings() {
        let text = "name = \"X\"\nbase = \"6-deck\"\n[deck]\npads = \"dots\"\nspin = 1\n[[option]]\nid = \"a\"\nlabel = \"A\"\nkind = \"switch\"\ncontrols = \"deck.pads\"\n";
        let (l, w) = parse_layout("layouts/x.toml", text).unwrap();
        assert_eq!(l.base, "2-deck");
        assert_eq!(l.deck.pads, None);
        assert!(l.options.is_empty());
        assert!(w.iter().any(|m| m.contains(":2: base \"6-deck\"")), "{w:?}");
        assert!(
            w.iter()
                .any(|m| m.contains(":4: pads is one of tiles, bars")),
            "{w:?}"
        );
        assert!(
            w.iter()
                .any(|m| m.contains(":5: unknown field spin in [deck]")),
            "{w:?}"
        );
        assert!(
            w.iter()
                .any(|m| m.contains(":6: option a: deck.pads needs kind = \"choice\"")),
            "{w:?}"
        );
    }

    #[test]
    fn no_name_is_an_error() {
        assert!(parse_layout("layouts/x.toml", "base = \"lite\"").is_err());
        assert!(parse_layout("layouts/x.toml", "name = ").is_err());
    }

    #[test]
    fn options_set_what_they_control() {
        let text = format!(
            "{SAMPLE}\n[[option]]\nid = \"pads\"\nlabel = \"Pads\"\nkind = \"choice\"\nchoices = [\"tiles\", \"bars\"]\ndefault = \"bars\"\ncontrols = \"deck.pads\"\n\n[[option]]\nid = \"wave\"\nlabel = \"Waveforms\"\nkind = \"choice\"\nchoices = [\"medium\", \"huge\"]\ncontrols = \"band.waveforms.height\"\n"
        );
        let (l, w) = parse_layout("layouts/p.toml", &text).unwrap();
        assert_eq!(l.options.len(), 2, "{w:?}");
        assert!(w[0].contains("option wave: huge isn't one of"), "{w:?}");
        // Defaults.
        let d = l.with_options(|_| None);
        assert_eq!(d.band("sampler").unwrap().show, Some(true));
        assert_eq!(d.deck.pads.as_deref(), Some("bars"));
        // The DJ's picks; a value not offered is the default.
        let p = l.with_options(|id| match id {
            "sampler" => Some("false".into()),
            "pads" => Some("dots".into()),
            _ => None,
        });
        assert_eq!(p.band("sampler").unwrap().show, Some(false));
        assert_eq!(p.deck.pads.as_deref(), Some("bars"));
        let t = l.with_options(|id| (id == "pads").then(|| "tiles".into()));
        assert_eq!(t.deck.pads.as_deref(), Some("tiles"));
    }
}

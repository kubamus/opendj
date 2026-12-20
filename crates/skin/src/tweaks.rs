//! My tweaks (add-skin-format 2.3): `Skins/my-tweaks.toml`, the DJ's own
//! changes over whichever skin is in use. `[all]` applies to every skin and
//! `["<skin id>"]` (or `[builtin]`) to one; each holds `[base-colors]`,
//! `[colors]` and `[style]` like a scheme, plus four sliders:
//!
//! ```toml
//! [all]
//! brightness = 0.1      # -1..1
//! contrast = 0          # -1..1
//! tint-hue = 210        # degrees
//! tint-amount = 0.3     # 0..1
//! [all.base-colors]
//! accent = "#5aa0ff"
//! ["io.github.someone.midnight".colors]
//! text = "#ffffff"
//! ```
//!
//! A value set to `"default"` (or left out) goes back to the skin's. A
//! skin's section wins over `[all]`. The sliders change the final colours,
//! except the deck, cue and waveform colours, which only follow brightness.

use crate::{parse_scheme, Overrides};
use slint::Color;
use std::collections::BTreeMap;

/// The id of the built-in look's section.
pub const BUILTIN_ID: &str = "builtin";

/// One section of the tweaks file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tweak {
    pub over: Overrides,
    pub brightness: f32,
    pub contrast: f32,
    pub tint_hue: f32,
    pub tint_amount: f32,
}

impl PartialEq for Overrides {
    fn eq(&self, other: &Self) -> bool {
        self.base == other.base
            && self.colors == other.colors
            && self.style == other.style
            && self.waveform == other.waveform
    }
}

impl Tweak {
    /// No change at all.
    pub fn is_empty(&self) -> bool {
        *self == Tweak::default()
    }

    /// `other` over this one: its values win where it sets them.
    pub fn and(&self, other: &Tweak) -> Tweak {
        let mut t = self.clone();
        t.over.base.extend(other.over.base.clone());
        t.over.colors.extend(other.over.colors.clone());
        t.over.style.extend(other.over.style.clone());
        let pick = |a: f32, b: f32| if b != 0.0 { b } else { a };
        t.brightness = pick(t.brightness, other.brightness);
        t.contrast = pick(t.contrast, other.contrast);
        if other.tint_amount != 0.0 {
            t.tint_hue = other.tint_hue;
            t.tint_amount = other.tint_amount;
        }
        t
    }

    /// The DJ's changes laid over a scheme's.
    pub fn over_scheme(&self, scheme: &Overrides) -> Overrides {
        let mut o = scheme.clone();
        o.base.extend(self.over.base.clone());
        o.colors.extend(self.over.colors.clone());
        o.style.extend(self.over.style.clone());
        o
    }
}

/// The whole file: `[all]` and one section per skin id.
#[derive(Clone, Debug, Default)]
pub struct Tweaks {
    pub all: Tweak,
    pub skins: BTreeMap<String, Tweak>,
}

impl Tweaks {
    /// What applies to a skin (`None` or [`BUILTIN_ID`] for the built-in look).
    pub fn for_skin(&self, id: Option<&str>) -> Tweak {
        let id = id.unwrap_or(BUILTIN_ID);
        match self.skins.get(id) {
            Some(t) => self.all.and(t),
            None => self.all.clone(),
        }
    }

    /// The section for `id`, or `[all]` when `None`.
    pub fn section_mut(&mut self, id: Option<&str>) -> &mut Tweak {
        match id {
            None => &mut self.all,
            Some(id) => self.skins.entry(id.to_string()).or_default(),
        }
    }
}

fn number(t: &toml::Table, k: &str, w: &mut Vec<String>) -> f32 {
    match t.get(k) {
        None => 0.0,
        Some(v) => match v.as_float().or(v.as_integer().map(|i| i as f64)) {
            Some(f) => f as f32,
            None if v.as_str() == Some("default") => 0.0,
            None => {
                w.push(format!("{k}: not a number"));
                0.0
            }
        },
    }
}

fn parse_section(t: &toml::Table, w: &mut Vec<String>) -> Tweak {
    // The colour and style tables read like a scheme's; "default" means
    // the skin's value, so it's simply left out.
    let mut scheme = toml::Table::new();
    scheme.insert("name".into(), "tweaks".into());
    for k in ["base-colors", "colors", "style"] {
        if let Some(v) = t.get(k).and_then(|v| v.as_table()) {
            let kept: toml::Table = v
                .iter()
                .filter(|(_, v)| v.as_str() != Some("default"))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            scheme.insert(k.into(), toml::Value::Table(kept));
        }
    }
    let over = match parse_scheme(&scheme.to_string(), false) {
        Ok((s, warnings)) => {
            w.extend(warnings.into_iter().map(|(_, m)| m));
            s.over
        }
        Err(e) => {
            w.push(e);
            Overrides::default()
        }
    };
    for k in t.keys() {
        if ![
            "base-colors",
            "colors",
            "style",
            "brightness",
            "contrast",
            "tint-hue",
            "tint-amount",
        ]
        .contains(&k.as_str())
        {
            w.push(format!("unknown field {k}"));
        }
    }
    Tweak {
        over,
        brightness: number(t, "brightness", w).clamp(-1.0, 1.0),
        contrast: number(t, "contrast", w).clamp(-1.0, 1.0),
        tint_hue: number(t, "tint-hue", w).rem_euclid(360.0),
        tint_amount: number(t, "tint-amount", w).clamp(0.0, 1.0),
    }
}

/// Reads a tweaks file; problems are warnings, each `section: message`.
pub fn parse_tweaks(text: &str) -> (Tweaks, Vec<String>) {
    let mut out = Tweaks::default();
    let mut warnings = Vec::new();
    let doc: toml::Table = match text.parse() {
        Ok(d) => d,
        Err(e) => {
            let e: toml::de::Error = e;
            return (out, vec![e.message().to_string()]);
        }
    };
    for (k, v) in doc {
        let Some(t) = v.as_table() else {
            warnings.push(format!("{k}: not a section"));
            continue;
        };
        let mut w = Vec::new();
        let tweak = parse_section(t, &mut w);
        warnings.extend(w.into_iter().map(|m| format!("{k}: {m}")));
        if k == "all" {
            out.all = tweak;
        } else {
            out.skins.insert(k, tweak);
        }
    }
    (out, warnings)
}

fn hex(c: Color) -> String {
    let s = format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue());
    if c.alpha() == 255 {
        s
    } else {
        format!("{s}{:02x}", c.alpha())
    }
}

/// A value as a scheme or tweaks file writes it.
pub fn value_text(v: &crate::Value) -> String {
    use crate::Value::*;
    match v {
        Color(c) => hex(*c),
        Token(n) => n.clone(),
        Tint(c) => format!("tint({})", hex(*c)),
        Mix(a, b, f) => format!("mix({a}, {b}, {f})"),
        Alpha(a, f) => format!("alpha({a}, {f})"),
    }
}

fn quote(k: &str) -> String {
    if k.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        k.to_string()
    } else {
        format!("\"{}\"", k.replace('"', "\\\""))
    }
}

/// The file's text, in a steady order; empty sections are left out.
pub fn tweaks_text(t: &Tweaks) -> String {
    let mut out = String::from(
        "# My tweaks: your own changes over the skin in use (Settings › Appearance).\n\
         # [all] applies to every skin, a section named after a skin's id to that one.\n",
    );
    let sections = std::iter::once(("all".to_string(), &t.all))
        .chain(t.skins.iter().map(|(k, v)| (k.clone(), v)));
    for (name, s) in sections {
        if s.is_empty() {
            continue;
        }
        let name = quote(&name);
        out.push_str(&format!("\n[{name}]\n"));
        for (k, v) in [
            ("brightness", s.brightness),
            ("contrast", s.contrast),
            ("tint-hue", s.tint_hue),
            ("tint-amount", s.tint_amount),
        ] {
            if v != 0.0 {
                out.push_str(&format!("{k} = {}\n", (v * 1000.0).round() / 1000.0));
            }
        }
        let sorted = |m: &std::collections::HashMap<String, String>| {
            let mut v: Vec<_> = m.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            v.sort();
            v
        };
        let base: std::collections::HashMap<String, String> = s
            .over
            .base
            .iter()
            .map(|(k, c)| (k.clone(), format!("\"{}\"", hex(*c))))
            .collect();
        let colors: std::collections::HashMap<String, String> = s
            .over
            .colors
            .iter()
            .map(|(k, v)| (k.clone(), format!("\"{}\"", value_text(v))))
            .collect();
        let style: std::collections::HashMap<String, String> = s
            .over
            .style
            .iter()
            .map(|(k, v)| (k.clone(), v.to_string()))
            .collect();
        for (table, m) in [("base-colors", base), ("colors", colors), ("style", style)] {
            if m.is_empty() {
                continue;
            }
            out.push_str(&format!("[{name}.{table}]\n"));
            for (k, v) in sorted(&m) {
                out.push_str(&format!("{k} = {v}\n"));
            }
        }
    }
    out
}

/// Colours that keep their meaning: only brightness moves them.
fn keeps_hue(name: &str) -> bool {
    ["deck", "cue", "wave", "band-", "stem-", "hotcue", "led-"]
        .iter()
        .any(|p| name.starts_with(p))
}

/// The sliders applied to final colours, in [`crate::NAMES`] order.
pub fn adjust(colors: &mut [Color], t: &Tweak) {
    if t.brightness == 0.0 && t.contrast == 0.0 && t.tint_amount == 0.0 {
        return;
    }
    let (th, ta) = (t.tint_hue.to_radians(), t.tint_amount);
    for (c, name) in colors.iter_mut().zip(crate::NAMES) {
        let s = c.to_oklch();
        let mut l = s.lightness + t.brightness * 0.15;
        let (mut chroma, mut hue) = (s.chroma, s.hue);
        if !keeps_hue(name) {
            l = 0.5 + (l - 0.5) * (1.0 + t.contrast * 0.5);
            if ta > 0.0 {
                // Lean a and b towards the tint's hue.
                let h = hue.to_radians();
                let a = chroma * h.cos() + ta * 0.05 * th.cos();
                let b = chroma * h.sin() + ta * 0.05 * th.sin();
                chroma = (a * a + b * b).sqrt();
                hue = b.atan2(a).to_degrees().rem_euclid(360.0);
            }
        }
        *c = Color::from_oklch(l.clamp(0.0, 1.0), chroma, hue, s.alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r##"
[all]
brightness = 0.2
[all.base-colors]
accent = "#5aa0ff"
["test.ember"]
contrast = 0.5
["test.ember".colors]
text = "#ffffff"
text-dim = "default"
["test.ember".style]
roundness = 0
"##;

    #[test]
    fn reads_and_writes_back() {
        let (t, w) = parse_tweaks(FILE);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(t.all.brightness, 0.2);
        let ember = t.for_skin(Some("test.ember"));
        assert_eq!(ember.brightness, 0.2);
        assert_eq!(ember.contrast, 0.5);
        assert!(ember.over.base.contains_key("accent"));
        assert_eq!(ember.over.colors.len(), 1);
        assert_eq!(ember.over.style["roundness"], 0.0);
        assert_eq!(t.for_skin(None).contrast, 0.0);
        let (again, w) = parse_tweaks(&tweaks_text(&t));
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(again.all, t.all);
        assert_eq!(again.skins, t.skins);
    }

    #[test]
    fn sliders_leave_deck_colours_hue() {
        let mut colors = crate::resolve(crate::builtin(), false, crate::LILAC);
        let before = colors.clone();
        let t = Tweak {
            tint_hue: 30.0,
            tint_amount: 1.0,
            ..Default::default()
        };
        adjust(&mut colors, &t);
        let i = |n: &str| crate::NAMES.iter().position(|x| *x == n).unwrap();
        assert_eq!(colors[i("deck1")], before[i("deck1")]);
        assert_ne!(colors[i("panel")], before[i("panel")]);
        let mut same = before.clone();
        adjust(&mut same, &Tweak::default());
        assert_eq!(same, before);
    }
}

//! Base colours (add-skin-format 1.3): about 17 colours a scheme can set,
//! from which every other token follows.
//!
//! Each token that is a plain colour in the table follows one base: the
//! base nearest to it in the built-in look (greys by lightness, colours by
//! hue). When a scheme moves that base, the token moves by the same step in
//! OKLCH: lightness by the base's change, chroma and hue as the base's. A
//! token whose base keeps its built-in value comes back exactly as built
//! in, so Dark and Light don't change by a pixel. Tokens written as another
//! token, `mix` or `alpha` are worked out again from the moved values; the
//! accent's shades already follow the accent through `tint`.

use crate::{eval_token, Palette, Token, Value, NAMES};
use slint::Color;
use std::collections::HashMap;

/// A base colour's name in a scheme, and the token it sets.
pub const BASES: [(&str, &str); 17] = [
    ("background", "background"),
    ("panel", "panel"),
    ("raised", "panel-raised"),
    ("line", "border"),
    ("text", "text"),
    ("muted-text", "text-dim"),
    ("accent", "accent"),
    ("selection", "selection"),
    ("cue", "cue"),
    ("deck-1", "deck1"),
    ("deck-2", "deck2"),
    ("deck-3", "deck3"),
    ("deck-4", "deck4"),
    ("good", "health-clear"),
    ("warning", "health-check"),
    ("danger", "danger"),
    ("waveform-bg", "wave-well"),
];

/// Bases that greys follow, by lightness.
const NEUTRAL: [&str; 7] = [
    "background",
    "panel",
    "raised",
    "line",
    "text",
    "muted-text",
    "waveform-bg",
];
/// Bases that colours follow, by hue (the accent's shades follow it already).
const CHROMATIC: [&str; 8] = [
    "cue", "deck-1", "deck-2", "deck-3", "deck-4", "good", "warning", "danger",
];

/// Colours with a fixed meaning that no base moves: the waveform bands,
/// stem colours, controller light swatches, the instrument scope and
/// Settings' pictures.
fn fixed(name: &str) -> bool {
    [
        "band-",
        "stem-",
        "led-",
        "scope-",
        "track-color-picture",
        "key-up",
        "key-down",
        "piano-key",
    ]
    .iter()
    .any(|p| name.starts_with(p))
}

/// What a scheme changes: base colours by base name, tokens by name, and
/// style values by name.
#[derive(Clone, Debug, Default)]
pub struct Overrides {
    pub base: HashMap<String, Color>,
    pub colors: HashMap<String, Value>,
    pub style: HashMap<String, f32>,
    /// The waveforms' band colours (`[waveform]`: `low`, `mid`, `high`),
    /// offered as the Wave menu's Skin palette.
    pub waveform: HashMap<String, Color>,
}

/// Chroma under this reads as grey.
const GREY: f32 = 0.04;

/// Which base a built-in colour follows, if any.
fn follows(
    name: &str,
    c: Color,
    builtin: &HashMap<&str, Color>,
    bases: &[(&'static str, &'static str)],
) -> Option<&'static str> {
    if fixed(name) {
        return None;
    }
    // A base's own token follows that base only, so an unset base (say
    // danger) keeps its colour when a nearby one (deck 2) moves.
    if let Some((b, _)) = bases.iter().find(|(_, t)| *t == name) {
        return Some(b);
    }
    let s = c.to_oklch();
    // Pure black or white veils (shadows, scrims, highlights) stay as they are.
    if c.alpha() < 255 && s.chroma < 0.01 && (s.lightness < 0.02 || s.lightness > 0.98) {
        return None;
    }
    let base_of = |b: &str| {
        bases
            .iter()
            .find(|(n, _)| *n == b)
            .map(|(_, t)| builtin[*t])
    };
    let has = |b: &&&str| base_of(b).is_some();
    if s.chroma < GREY {
        NEUTRAL
            .iter()
            .filter(has)
            .min_by(|a, b| {
                let da = (base_of(a).unwrap().to_oklch().lightness - s.lightness).abs();
                let db = (base_of(b).unwrap().to_oklch().lightness - s.lightness).abs();
                da.total_cmp(&db)
            })
            .copied()
    } else {
        let hue_gap = |b: &str| {
            let h = base_of(b).unwrap().to_oklch().hue;
            let d = (h - s.hue).rem_euclid(360.0);
            d.min(360.0 - d)
        };
        CHROMATIC
            .iter()
            .filter(has)
            .filter(|b| hue_gap(b) < 30.0)
            .min_by(|a, b| hue_gap(a).total_cmp(&hue_gap(b)))
            .copied()
    }
}

/// `shade` moved as `from` moved to `to`.
pub fn shift(shade: Color, from: Color, to: Color) -> Color {
    if from == to {
        return shade;
    }
    let s = shade.to_oklch();
    let a = from.to_oklch();
    let b = to.to_oklch();
    let lightness = (s.lightness + b.lightness - a.lightness).clamp(0.0, 1.0);
    let (chroma, hue) = if a.chroma < GREY {
        // A grey base: the shade takes on the new base's colour cast.
        (
            (s.chroma + b.chroma - a.chroma).max(0.0),
            if s.chroma < GREY { b.hue } else { s.hue },
        )
    } else {
        (
            s.chroma * (b.chroma / a.chroma).min(1.6),
            s.hue + b.hue - a.hue,
        )
    };
    Color::from_oklch(lightness, chroma, hue.rem_euclid(360.0), s.alpha)
}

/// Every openDJ token for an appearance, accent and a scheme's changes,
/// in [`NAMES`] order. With no changes this is [`crate::resolve`].
pub fn resolve_with(
    table: &HashMap<String, Token>,
    light: bool,
    accent: Color,
    over: &Overrides,
) -> Vec<Color> {
    resolve_parts(table, &NAMES, &BASES, light, accent, over)
}

/// Every token of an app ([`crate::palette`]) for an appearance, accent and
/// a scheme's changes, in the palette's `names` order.
pub fn resolve_in(p: &Palette, light: bool, accent: Color, over: &Overrides) -> Vec<Color> {
    resolve_parts(p.table, p.names, p.bases, light, accent, over)
}

fn resolve_parts(
    table: &HashMap<String, Token>,
    names: &[&'static str],
    bases: &[(&'static str, &'static str)],
    light: bool,
    accent: Color,
    over: &Overrides,
) -> Vec<Color> {
    // A scheme's accent is the accent: every lilac shade follows it.
    let accent = over.base.get("accent").copied().unwrap_or(accent);
    let mut memo = HashMap::new();
    let builtin: HashMap<&str, Color> = names
        .iter()
        .map(|n| (*n, eval_token(table, n, light, accent, &mut memo, 0)))
        .collect();
    let mut done: HashMap<&str, Color> = HashMap::new();
    names
        .iter()
        .map(|n| finish(table, bases, n, light, accent, over, &builtin, &mut done, 0))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn finish<'a>(
    table: &'a HashMap<String, Token>,
    bases: &[(&'static str, &'static str)],
    name: &'a str,
    light: bool,
    accent: Color,
    over: &'a Overrides,
    builtin: &HashMap<&'a str, Color>,
    done: &mut HashMap<&'a str, Color>,
    depth: u32,
) -> Color {
    if name == "accent" {
        return accent;
    }
    if let Some(c) = done.get(name) {
        return *c;
    }
    let magenta = Color::from_rgb_u8(255, 0, 255);
    let Some((key, t)) = table.get_key_value(name) else {
        return magenta;
    };
    if depth > 32 {
        return magenta;
    }
    let key = key.as_str();
    let get = |n: &'a str, done: &mut HashMap<&'a str, Color>| {
        finish(
            table,
            bases,
            n,
            light,
            accent,
            over,
            builtin,
            done,
            depth + 1,
        )
    };
    let base_set = bases
        .iter()
        .find(|(_, tok)| *tok == key)
        .and_then(|(b, _)| over.base.get(*b));
    let own = over.colors.get(key);
    let value = own.unwrap_or(if light { &t.light } else { &t.dark });
    let c = if let (None, Some(c)) = (own, base_set) {
        *c
    } else {
        match value {
            Value::Color(_) | Value::Tint(_) if own.is_none() => {
                let c = builtin[key];
                match follows(key, c, builtin, bases) {
                    Some(b) => {
                        let tok = bases.iter().find(|(n, _)| *n == b).unwrap().1;
                        let to = over.base.get(b).copied().unwrap_or(builtin[tok]);
                        shift(c, builtin[tok], to)
                    }
                    None => c,
                }
            }
            Value::Color(c) => *c,
            Value::Tint(c) => crate::tint(*c, accent),
            Value::Token(n) => get(n, done),
            Value::Mix(a, b, f) => get(a, done).mix(&get(b, done), *f),
            Value::Alpha(a, f) => get(a, done).with_alpha(*f),
        }
    };
    done.insert(key, c);
    c
}

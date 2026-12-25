//! openDJ skins (openspec/changes/add-skin-format).
//!
//! Every colour in the `Theme` global (crates/app/ui/theme.slint) is a token
//! listed in `tokens.toml` with its Dark and Light value. Rust resolves the
//! table for the appearance and accent in use and sets every token with
//! [`apply_theme!`]; a skin will later override tokens by name on top.

mod apply;
mod base;
mod canvas;
mod check;
mod face_colors;
mod frames;
mod icons;
mod layout;
mod pack;
mod pictures;
mod studio;
mod studio_apply;
mod style;
mod svg;
mod tweaks;

pub use base::{resolve_in, resolve_with, shift, Overrides, BASES};
pub use canvas::{CanvasPlace, DeckCanvas, CANVAS_PARTS};
pub use check::{
    contrast, line_of, low_contrast, low_contrast_in, renamed, validate, Report, CONTRAST_PAIRS,
    MAX_PREVIEW, MIN_CONTRAST, RENAMED,
};
pub use face_colors::{face_tokens, fill_tokens, token_for, DECK_TOKEN};
pub use frames::{
    button_names, frame_names, slice_of, svg_size, Art, BUTTONS, BUTTON_STATES, FRAMES, FRAMES_OVER,
};
pub use layout::{
    parse_layout, BandSettings, DeckStyle, LayoutOption, SkinLayout, BAND_HEIGHTS, DECK_HEADER,
    LAYOUT_BANDS, LAYOUT_BASES, MIXER_KNOBS,
};
pub use pack::{
    bundled, bundled_files, bundled_for, changed_at, load, load_zip_bytes, parse_scheme,
    parse_scheme_in, scan, scan_with, scheme_text, ScanCache, Scheme, Skin, EXTENSION, FACES,
    MAX_FONT, MAX_ZIP, SKIN_API, WAVEFORM_BANDS,
};
pub use pictures::{
    check_background, check_logo, Background, Fit, Logo, Where, LOGO_PLACES, MAX_BACKGROUND,
    MAX_BACKGROUND_SIZE, MAX_LOGO, MAX_LOGO_SIZE, PANEL_SEE_THROUGH,
};
pub use style::{builtin_style, parse_style, resolve_style, STYLE_NAMES};
pub use tweaks::{adjust, parse_tweaks, tweaks_text, value_text, Tweak, Tweaks, BUILTIN_ID};

pub use apply::NAMES;
pub use icons::ICON_NAMES;
use slint::Color;
use std::collections::HashMap;
pub use studio::{studio_table, STUDIO_BASES, STUDIO_CONTRAST_PAIRS, STUDIO_NAMES};
pub use svg::{check_svg, MAX_ICON};

/// One app's tokens: openDJ's or openDJ Studio's. Skins say which with
/// `app` in skin.toml.
pub struct Palette {
    /// `opendj` or `studio`.
    pub app: &'static str,
    /// Every token, in the order the app's setter macro sets them.
    pub names: &'static [&'static str],
    pub table: &'static HashMap<String, Token>,
    /// The base colours the app uses, and the token each sets.
    pub bases: &'static [(&'static str, &'static str)],
    /// Text and the background it's checked against.
    pub contrast: &'static [(&'static str, &'static str)],
    /// Whether the app has a Light appearance.
    pub light: bool,
}

/// The palette for a skin's `app`; openDJ's for any other value.
pub fn palette(app: &str) -> Palette {
    if app == "studio" {
        Palette {
            app: "studio",
            names: &STUDIO_NAMES,
            table: studio_table(),
            bases: &STUDIO_BASES,
            contrast: &STUDIO_CONTRAST_PAIRS,
            light: false,
        }
    } else {
        Palette {
            app: "opendj",
            names: &NAMES,
            table: builtin(),
            bases: &BASES,
            contrast: &CONTRAST_PAIRS,
            light: true,
        }
    }
}

/// The accent the built-in skin is drawn around, Electric Lilac.
pub const LILAC: Color = Color::from_rgb_u8(0xb6, 0x9c, 0xff);

/// A token's value: a colour, another token, or a colour worked out from them.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Color(Color),
    /// Another token by name, or `accent`.
    Token(String),
    /// A lilac shade moved onto the accent (see [`tint`]).
    Tint(Color),
    /// Slint's `a.mix(b, f)`: `f` of `a`, the rest `b`.
    Mix(String, String, f32),
    /// A token with its alpha replaced.
    Alpha(String, f32),
}

/// One token's Dark and Light values.
#[derive(Clone, Debug)]
pub struct Token {
    pub dark: Value,
    pub light: Value,
}

/// The built-in token table, `tokens.toml`.
pub fn builtin() -> &'static HashMap<String, Token> {
    static TABLE: std::sync::OnceLock<HashMap<String, Token>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| parse_table(include_str!("../tokens.toml")).expect("tokens.toml"))
}

/// Reads a token table: `[name]` sections with `dark` and `light` values.
pub fn parse_table(text: &str) -> Result<HashMap<String, Token>, String> {
    let doc: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    let mut out = HashMap::new();
    for (name, v) in doc {
        let t = v.as_table().ok_or_else(|| format!("{name}: not a table"))?;
        let get = |k: &str| -> Result<Value, String> {
            let s = t
                .get(k)
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("{name}: no {k} value"))?;
            parse_value(s).ok_or_else(|| format!("{name}: can't read {k} = \"{s}\""))
        };
        out.insert(
            name.clone(),
            Token {
                dark: get("dark")?,
                light: get("light")?,
            },
        );
    }
    Ok(out)
}

/// `#rrggbb` or `#rrggbbaa`.
pub fn parse_color(s: &str) -> Option<Color> {
    let h = s.trim().strip_prefix('#')?;
    if !(h.len() == 6 || h.len() == 8) || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(if h.len() == 6 {
        Color::from_argb_u8(255, (v >> 16) as u8, (v >> 8) as u8, v as u8)
    } else {
        Color::from_argb_u8(v as u8, (v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8)
    })
}

fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// A value as written in a token table or scheme.
pub fn parse_value(s: &str) -> Option<Value> {
    let s = s.trim();
    if s.starts_with('#') {
        return parse_color(s).map(Value::Color);
    }
    let call = |f: &str| -> Option<Vec<String>> {
        let inner = s.strip_prefix(f)?.strip_prefix('(')?.strip_suffix(')')?;
        Some(inner.split(',').map(|a| a.trim().to_string()).collect())
    };
    if let Some(a) = call("tint") {
        return match a.as_slice() {
            [c] => parse_color(c).map(Value::Tint),
            _ => None,
        };
    }
    if let Some(a) = call("mix") {
        return match a.as_slice() {
            [x, y, f] if is_name(x) && is_name(y) => {
                f.parse().ok().map(|f| Value::Mix(x.clone(), y.clone(), f))
            }
            _ => None,
        };
    }
    if let Some(a) = call("alpha") {
        return match a.as_slice() {
            [x, f] if is_name(x) => f.parse().ok().map(|f| Value::Alpha(x.clone(), f)),
            _ => None,
        };
    }
    is_name(s).then(|| Value::Token(s.to_string()))
}

/// A lilac shade moved onto the accent, as `Theme.tint` did: OKLCH
/// lightness kept, chroma scaled by the accent's (at most 1.6 times), hue
/// turned by the angle from lilac to the accent. Unchanged at lilac.
pub fn tint(shade: Color, accent: Color) -> Color {
    if accent == LILAC {
        return shade;
    }
    let s = shade.to_oklch();
    let a = accent.to_oklch();
    let base = LILAC.to_oklch();
    let scale = if base.chroma > 0.0 {
        (a.chroma / base.chroma).min(1.6)
    } else {
        1.0
    };
    Color::from_oklch(
        s.lightness,
        s.chroma * scale,
        s.hue + a.hue - base.hue,
        s.alpha,
    )
}

/// Every token's colour, in [`NAMES`] order, for an appearance and accent.
pub fn resolve(table: &HashMap<String, Token>, light: bool, accent: Color) -> Vec<Color> {
    let mut memo: HashMap<&str, Color> = HashMap::new();
    NAMES
        .iter()
        .map(|n| eval_token(table, n, light, accent, &mut memo, 0))
        .collect()
}

pub(crate) fn eval_token<'a>(
    table: &'a HashMap<String, Token>,
    name: &'a str,
    light: bool,
    accent: Color,
    memo: &mut HashMap<&'a str, Color>,
    depth: u32,
) -> Color {
    if name == "accent" {
        return accent;
    }
    if let Some(c) = memo.get(name) {
        return *c;
    }
    // A loop or a missing token draws magenta, so it shows rather than hides.
    let magenta = Color::from_rgb_u8(255, 0, 255);
    let Some((key, t)) = table.get_key_value(name) else {
        return magenta;
    };
    if depth > 32 {
        return magenta;
    }
    let v = if light { &t.light } else { &t.dark };
    let get = |n: &'a str, memo: &mut HashMap<&'a str, Color>| {
        eval_token(table, n, light, accent, memo, depth + 1)
    };
    let c = match v {
        Value::Color(c) => *c,
        Value::Tint(c) => tint(*c, accent),
        Value::Token(n) => get(n, memo),
        Value::Mix(a, b, f) => get(a, memo).mix(&get(b, memo), *f),
        Value::Alpha(a, f) => get(a, memo).with_alpha(*f),
    };
    memo.insert(key.as_str(), c);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_matches_names() {
        let t = builtin();
        assert_eq!(t.len(), NAMES.len());
        assert!(NAMES.iter().all(|n| t.contains_key(*n)));
    }

    #[test]
    fn values() {
        assert_eq!(
            parse_value("#ff000080"),
            Some(Value::Color(Color::from_argb_u8(0x80, 255, 0, 0)))
        );
        assert_eq!(
            parse_value("tint(#151329)"),
            Some(Value::Tint(Color::from_rgb_u8(0x15, 0x13, 0x29)))
        );
        assert_eq!(
            parse_value("mix(pill, accent, 0.9)"),
            Some(Value::Mix("pill".into(), "accent".into(), 0.9))
        );
        assert_eq!(
            parse_value("alpha(accent, 0.3)"),
            Some(Value::Alpha("accent".into(), 0.3))
        );
        assert_eq!(parse_value("panel"), Some(Value::Token("panel".into())));
        assert_eq!(parse_value("#12345"), None);
        assert_eq!(parse_value("mix(a, b)"), None);
    }

    #[test]
    fn no_changes_is_builtin() {
        let t = builtin();
        for light in [false, true] {
            let a = resolve(t, light, LILAC);
            let b = resolve_with(t, light, LILAC, &Overrides::default());
            assert_eq!(a, b);
        }
    }

    #[test]
    fn greys_follow_the_panel() {
        let t = builtin();
        let idx = |n: &str| NAMES.iter().position(|x| *x == n).unwrap();
        let before = resolve(t, false, LILAC);
        let mut over = Overrides::default();
        // A navy panel and raised: greys near them take on their colour,
        // text stays put.
        over.base
            .insert("panel".into(), Color::from_rgb_u8(0x15, 0x1a, 0x26));
        over.base
            .insert("raised".into(), Color::from_rgb_u8(0x1d, 0x23, 0x33));
        let after = resolve_with(t, false, LILAC, &over);
        assert_eq!(after[idx("panel")], Color::from_rgb_u8(0x15, 0x1a, 0x26));
        assert_ne!(after[idx("card")], before[idx("card")]);
        assert!(after[idx("card")].to_oklch().chroma > 0.02);
        assert_eq!(after[idx("text")], before[idx("text")]);
        assert_eq!(after[idx("deck1")], before[idx("deck1")]);
        // Fixed meanings never move.
        assert_eq!(after[idx("led-red")], before[idx("led-red")]);
    }

    #[test]
    fn scheme_accent_and_token() {
        let t = builtin();
        let idx = |n: &str| NAMES.iter().position(|x| *x == n).unwrap();
        let blue = Color::from_rgb_u8(0x5a, 0xa0, 0xff);
        let mut over = Overrides::default();
        over.base.insert("accent".into(), blue);
        over.colors
            .insert("text".into(), Value::Color(Color::from_rgb_u8(1, 2, 3)));
        let got = resolve_with(t, false, LILAC, &over);
        assert_eq!(got, {
            let mut want = resolve(t, false, blue);
            want[idx("text")] = Color::from_rgb_u8(1, 2, 3);
            // Tokens written as `text` follow it.
            for (i, n) in NAMES.iter().enumerate() {
                if t[*n].dark == Value::Token("text".into()) {
                    want[i] = Color::from_rgb_u8(1, 2, 3);
                }
            }
            want
        });
    }

    #[test]
    fn theme_slint_in_step() {
        // The generator keeps theme.slint's defaults and apply.rs in step
        // with tokens.toml; every name must be an `in property` there.
        let theme = include_str!("../../app/ui/theme.slint");
        for n in NAMES {
            assert!(
                theme.contains(&format!("in property <color> {n}: #")),
                "theme.slint lacks {n}: run scripts/skin_tokens.py"
            );
        }
    }

    #[test]
    fn icons_in_step() {
        // scripts/skin_icons.py lists every file in crates/app/ui/icons.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/ui/icons");
        let mut files: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .to_str()?
                    .strip_suffix(".svg")
                    .map(String::from)
            })
            .collect();
        files.sort();
        assert_eq!(files, ICON_NAMES, "run scripts/skin_icons.py");
    }
}

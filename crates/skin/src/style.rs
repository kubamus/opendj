//! Style values (add-skin-format 1.4): corner radii, arc and ring widths,
//! the glow and font size steps, from `style.toml`. A pill's fill is its
//! colour (`pill`, `pill-hover`), so a skin wanting outlined pills sets
//! those transparent.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Every style value, in the order `apply_style!` sets them.
pub const STYLE_NAMES: [&str; 11] = [
    "radius",
    "pad-radius",
    "small-radius",
    "roundness",
    "arc-width",
    "ring-width",
    "glow-blur",
    "font-small",
    "font-normal",
    "font-large",
    "font-xl",
];

/// The built-in style values, by name.
pub fn builtin_style() -> &'static HashMap<String, f32> {
    static STYLE: OnceLock<HashMap<String, f32>> = OnceLock::new();
    STYLE.get_or_init(|| {
        parse_style(include_str!("../style.toml")).expect("built-in style.toml is valid")
    })
}

/// A `[style]` table: names to numbers.
pub fn parse_style(text: &str) -> Result<HashMap<String, f32>, String> {
    let table: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    table
        .into_iter()
        .map(|(k, v)| {
            let n = match v {
                toml::Value::Integer(i) => i as f32,
                toml::Value::Float(f) => f as f32,
                other => return Err(format!("{k}: expected a number, found {other}")),
            };
            Ok((k, n))
        })
        .collect()
}

/// Every style value in [`STYLE_NAMES`] order, with a scheme's changes.
/// Lengths can't go below 0.
pub fn resolve_style(over: &HashMap<String, f32>) -> Vec<f32> {
    let base = builtin_style();
    STYLE_NAMES
        .iter()
        .map(|n| over.get(*n).copied().unwrap_or(base[*n]).max(0.0))
        .collect()
}

/// Sets every style value on a Slint `Theme` global from numbers in
/// [`STYLE_NAMES`] order.
#[macro_export]
macro_rules! apply_style {
    ($theme:expr, $values:expr) => {{
        let t = &$theme;
        let v = &$values;
        t.set_radius(v[0]);
        t.set_pad_radius(v[1]);
        t.set_small_radius(v[2]);
        t.set_roundness(v[3]);
        t.set_arc_width(v[4]);
        t.set_ring_width(v[5]);
        t.set_glow_blur(v[6]);
        t.set_font_small(v[7]);
        t.set_font_normal(v[8]);
        t.set_font_large(v[9]);
        t.set_font_xl(v[10]);
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_names_match() {
        let mut a: Vec<_> = builtin_style().keys().cloned().collect();
        let mut b: Vec<_> = STYLE_NAMES.iter().map(|s| s.to_string()).collect();
        a.sort();
        b.sort();
        assert_eq!(a, b);
    }

    #[test]
    fn theme_defaults_match() {
        // theme.slint's defaults are what the tablet app and live preview
        // show; they must be the table's.
        let theme = include_str!("../../app/ui/theme.slint");
        for n in STYLE_NAMES {
            let v = builtin_style()[n];
            let line = theme
                .lines()
                .find(|l| {
                    l.trim_start().starts_with("in property <") && l.contains(&format!("> {n}:"))
                })
                .unwrap_or_else(|| panic!("theme.slint has no `in property` for {n}"));
            let val = line
                .split(':')
                .nth(1)
                .unwrap()
                .trim()
                .trim_end_matches(';')
                .trim_end_matches("px");
            assert_eq!(val.parse::<f32>().unwrap(), v, "{n}");
        }
    }

    #[test]
    fn overrides_apply() {
        let mut over = HashMap::new();
        over.insert("roundness".to_string(), 0.0);
        over.insert("radius".to_string(), -3.0);
        let v = resolve_style(&over);
        assert_eq!(v[3], 0.0);
        assert_eq!(v[0], 0.0);
        assert_eq!(v[8], 13.0);
    }
}

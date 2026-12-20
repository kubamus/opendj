//! openDJ Studio's tokens (openspec/changes/add-studio-skins): Studio skins
//! (`app = "studio"`) use the same format and base colours as openDJ's, over
//! Studio's own token table, `studio-tokens.toml`. Studio is Dark only.

use crate::{parse_table, Token};
use std::collections::HashMap;

pub use crate::studio_apply::STUDIO_NAMES;

/// The base colours Studio uses, and the Studio token each sets. Studio has
/// no deck colours, so `deck-1` to `deck-4` aren't here.
pub const STUDIO_BASES: [(&str, &str); 13] = [
    ("background", "bg"),
    ("panel", "panel"),
    ("raised", "panel-2"),
    ("line", "line"),
    ("text", "text"),
    ("muted-text", "dim"),
    ("accent", "accent"),
    ("selection", "select"),
    ("cue", "effect"),
    ("good", "playing"),
    ("warning", "queued"),
    ("danger", "danger"),
    ("waveform-bg", "grid-bg"),
];

/// Text checked against its background in Studio.
pub const STUDIO_CONTRAST_PAIRS: [(&str, &str); 5] = [
    ("text", "bg"),
    ("text", "panel"),
    ("text", "panel-2"),
    ("text", "slot"),
    ("on-text", "accent"),
];

/// Studio's built-in token table, `studio-tokens.toml`.
pub fn studio_table() -> &'static HashMap<String, Token> {
    static TABLE: std::sync::OnceLock<HashMap<String, Token>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        parse_table(include_str!("../studio-tokens.toml")).expect("studio-tokens.toml")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{palette, parse_scheme_in, resolve_in, Overrides, LILAC};

    #[test]
    fn the_table_matches_the_names() {
        let t = studio_table();
        assert_eq!(t.len(), STUDIO_NAMES.len());
        assert!(STUDIO_NAMES.iter().all(|n| t.contains_key(*n)));
        assert!(STUDIO_BASES.iter().all(|(_, tok)| t.contains_key(*tok)));
    }

    #[test]
    fn a_short_scheme_moves_studio() {
        let p = palette("studio");
        let before = resolve_in(&p, false, LILAC, &Overrides::default());
        let (scheme, warnings) = parse_scheme_in(
            &p,
            "name = \"T\"\n[base-colors]\nbackground = \"#20100a\"\ndeck-1 = \"#ff0000\"\n",
            false,
        )
        .unwrap();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].1.contains("doesn't use"), "{warnings:?}");
        let after = resolve_in(&p, false, LILAC, &scheme.over);
        let at = |n: &str| STUDIO_NAMES.iter().position(|x| *x == n).unwrap();
        assert_ne!(before[at("bg")], after[at("bg")]);
        // Greys near the background follow it; the piano's white keys don't.
        assert_ne!(before[at("row-alt")], after[at("row-alt")]);
        assert_eq!(before[at("piano-key-white")], after[at("piano-key-white")]);
        assert_eq!(before[at("text")], after[at("text")]);
    }

    #[test]
    fn studio_names_are_not_opendj_names() {
        let (_, w) = parse_scheme_in(
            &palette("opendj"),
            "name = \"T\"\n[colors]\nslot-hover = \"#ff0000\"\n",
            false,
        )
        .unwrap();
        assert!(w
            .iter()
            .any(|(_, m)| m.contains("unknown token slot-hover")));
    }
}

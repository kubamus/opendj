//! A skin's fonts (add-skin-assets 2.3): `[fonts] ui` for the interface
//! and `[fonts] numbers` for readouts, from the skin's `fonts/` folder.
//!
//! Fonts are registered with the same fontique collection as openDJ's own
//! (ui_font.rs), once per file. The numbers font gets digits of one width
//! the same way the interface font does (`ui_font::tabular`), under a
//! family name of its own, so times and BPMs don't jitter.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;

use read_fonts::types::NameId;
use read_fonts::FontRef;
use skrifa::MetadataProvider;

use crate::Theme;

/// The fonts openDJ draws with when the skin sets none.
const BUILT_IN_NUMBERS: &str = "Inter Tabular";

/// What a skin asks for: its id, its font files, and the families named.
#[derive(Clone, Default, PartialEq)]
pub struct Wanted {
    pub id: String,
    pub files: Vec<(String, Vec<u8>)>,
    pub ui: Option<String>,
    pub numbers: Option<String>,
}

#[derive(Default)]
struct State {
    /// The skin fonts asked for last, to skip unchanged work.
    given: Option<Wanted>,
    /// Files registered already, by skin id and file (and the numbers
    /// copy by its family), so a switch back doesn't register them again.
    registered: HashSet<String>,
    /// The interface family when no skin sets one (the system font on
    /// macOS, else the bundled one).
    default_ui: String,
    /// The families in use now: interface, numbers.
    current: Option<(String, String)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        default_ui: "Inter Tabular".into(),
        ..State::default()
    });
}

/// The interface family to go back to when a skin sets none.
pub fn set_default_ui(family: &str) {
    STATE.with_borrow_mut(|s| s.default_ui = family.to_string());
}

/// A font file's family name (the typographic one if it has one).
fn family_of(data: &[u8]) -> Option<String> {
    let font = FontRef::new(data).ok()?;
    [NameId::TYPOGRAPHIC_FAMILY_NAME, NameId::FAMILY_NAME]
        .into_iter()
        .find_map(|id| font.localized_strings(id).english_or_first())
        .map(|s| s.chars().collect())
}

/// Whether the digits 0-9 are already one width.
fn even_digits(data: &[u8]) -> bool {
    let Ok(font) = FontRef::new(data) else {
        return false;
    };
    let charmap = font.charmap();
    let metrics = font.glyph_metrics(
        skrifa::instance::Size::unscaled(),
        skrifa::instance::LocationRef::default(),
    );
    let widths: Vec<Option<f32>> = ('0'..='9')
        .map(|c| charmap.map(c).and_then(|g| metrics.advance_width(g)))
        .collect();
    widths.iter().all(|w| w.is_some() && *w == widths[0])
}

/// The skin's files of a family (any weight), by file.
fn files_of<'a>(w: &'a Wanted, family: &str) -> Vec<&'a (String, Vec<u8>)> {
    w.files
        .iter()
        .filter(|(_, d)| family_of(d).is_some_and(|f| f.eq_ignore_ascii_case(family)))
        .collect()
}

/// What's wrong with a skin's fonts, as `opendj skin validate` reports it:
/// unreadable files, and families named in `[fonts]` that no file has.
pub fn problems(w: &Wanted) -> Vec<String> {
    let mut out = Vec::new();
    for (file, data) in &w.files {
        if family_of(data).is_none() {
            out.push(format!("{file}: not a font openDJ can read"));
        }
    }
    let families: Vec<String> = w.files.iter().filter_map(|(_, d)| family_of(d)).collect();
    for (key, name) in [("ui", &w.ui), ("numbers", &w.numbers)] {
        let Some(name) = name else { continue };
        if !w.files.is_empty() && files_of(w, name).is_empty() {
            out.push(format!(
                "skin.toml: [fonts] {key} = \"{name}\" is not in fonts/ (it has: {})",
                if families.is_empty() {
                    "no fonts".to_string()
                } else {
                    families.join(", ")
                }
            ));
        }
    }
    if let Some(name) = &w.numbers {
        let files = files_of(w, name);
        if !files.is_empty()
            && files
                .iter()
                .all(|(_, d)| !even_digits(d) && crate::ui_font::tabular(d, "x").is_err())
        {
            out.push(format!(
                "skin.toml: [fonts] numbers = \"{name}\" has digits of different widths and no \
                 tabular digits, so readouts would jitter; the built-in numbers font stays"
            ));
        }
    }
    out
}

/// Registers font data with Slint's font collection once, by `key`.
fn register(registered: &mut HashSet<String>, key: String, data: Vec<u8>) -> bool {
    if registered.contains(&key) {
        return true;
    }
    use slint::fontique_011::fontique;
    let mut collection = slint::fontique_011::shared_collection();
    let ok = !collection
        .register_fonts(fontique::Blob::new(Arc::new(data)), None)
        .is_empty();
    if ok {
        registered.insert(key);
    }
    ok
}

/// Uses the skin's fonts (`None` for the built-in ones) on the main window.
pub fn set(theme: &Theme, wanted: Option<Wanted>) {
    let changed = STATE.with_borrow_mut(|s| {
        if s.given == wanted && s.current.is_some() {
            return false;
        }
        s.given = wanted.clone();
        let mut ui = s.default_ui.clone();
        let mut numbers = BUILT_IN_NUMBERS.to_string();
        if let Some(w) = &wanted {
            for p in problems(w) {
                eprintln!("skins: {p}");
            }
            if let Some(name) = &w.ui {
                let files = files_of(w, name);
                let mut ok = false;
                for (file, data) in &files {
                    ok |= register(&mut s.registered, format!("{}/{file}", w.id), data.clone());
                }
                if ok {
                    ui = family_of(&files[0].1).unwrap_or_else(|| name.clone());
                }
            }
            if let Some(name) = &w.numbers {
                let family = format!("openDJ Numbers {}", w.id);
                let mut ok = false;
                for (file, data) in files_of(w, name) {
                    let even = if even_digits(data) {
                        Some(crate::ui_font::renamed_font(data, &family))
                    } else {
                        Some(crate::ui_font::tabular(data, &family))
                    };
                    if let Some(Ok(font)) = even {
                        ok |= register(&mut s.registered, format!("{family}/{file}"), font);
                    }
                }
                if ok {
                    numbers = family;
                }
            }
        }
        s.current = Some((ui, numbers));
        true
    });
    if changed {
        paint(theme);
    }
}

/// Gives a window's `Theme` the fonts in use.
pub fn paint(theme: &Theme) {
    let Some((ui, numbers)) = STATE.with_borrow(|s| s.current.clone()) else {
        return;
    };
    theme.set_font_family(ui.into());
    theme.set_number_font(numbers.into());
}

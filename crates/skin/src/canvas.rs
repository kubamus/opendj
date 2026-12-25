//! A layout's deck canvas (add-skin-shapes 4): `[deck.canvas]` places the
//! deck's own controls freely on a background picture, in design units
//! that scale to the deck's box.
//!
//! ```toml
//! [deck.canvas]
//! size = [600, 360]
//! background = "canvas/deck.svg"
//!
//! [[deck.canvas.place]]
//! part = "jog"
//! at = [380, 40]
//! size = [200, 200]
//! ```

use crate::check::line_of;
use crate::Art;

/// The deck parts a canvas can place.
pub const CANVAS_PARTS: [&str; 10] = [
    "jog", "play", "cue", "sync", "tempo", "pads", "loop", "bpm", "key", "time",
];

/// Parts the design named that stay out of the canvas: the deck's header
/// (with its overview) keeps its row above it.
const ABOVE: [&str; 2] = ["header", "overview"];

/// The biggest design size each way, so a typo can't ask for a huge
/// background (the app draws it at twice this at most).
const MAX_SIZE: f32 = 2000.0;

/// A deck canvas: its size in design units, an optional background
/// picture and the parts on it.
#[derive(Clone, Debug, PartialEq)]
pub struct DeckCanvas {
    pub size: (f32, f32),
    /// The background's path in the skin (`canvas/deck.svg`), as written.
    pub background: Option<String>,
    /// The background, once the skin's files have been read and checked.
    pub art: Option<Art>,
    pub places: Vec<CanvasPlace>,
    /// Right-hand decks draw the canvas flipped left to right.
    pub mirror: bool,
}

/// One part on a canvas, by its top-left corner and size in design units.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasPlace {
    pub part: String,
    pub at: (f32, f32),
    pub size: (f32, f32),
}

/// Two numbers, such as `[600, 360]`.
fn pair(v: &toml::Value) -> Option<(f32, f32)> {
    let a = v.as_array()?;
    let n = |v: &toml::Value| v.as_float().or_else(|| v.as_integer().map(|i| i as f64));
    match a.as_slice() {
        [x, y] => Some((n(x)? as f32, n(y)? as f32)),
        _ => None,
    }
}

/// `[deck.canvas]` from its table; `None` when it can't be used.
/// `at(line, message)` makes a warning.
pub(crate) fn read_canvas(
    t: &toml::Table,
    base: &str,
    text: &str,
    warn: &mut Vec<String>,
    at: &dyn Fn(usize, &str) -> String,
) -> Option<DeckCanvas> {
    let line = |k: &str| line_of(text, Some("deck.canvas"), k);
    // Its `[deck.canvas]` line, else the `canvas` key's in `[deck]`.
    let header = text
        .lines()
        .position(|l| l.trim() == "[deck.canvas]")
        .map_or_else(|| line_of(text, Some("deck"), "canvas"), |i| i + 1);
    if base != "2-deck" {
        warn.push(at(
            header,
            &format!("a deck canvas is for 2-deck layouts, not {base}; skipped"),
        ));
        return None;
    }
    for k in t.keys() {
        if !["size", "background", "place", "mirror"].contains(&k.as_str()) {
            warn.push(at(
                line(k).max(header),
                &format!("unknown field {k} in [deck.canvas]"),
            ));
        }
    }
    let size = match t.get("size").map(pair) {
        Some(Some((w, h))) if w > 0.0 && h > 0.0 && w <= MAX_SIZE && h <= MAX_SIZE => (w, h),
        Some(_) => {
            warn.push(at(
                line("size"),
                &format!("size is two numbers up to {MAX_SIZE}, such as [600, 360]; the deck keeps its own look"),
            ));
            return None;
        }
        None => {
            warn.push(at(
                header,
                "a canvas needs size = [width, height]; the deck keeps its own look",
            ));
            return None;
        }
    };
    let background = match t.get("background") {
        None => None,
        Some(toml::Value::String(p)) if p.ends_with(".svg") && !p.contains("..") => Some(p.clone()),
        Some(_) => {
            warn.push(at(
                line("background"),
                "background is an SVG file in the skin, such as \"canvas/deck.svg\"",
            ));
            None
        }
    };
    let mirror = match t.get("mirror") {
        None => true,
        Some(toml::Value::Boolean(m)) => *m,
        Some(_) => {
            warn.push(at(line("mirror"), "mirror is true or false"));
            true
        }
    };
    // `[[deck.canvas.place]]` headers in order, for line numbers.
    let headers: Vec<usize> = text
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim() == "[[deck.canvas.place]]")
        .map(|(i, _)| i + 1)
        .collect();
    let mut places: Vec<CanvasPlace> = Vec::new();
    let list = match t.get("place") {
        None => &Vec::new(),
        Some(toml::Value::Array(a)) => a,
        Some(_) => {
            warn.push(at(
                header,
                "place is a list of [[deck.canvas.place]] tables",
            ));
            &Vec::new()
        }
    };
    for (i, p) in list.iter().enumerate() {
        let l = headers.get(i).copied().unwrap_or(header);
        let Some(p) = p.as_table() else { continue };
        for k in p.keys() {
            if !["part", "at", "size"].contains(&k.as_str()) {
                warn.push(at(l, &format!("unknown field {k} in a canvas place")));
            }
        }
        let Some(part) = p.get("part").and_then(|v| v.as_str()) else {
            warn.push(at(l, "a canvas place needs part"));
            continue;
        };
        if ABOVE.contains(&part) {
            warn.push(at(
                l,
                &format!("{part} stays in the deck's header above the canvas; skipped"),
            ));
            continue;
        }
        if !CANVAS_PARTS.contains(&part) {
            warn.push(at(
                l,
                &format!(
                    "a deck has no part {part} ({}); skipped",
                    CANVAS_PARTS.join(", ")
                ),
            ));
            continue;
        }
        if places.iter().any(|x| x.part == part) {
            warn.push(at(
                l,
                &format!("{part} is placed twice; the first one shows"),
            ));
            continue;
        }
        let (Some(Some(xy)), Some(Some(wh))) = (p.get("at").map(pair), p.get("size").map(pair))
        else {
            warn.push(at(
                l,
                &format!("{part}: at and size are two numbers each, such as [40, 20]; skipped"),
            ));
            continue;
        };
        if wh.0 <= 0.0 || wh.1 <= 0.0 {
            warn.push(at(
                l,
                &format!("{part}: size is more than 0 each way; skipped"),
            ));
            continue;
        }
        if xy.0 < 0.0 || xy.1 < 0.0 || xy.0 + wh.0 > size.0 || xy.1 + wh.1 > size.1 {
            warn.push(at(
                l,
                &format!(
                    "{part} reaches past the {}×{} canvas; the part outside is cut off",
                    size.0, size.1
                ),
            ));
        }
        places.push(CanvasPlace {
            part: part.to_string(),
            at: xy,
            size: wh,
        });
    }
    if places.is_empty() {
        warn.push(at(
            header,
            "a canvas places no parts; the deck keeps its own look",
        ));
        return None;
    }
    Some(DeckCanvas {
        size,
        background,
        art: None,
        places,
        mirror,
    })
}

/// Reads a canvas's background from the skin's files: a checked SVG
/// with a size. Warns and leaves it out when it can't be used.
pub(crate) fn read_background(
    canvas: &mut DeckCanvas,
    layout_file: &str,
    bytes: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    warnings: &mut Vec<String>,
) {
    let Some(path) = canvas.background.clone() else {
        return;
    };
    let Ok(svg) = bytes(&path) else {
        warnings.push(format!(
            "{layout_file}: the canvas background {path} isn't in the skin"
        ));
        return;
    };
    if let Err((line, why)) = crate::check_svg(&svg) {
        warnings.push(if line > 0 {
            format!("{path}:{line}: {why}; the canvas has no background")
        } else {
            format!("{path}: {why}; the canvas has no background")
        });
        return;
    }
    let Some(size) = crate::svg_size(&svg) else {
        warnings.push(format!(
            "{path}:1: no viewBox or width and height; the canvas has no background"
        ));
        return;
    };
    let (w, h) = canvas.size;
    if ((size.0 / size.1) / (w / h) - 1.0).abs() > 0.01 {
        warnings.push(format!(
            "{path}:1: the picture is {}×{} but the canvas is {w}×{h}; it is stretched to fit",
            size.0, size.1
        ));
    }
    // Drawn at the canvas's size, whatever units the picture uses.
    canvas.art = Some(Art {
        name: path,
        bytes: svg,
        size: canvas.size,
        slice: [0.0; 4],
    });
}

#[cfg(test)]
mod tests {
    use crate::parse_layout;

    const CANVAS: &str = r#"name = "Stage"
base = "2-deck"

[deck.canvas]
size = [600, 360]
background = "canvas/deck.svg"

[[deck.canvas.place]]
part = "jog"
at = [380, 40]
size = [200, 200]

[[deck.canvas.place]]
part = "play"
at = [400, 270]
size = [70, 70]
"#;

    #[test]
    fn reads_a_canvas() {
        let (l, w) = parse_layout("layouts/stage.toml", CANVAS).unwrap();
        assert!(w.is_empty(), "{w:?}");
        let c = l.deck.canvas.unwrap();
        assert_eq!(c.size, (600.0, 360.0));
        assert_eq!(c.background.as_deref(), Some("canvas/deck.svg"));
        assert!(c.mirror);
        assert_eq!(c.places.len(), 2);
        assert_eq!(c.places[0].part, "jog");
        assert_eq!(c.places[0].at, (380.0, 40.0));
        assert_eq!(c.places[1].size, (70.0, 70.0));
    }

    #[test]
    fn an_unknown_part_is_skipped_with_its_line() {
        let text = CANVAS.replace("part = \"play\"", "part = \"crossfader\"");
        let (l, w) = parse_layout("layouts/stage.toml", &text).unwrap();
        assert_eq!(l.deck.canvas.unwrap().places.len(), 1);
        assert!(
            w.iter().any(
                |w| w.starts_with("layouts/stage.toml:13:") && w.contains("no part crossfader")
            ),
            "{w:?}"
        );
    }

    #[test]
    fn a_part_placed_twice_keeps_the_first() {
        let text = CANVAS.replace("part = \"play\"", "part = \"jog\"");
        let (l, w) = parse_layout("layouts/stage.toml", &text).unwrap();
        let c = l.deck.canvas.unwrap();
        assert_eq!(c.places.len(), 1);
        assert_eq!(c.places[0].at, (380.0, 40.0));
        assert!(w.iter().any(|w| w.contains("jog is placed twice")), "{w:?}");
    }

    #[test]
    fn the_header_stays_above() {
        let text = CANVAS.replace("part = \"play\"", "part = \"overview\"");
        let (_, w) = parse_layout("layouts/stage.toml", &text).unwrap();
        assert!(
            w.iter()
                .any(|w| w.contains("overview stays in the deck's header")),
            "{w:?}"
        );
    }

    #[test]
    fn a_part_past_the_edge_warns_but_shows() {
        let text = CANVAS.replace("at = [400, 270]", "at = [560, 270]");
        let (l, w) = parse_layout("layouts/stage.toml", &text).unwrap();
        assert_eq!(l.deck.canvas.unwrap().places.len(), 2);
        assert!(
            w.iter()
                .any(|w| w.contains("reaches past the 600×360 canvas")),
            "{w:?}"
        );
    }

    #[test]
    fn no_size_keeps_the_deck() {
        let text = CANVAS.replace("size = [600, 360]\n", "");
        let (l, w) = parse_layout("layouts/stage.toml", &text).unwrap();
        assert!(l.deck.canvas.is_none());
        assert!(w.iter().any(|w| w.contains("needs size")), "{w:?}");
    }

    #[test]
    fn only_two_deck_layouts_take_a_canvas() {
        let text = CANVAS.replace("base = \"2-deck\"", "base = \"4-deck\"");
        let (l, w) = parse_layout("layouts/stage.toml", &text).unwrap();
        assert!(l.deck.canvas.is_none());
        assert!(
            w.iter().any(|w| w.starts_with("layouts/stage.toml:4:") && w.contains("for 2-deck layouts")),
            "{w:?}"
        );
    }

    #[test]
    fn the_background_is_drawn_at_the_canvas_size() {
        let mut c = parse_layout("layouts/stage.toml", CANVAS)
            .unwrap()
            .0
            .deck
            .canvas
            .unwrap();
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 76 26"><rect width="76" height="26"/></svg>"#;
        let mut w = Vec::new();
        super::read_background(&mut c, "layouts/stage.toml", &|_| Ok(svg.to_vec()), &mut w);
        assert_eq!(c.art.as_ref().unwrap().size, (600.0, 360.0));
        // 76×26 isn't the 600×360 canvas's shape.
        assert!(w.iter().any(|w| w.contains("stretched to fit")), "{w:?}");
    }

    #[test]
    fn mirror_can_be_off() {
        let text = CANVAS.replace("size = [600, 360]\n", "size = [600, 360]\nmirror = false\n");
        let (l, _) = parse_layout("layouts/stage.toml", &text).unwrap();
        assert!(!l.deck.canvas.unwrap().mirror);
    }
}

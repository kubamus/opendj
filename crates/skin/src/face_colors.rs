//! Colours by token in a skin's SVGs (add-skin-shapes 2.1): a face can
//! write `var(--raised)` or `var(--knob-ring)` for a colour, and openDJ
//! fills in the scheme's colour each time the scheme or accent changes, so
//! one picture follows Dark, Light and every scheme.

use slint::Color;

/// The token a face can use for its deck's colour. Faces are drawn once
/// for every deck for now, so it gives the accent.
pub const DECK_TOKEN: &str = "deck";

/// Every `var(--name)` in an SVG, with the line it is on (1-based).
pub fn face_tokens(svg: &[u8]) -> Vec<(usize, String)> {
    let text = String::from_utf8_lossy(svg);
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let mut rest = line;
        while let Some(at) = rest.find("var(--") {
            let tail = &rest[at + 6..];
            let end = tail
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .unwrap_or(tail.len());
            out.push((i + 1, tail[..end].to_string()));
            rest = &tail[end..];
        }
    }
    out
}

/// The Theme token a name in `var(--name)` stands for: a base colour's name
/// (`raised`, `muted-text` …), any Theme token, or [`DECK_TOKEN`].
pub fn token_for<'a>(names: &'a [&'a str], name: &'a str) -> Option<&'a str> {
    if name == DECK_TOKEN {
        return Some("accent");
    }
    if let Some((_, t)) = crate::BASES.iter().find(|(b, _)| *b == name) {
        return Some(t);
    }
    names.iter().find(|n| **n == name).copied()
}

/// The SVG with every `var(--name)` (and any `var(--name, fallback)`)
/// replaced by its colour from `colors` (in `names` order); unknown names
/// draw as `text`.
pub fn fill_tokens(svg: &[u8], names: &[&str], colors: &[Color]) -> Vec<u8> {
    let text = String::from_utf8_lossy(svg);
    if !text.contains("var(--") {
        return svg.to_vec();
    }
    let color_of = |token: &str| {
        names
            .iter()
            .position(|n| *n == token)
            .and_then(|i| colors.get(i).copied())
    };
    let text_color = color_of("text").unwrap_or(Color::from_rgb_u8(255, 255, 255));
    let mut out = String::with_capacity(text.len());
    let mut rest: &str = &text;
    while let Some(at) = rest.find("var(--") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 6..];
        let Some(close) = tail.find(')') else {
            out.push_str(&rest[at..]);
            rest = "";
            break;
        };
        let name = tail[..close].split(',').next().unwrap_or("").trim();
        let c = token_for(names, name)
            .and_then(color_of)
            .unwrap_or(text_color);
        out.push_str(&css(c));
        rest = &tail[close + 1..];
    }
    out.push_str(rest);
    out.into_bytes()
}

/// A colour as SVG writes it: `#rrggbb`, or `rgba(...)` when see-through.
fn css(c: Color) -> String {
    if c.alpha() == 255 {
        format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue())
    } else {
        format!(
            "rgba({},{},{},{:.3})",
            c.red(),
            c.green(),
            c.blue(),
            c.alpha() as f32 / 255.0
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 3] = ["text", "panel-raised", "accent"];

    fn colors() -> Vec<Color> {
        vec![
            Color::from_rgb_u8(0xee, 0xee, 0xee),
            Color::from_rgb_u8(0x23, 0x23, 0x26),
            Color::from_argb_u8(0x80, 0xb6, 0x9c, 0xff),
        ]
    }

    #[test]
    fn finds_the_tokens_a_face_uses() {
        let svg = b"<svg>\n<circle fill=\"var(--raised)\"/><rect fill=\"var(--deck)\"/>\n<path stroke=\"var(--nope, #fff)\"/></svg>";
        assert_eq!(
            face_tokens(svg),
            vec![(2, "raised".into()), (2, "deck".into()), (3, "nope".into())]
        );
    }

    #[test]
    fn fills_in_the_schemes_colours() {
        let svg = b"<circle fill=\"var(--raised)\" stroke=\"var(--deck)\"/><path fill=\"var(--made-up, #123)\"/>";
        let out = String::from_utf8(fill_tokens(svg, &NAMES, &colors())).unwrap();
        assert_eq!(
            out,
            "<circle fill=\"#232326\" stroke=\"rgba(182,156,255,0.502)\"/><path fill=\"#eeeeee\"/>"
        );
    }

    #[test]
    fn leaves_plain_faces_alone() {
        let svg = b"<circle fill=\"#123456\"/>";
        assert_eq!(fill_tokens(svg, &NAMES, &colors()), svg.to_vec());
    }
}

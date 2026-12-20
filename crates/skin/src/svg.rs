//! Checking a skin's SVG files before openDJ draws them (add-skin-assets
//! 2.1): small, plain pictures only. A file that fails keeps the built-in
//! picture and gets a `file:line` warning.

/// An icon file bigger than this is refused.
pub const MAX_ICON: usize = 256 * 1024;

/// Elements a skin's picture may not hold: scripts, other documents, and
/// anything that moves.
const REFUSED: [&str; 9] = [
    "script",
    "foreignobject",
    "iframe",
    "animate",
    "animatemotion",
    "animatetransform",
    "animatecolor",
    "set",
    "discard",
];

/// Why an SVG can't be used, with the line it's on (1-based, 0 for the
/// whole file), or `Ok` when it's a plain picture.
pub fn check_svg(bytes: &[u8]) -> Result<(), (usize, String)> {
    if bytes.len() > MAX_ICON {
        return Err((
            0,
            format!(
                "{} KB; keep a picture under {} KB",
                bytes.len() / 1024,
                MAX_ICON / 1024
            ),
        ));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| (0, "not UTF-8 text".to_string()))?;
    let low = text.to_ascii_lowercase();
    let line = |at: usize| low[..at].matches('\n').count() + 1;
    if !low.contains("<svg") {
        return Err((0, "not an SVG picture".into()));
    }
    // Entities can expand to huge documents or reach outside files.
    for bad in ["<!doctype", "<!entity"] {
        if let Some(at) = low.find(bad) {
            return Err((
                line(at),
                format!("{} is not allowed", &text[at..at + bad.len()]),
            ));
        }
    }
    for (at, _) in low.match_indices('<') {
        let name: String = low[at + 1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == ':' || *c == '-')
            .collect();
        let local = name.rsplit(':').next().unwrap_or("");
        if REFUSED.contains(&local) {
            return Err((line(at), format!("<{name}> is not allowed")));
        }
    }
    // Event attributes (onload=, onclick= …), wherever they are.
    let b = low.as_bytes();
    for (at, _) in low.match_indices("on") {
        let before = at.checked_sub(1).map(|i| b[i]);
        if !before.is_some_and(|c| c.is_ascii_whitespace()) {
            continue;
        }
        let rest = &low[at + 2..];
        let word = rest.chars().take_while(|c| c.is_ascii_alphabetic()).count();
        if word > 0 && rest[word..].trim_start().starts_with('=') {
            return Err((
                line(at),
                format!("{} is not allowed", &text[at..at + 2 + word]),
            ));
        }
    }
    // Links only to something in the same file (`#id`).
    for (at, _) in low.match_indices("href") {
        let rest = low[at + 4..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        let value = rest.trim_start().trim_start_matches(['"', '\'']);
        if !value.starts_with('#') {
            return Err((
                line(at),
                "links may only point inside the file (#id)".into(),
            ));
        }
    }
    for (at, _) in low.match_indices("url(") {
        let value = low[at + 4..].trim_start().trim_start_matches(['"', '\'']);
        if !value.starts_with('#') {
            return Err((
                line(at),
                "url() may only point inside the file (#id)".into(),
            ));
        }
    }
    if let Some(at) = low.find("@import") {
        return Err((line(at), "@import is not allowed".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">
<defs><linearGradient id="g"/></defs>
<path d="M 2 1 L 15 8 Z" fill="url(#g)" stroke="#fff"/>
<use href="#g"/>
</svg>"##;

    #[test]
    fn a_plain_picture_passes() {
        assert_eq!(check_svg(PLAIN.as_bytes()), Ok(()));
    }

    #[test]
    fn scripts_animation_and_outside_links_are_refused() {
        let bad = |extra: &str| {
            let t = PLAIN.replace("</svg>", &format!("{extra}\n</svg>"));
            check_svg(t.as_bytes()).unwrap_err()
        };
        assert_eq!(bad("<script>alert(1)</script>").0, 5);
        assert!(bad("<svg:script/>").1.contains("script"));
        assert!(bad("<animate attributeName=\"x\"/>").1.contains("animate"));
        assert!(bad("<set to=\"1\"/>").1.contains("set"));
        assert!(bad("<foreignObject/>")
            .1
            .contains("foreignObject".to_ascii_lowercase().as_str()));
        assert!(bad("<rect onload = \"x()\"/>").1.contains("onload"));
        assert!(bad("<image href=\"https://example.com/a.png\"/>")
            .1
            .contains("inside"));
        assert!(bad("<image xlink:href='file:///etc/passwd'/>")
            .1
            .contains("inside"));
        assert!(bad("<rect fill=\"url(https://x/y)\"/>").1.contains("url()"));
        assert!(bad("<style>@import 'x.css';</style>").1.contains("@import"));
    }

    #[test]
    fn harmless_words_pass() {
        // "on" inside words and attributes that only end in "on".
        let t = PLAIN.replace(
            "<use",
            "<path id=\"button\" data-icon=\"on\" d=\"M0 0\"/><use",
        );
        assert_eq!(check_svg(t.as_bytes()), Ok(()));
    }

    #[test]
    fn entities_and_size_are_refused() {
        let t = format!("<!DOCTYPE svg [<!ENTITY a \"b\">]>{PLAIN}");
        assert_eq!(check_svg(t.as_bytes()).unwrap_err().0, 1);
        let big = PLAIN.replace("</svg>", &" ".repeat(MAX_ICON)) + "</svg>";
        assert_eq!(check_svg(big.as_bytes()).unwrap_err().0, 0);
    }
}

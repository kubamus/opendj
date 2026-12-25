//! Frames and button faces (add-skin-shapes 3): SVG pictures a skin gives
//! panels and buttons, stretched in nine slices so their corners keep
//! their size whatever the panel's. A file says how wide its unstretched
//! edges are with `data-slice="top right bottom left"` on its root
//! element, in the picture's own units.

/// The panels a skin can frame, and the file each is read from
/// (`frames/<name>.svg`). The deck, mixer, FX slot, card and top bar
/// frames are the panel's fill, drawn under its controls; the library and
/// waveform frames are drawn over them as an edge, since rows and waves
/// keep their own solid fill (leave the middle of those empty).
pub const FRAMES: [&str; 7] = [
    "deck", "mixer", "fx-slot", "card", "library", "top-bar", "waveform",
];

/// Frames drawn over their panel rather than under it.
pub const FRAMES_OVER: [&str; 2] = ["library", "waveform"];

/// The buttons a skin can give faces (`buttons/<name>.svg`).
pub const BUTTONS: [&str; 7] = ["button", "pill", "pad", "play", "cue", "sync", "tab"];

/// A button face's other states, each its own file
/// (`buttons/<name>-<state>.svg`); a missing one uses the plain face
/// (`pressed` falls back to `on`, then the plain face).
pub const BUTTON_STATES: [&str; 3] = ["hover", "on", "pressed"];

/// One frame or button face that passed the checks.
#[derive(Clone, Debug, PartialEq)]
pub struct Art {
    /// `deck`, `button`, `button-on` …
    pub name: String,
    pub bytes: Vec<u8>,
    /// The picture's size in its own units (its viewBox, else width and
    /// height).
    pub size: (f32, f32),
    /// Unstretched edges, top right bottom left, in the picture's units;
    /// all 0 stretches the whole picture.
    pub slice: [f32; 4],
}

/// The root `<svg …>` element's text, or `None`.
fn root_tag(text: &str) -> Option<&str> {
    let at = text.find("<svg")?;
    let end = text[at..].find('>')?;
    Some(&text[at..at + end])
}

/// An attribute's value in a tag: `name="…"` or `name='…'`.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(i) = tag[from..].find(name) {
        let at = from + i;
        from = at + name.len();
        // Whole names only: `width` mustn't match `stroke-width`.
        let before = tag[..at].chars().next_back();
        if !before.is_some_and(char::is_whitespace) {
            continue;
        }
        let rest = tag[at + name.len()..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        let quote = rest.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let body = &rest[1..];
        return body.find(quote).map(|e| &body[..e]);
    }
    None
}

/// Numbers in an attribute, split by spaces or commas.
fn numbers(value: &str) -> Option<Vec<f32>> {
    value
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches("px").parse::<f32>().ok())
        .collect()
}

/// A picture's size in its own units: its viewBox, else its width and
/// height.
pub fn svg_size(svg: &[u8]) -> Option<(f32, f32)> {
    let text = std::str::from_utf8(svg).ok()?;
    let tag = root_tag(text)?;
    if let Some(v) = attr(tag, "viewBox").and_then(numbers) {
        if let [_, _, w, h] = v[..] {
            return (w > 0.0 && h > 0.0).then_some((w, h));
        }
    }
    let w = attr(tag, "width").and_then(numbers)?;
    let h = attr(tag, "height").and_then(numbers)?;
    match (w.first(), h.first()) {
        (Some(&w), Some(&h)) if w > 0.0 && h > 0.0 => Some((w, h)),
        _ => None,
    }
}

/// The edges from `data-slice`: one number for all four, two for top and
/// bottom then the sides, or four (top right bottom left), as CSS writes
/// them. `None` when the root has none; `Err` when it can't be read.
pub fn slice_of(svg: &[u8]) -> Result<Option<[f32; 4]>, String> {
    let text = std::str::from_utf8(svg).map_err(|_| "not UTF-8 text".to_string())?;
    let Some(tag) = root_tag(text) else {
        return Ok(None);
    };
    let Some(value) = attr(tag, "data-slice") else {
        return Ok(None);
    };
    let bad = || format!("data-slice=\"{value}\" isn't 1, 2 or 4 numbers");
    let n = numbers(value).ok_or_else(bad)?;
    let s = match n[..] {
        [a] => [a, a, a, a],
        [v, h] => [v, h, v, h],
        [t, r, b, l] => [t, r, b, l],
        _ => return Err(bad()),
    };
    if s.iter().any(|x| *x < 0.0) {
        return Err(format!("data-slice=\"{value}\" has a negative edge"));
    }
    Ok(Some(s))
}

/// Reads `frames/` or `buttons/` (by `dir`) through `list` and `bytes`,
/// keeping each file that passes the SVG checks and has edges that fit.
/// `names` are the file names (without `.svg`) openDJ draws.
pub(crate) fn read_art(
    dir: &str,
    names: &[String],
    list: &dyn Fn(&str) -> Vec<String>,
    bytes: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    app: &str,
    warnings: &mut Vec<String>,
) -> Vec<Art> {
    let mut out = Vec::new();
    let mut found = list(&format!("{dir}/"));
    found.sort();
    for file in found {
        let stem = file
            .strip_prefix(&format!("{dir}/"))
            .and_then(|f| f.strip_suffix(".svg"));
        let Some(name) = stem.filter(|s| names.iter().any(|n| n == s)) else {
            let shown: Vec<&str> = names.iter().map(String::as_str).take(8).collect();
            warnings.push(format!(
                "{file}: not a {} openDJ draws ({}{})",
                if dir == "frames" {
                    "frame"
                } else {
                    "button face"
                },
                shown.join(", "),
                if names.len() > 8 { " …" } else { "" }
            ));
            continue;
        };
        if app != "opendj" {
            warnings.push(format!("{file}: openDJ Studio doesn't use {dir} yet"));
            continue;
        }
        let Ok(svg) = bytes(&file) else {
            warnings.push(format!("{file}: can't be read"));
            continue;
        };
        if let Err((line, why)) = crate::check_svg(&svg) {
            warnings.push(at(&file, line, &format!("{why}; the built-in look stays")));
            continue;
        }
        let Some(size) = svg_size(&svg) else {
            warnings.push(at(
                &file,
                1,
                "no viewBox or width and height; the built-in look stays",
            ));
            continue;
        };
        let slice = match slice_of(&svg) {
            Ok(Some(s)) => s,
            Ok(None) => {
                warnings.push(at(
                    &file,
                    1,
                    "no data-slice on <svg>: the whole picture stretches, corners too",
                ));
                [0.0; 4]
            }
            Err(why) => {
                warnings.push(at(&file, 1, &format!("{why}; the built-in look stays")));
                continue;
            }
        };
        if slice[0] + slice[2] >= size.1 || slice[1] + slice[3] >= size.0 {
            warnings.push(at(
                &file,
                1,
                &format!(
                    "data-slice edges don't leave a middle in a {}×{} picture; the built-in look stays",
                    size.0, size.1
                ),
            ));
            continue;
        }
        let tokens = crate::palette(app).names;
        for (line, t) in crate::face_tokens(&svg) {
            if crate::token_for(tokens, &t).is_none() {
                warnings.push(at(
                    &file,
                    line,
                    &format!("var(--{t}) is not a base colour or token; it draws as text"),
                ));
            }
        }
        out.push(Art {
            name: name.to_string(),
            bytes: svg,
            size,
            slice,
        });
    }
    out
}

fn at(file: &str, line: usize, message: &str) -> String {
    if line == 0 {
        format!("{file}: {message}")
    } else {
        format!("{file}:{line}: {message}")
    }
}

/// Every button face file name: each button, then each with a state.
pub fn button_names() -> Vec<String> {
    let mut out: Vec<String> = BUTTONS.iter().map(|b| b.to_string()).collect();
    for b in BUTTONS {
        for s in BUTTON_STATES {
            out.push(format!("{b}-{s}"));
        }
    }
    out
}

/// Every frame file name.
pub fn frame_names() -> Vec<String> {
    FRAMES.iter().map(|f| f.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 60 40" data-slice="10 12 10 12"><rect width="60" height="40" rx="10" fill="var(--panel)"/></svg>"#;

    #[test]
    fn reads_the_size_and_edges() {
        assert_eq!(svg_size(FRAME.as_bytes()), Some((60.0, 40.0)));
        assert_eq!(
            slice_of(FRAME.as_bytes()),
            Ok(Some([10.0, 12.0, 10.0, 12.0]))
        );
        let sized = br#"<svg width="30px" height="20" stroke-width="2" data-slice="4 6">"#;
        assert_eq!(svg_size(sized), Some((30.0, 20.0)));
        assert_eq!(slice_of(sized), Ok(Some([4.0, 6.0, 4.0, 6.0])));
        assert_eq!(slice_of(br#"<svg data-slice="8">"#), Ok(Some([8.0; 4])));
        assert_eq!(slice_of(b"<svg viewBox=\"0 0 1 1\">"), Ok(None));
        assert!(slice_of(br#"<svg data-slice="1 2 3">"#).is_err());
        assert!(slice_of(br#"<svg data-slice="-1">"#).is_err());
    }

    fn read(files: &[(&str, &str)]) -> (Vec<Art>, Vec<String>) {
        let list = |p: &str| {
            files
                .iter()
                .filter(|(f, _)| f.starts_with(p))
                .map(|(f, _)| f.to_string())
                .collect()
        };
        let bytes = |p: &str| {
            files
                .iter()
                .find(|(f, _)| *f == p)
                .map(|(_, b)| b.as_bytes().to_vec())
                .ok_or_else(|| "missing".to_string())
        };
        let mut warnings = Vec::new();
        let dir = if files[0].0.starts_with("frames") {
            "frames"
        } else {
            "buttons"
        };
        let names = if dir == "frames" {
            frame_names()
        } else {
            button_names()
        };
        let art = read_art(dir, &names, &list, &bytes, "opendj", &mut warnings);
        (art, warnings)
    }

    #[test]
    fn keeps_good_frames_and_says_why_others_go() {
        let (art, warnings) = read(&[
            ("frames/deck.svg", FRAME),
            (
                "frames/mixer.svg",
                r#"<svg viewBox="0 0 20 20" data-slice="10"/>"#,
            ),
            ("frames/dial.svg", FRAME),
            (
                "frames/card.svg",
                r#"<svg viewBox="0 0 20 20"><rect fill="var(--nope)"/></svg>"#,
            ),
        ]);
        let names: Vec<&str> = art.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["card", "deck"]);
        assert_eq!(art[0].slice, [0.0; 4]);
        let all = warnings.join("\n");
        assert!(
            all.contains("frames/mixer.svg:1: data-slice edges don't leave a middle"),
            "{all}"
        );
        assert!(
            all.contains("frames/dial.svg: not a frame openDJ draws"),
            "{all}"
        );
        assert!(all.contains("frames/card.svg:1: no data-slice"), "{all}");
        assert!(all.contains("var(--nope) is not a base colour"), "{all}");
    }

    #[test]
    fn button_states_are_their_own_files() {
        let (art, warnings) = read(&[
            ("buttons/button.svg", FRAME),
            ("buttons/button-on.svg", FRAME),
            ("buttons/button-lit.svg", FRAME),
        ]);
        let names: Vec<&str> = art.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["button-on", "button"]);
        // A lone state is flagged when the skin loads (pack.rs).
        assert!(warnings[0].starts_with("buttons/button-lit.svg: not a button face"));
    }
}

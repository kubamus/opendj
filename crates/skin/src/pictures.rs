//! A skin's pictures (add-skin-shapes step 1): a background picture behind
//! the decks, and a logo for empty decks. `[background]` and `[logo]` in
//! skin.toml; the files are PNG or JPG (a logo may be SVG).

use slint::Color;

use crate::check::{contrast, line_of, MIN_CONTRAST};

/// A background picture bigger than this is left out.
pub const MAX_BACKGROUND: u64 = 8 * 1024 * 1024;
/// The largest background picture, in pixels.
pub const MAX_BACKGROUND_SIZE: (u32, u32) = (3840, 2160);
/// A PNG logo bigger than this, in pixels on its longer side, is left out.
pub const MAX_LOGO_SIZE: u32 = 1024;
/// A logo file bigger than this is left out.
pub const MAX_LOGO: u64 = 2 * 1024 * 1024;
/// How see-through a panel is over a picture: the picture's share.
pub const PANEL_SEE_THROUGH: f32 = 0.4;

/// Where a background picture shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Where {
    /// Behind the decks band: decks, mixer and FX bar.
    #[default]
    Decks,
    /// The whole window; the library part dimmed hard.
    Window,
    /// The library only, dimmed hard.
    Library,
}

/// How a background picture fills its space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    /// Covers the space, cropped to keep its shape.
    #[default]
    Fill,
    Tile,
    Center,
}

/// A skin's `[background]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Background {
    /// The picture for every scheme without its own: path inside the skin
    /// and bytes.
    pub image: Option<(String, Vec<u8>)>,
    /// Pictures for single schemes, by scheme name.
    pub schemes: Vec<(String, String, Vec<u8>)>,
    pub place: Where,
    pub fit: Fit,
    /// 0 to 1: how much the picture is darkened (lightened on a light
    /// scheme).
    pub dim: f32,
    /// 0 to 1: how much it is blurred.
    pub blur: f32,
}

impl Background {
    /// The picture for scheme `name`: its own, else the skin's.
    pub fn for_scheme(&self, name: &str) -> Option<(&str, &[u8])> {
        self.schemes
            .iter()
            .find(|(s, _, _)| s == name)
            .map(|(_, p, b)| (p.as_str(), b.as_slice()))
            .or_else(|| self.image.as_ref().map(|(p, b)| (p.as_str(), b.as_slice())))
    }
}

/// Where a skin's logo shows.
pub const LOGO_PLACES: [&str; 2] = ["jog", "deck-art"];

/// A skin's `[logo]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Logo {
    /// The logo on dark schemes (or every scheme): path and bytes.
    pub dark: Option<(String, Vec<u8>)>,
    /// The logo on light schemes, when the skin has one of its own.
    pub light: Option<(String, Vec<u8>)>,
    /// Places from [`LOGO_PLACES`].
    pub show: Vec<String>,
}

impl Logo {
    /// The logo for a light or dark scheme.
    pub fn for_side(&self, light: bool) -> Option<(&str, &[u8])> {
        let pick = if light {
            self.light.as_ref().or(self.dark.as_ref())
        } else {
            self.dark.as_ref().or(self.light.as_ref())
        };
        pick.map(|(p, b)| (p.as_str(), b.as_slice()))
    }
}

/// A picture's kind, from its first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Png,
    Jpeg,
    Svg,
}

/// What a file holds, by its first bytes.
pub fn kind(bytes: &[u8]) -> Option<Kind> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Kind::Png)
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(Kind::Jpeg)
    } else {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]).to_ascii_lowercase();
        head.contains("<svg").then_some(Kind::Svg)
    }
}

/// A PNG's or JPG's width and height, from its header.
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    match kind(bytes)? {
        Kind::Png if bytes.len() >= 24 => {
            let n = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
            Some((n(16), n(20)))
        }
        Kind::Jpeg => {
            // Walk the markers to the first frame header (SOF0-SOF15, but
            // not DHT, JPG or DAC).
            let mut i = 2;
            while i + 9 < bytes.len() {
                if bytes[i] != 0xff {
                    i += 1;
                    continue;
                }
                let m = bytes[i + 1];
                if m == 0xff {
                    i += 1;
                    continue;
                }
                let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
                if (0xc0..=0xcf).contains(&m) && ![0xc4, 0xc8, 0xcc].contains(&m) {
                    let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                    let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
                    return Some((w, h));
                }
                i += 2 + len;
            }
            None
        }
        _ => None,
    }
}

/// Why a file can't be a background picture, or its bytes.
pub fn check_background(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    if bytes.len() as u64 > MAX_BACKGROUND {
        return Err(format!(
            "{:.1} MB; keep a background under {} MB",
            bytes.len() as f64 / 1024.0 / 1024.0,
            MAX_BACKGROUND / 1024 / 1024
        ));
    }
    match kind(&bytes) {
        Some(Kind::Png | Kind::Jpeg) => {}
        _ => return Err("not a PNG or JPG picture".into()),
    }
    let (w, h) = size(&bytes).ok_or("can't read the picture's size")?;
    let (mw, mh) = MAX_BACKGROUND_SIZE;
    // Either way round, so a tall picture is fine too.
    if w.max(h) > mw.max(mh) || w.min(h) > mw.min(mh) {
        return Err(format!("{w}×{h}; keep a background within {mw}×{mh}"));
    }
    Ok(bytes)
}

/// Why a file can't be a logo, or its bytes.
pub fn check_logo(bytes: Vec<u8>) -> Result<Vec<u8>, (usize, String)> {
    if bytes.len() as u64 > MAX_LOGO {
        return Err((
            0,
            format!(
                "{} KB; keep a logo under {} KB",
                bytes.len() / 1024,
                MAX_LOGO / 1024
            ),
        ));
    }
    match kind(&bytes) {
        Some(Kind::Svg) => crate::check_svg(&bytes).map(|()| bytes),
        Some(Kind::Png | Kind::Jpeg) => match size(&bytes) {
            Some((w, h)) if w.max(h) <= MAX_LOGO_SIZE => Ok(bytes),
            Some((w, h)) => Err((0, format!("{w}×{h}; keep a logo within {MAX_LOGO_SIZE} px"))),
            None => Err((0, "can't read the picture's size".into())),
        },
        None => Err((0, "not an SVG, PNG or JPG picture".into())),
    }
}

/// A picture's colours, small: `(width, height, rgb)`. `None` when it
/// can't be decoded.
pub fn thumbnail(bytes: &[u8], width: u32) -> Option<(u32, u32, Vec<[u8; 3]>)> {
    let img = image::load_from_memory(bytes).ok()?.to_rgb8();
    let (w, h) = img.dimensions();
    let tw = width.min(w).max(1);
    let th = ((h as u64 * tw as u64) / w.max(1) as u64).max(1) as u32;
    let small = image::imageops::resize(&img, tw, th, image::imageops::FilterType::Triangle);
    Some((tw, th, small.pixels().map(|p| p.0).collect()))
}

/// A picture pixel as it shows behind a panel: dimmed toward black (or
/// white on a light scheme), then under the panel colour, which lets
/// [`PANEL_SEE_THROUGH`] of it through.
pub fn shown(px: [u8; 3], dim: f32, light: bool, panel: Color) -> Color {
    let toward = if light { 255.0 } else { 0.0 };
    let d = dim.clamp(0.0, 1.0);
    let a = PANEL_SEE_THROUGH;
    let m = |v: u8, p: u8| {
        let pic = v as f32 * (1.0 - d) + toward * d;
        (p as f32 * (1.0 - a) + pic * a).round() as u8
    };
    Color::from_rgb_u8(
        m(px[0], panel.red()),
        m(px[1], panel.green()),
        m(px[2], panel.blue()),
    )
}

/// The lowest contrast `text` has over a picture shown behind `panel`:
/// the worst of the picture's darkest and lightest tenths, so a few stray
/// pixels don't count.
pub fn picture_contrast(
    bytes: &[u8],
    dim: f32,
    light: bool,
    panel: Color,
    text: Color,
) -> Option<f32> {
    let (_, _, px) = thumbnail(bytes, 64)?;
    let mut ratios: Vec<f32> = px
        .iter()
        .map(|&p| contrast(shown(p, dim, light, panel), text))
        .collect();
    ratios.sort_by(|a, b| a.total_cmp(b));
    ratios.get(ratios.len() / 10).copied()
}

/// Reads `[background]` and `[logo]` from skin.toml. `read` gives a file
/// inside the skin; `schemes` the skin's schemes as (file, name, light,
/// panel, text) for the contrast check.
pub(crate) fn read(
    doc: &toml::Table,
    text: &str,
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    schemes: &[(String, String, bool, Color, Color)],
    warnings: &mut Vec<String>,
) -> (Option<Background>, Option<Logo>) {
    let at = |section: &str, key: &str| line_of(text, Some(section), key);
    let warn = |w: &mut Vec<String>, line: usize, msg: String| {
        w.push(if line > 0 {
            format!("skin.toml:{line}: {msg}")
        } else {
            format!("skin.toml: {msg}")
        })
    };
    let background = doc.get("background").and_then(|v| v.as_table()).map(|t| {
        for k in t.keys() {
            if !["image", "schemes", "where", "fit", "dim", "blur"].contains(&k.as_str()) {
                warn(
                    warnings,
                    at("background", k),
                    format!(
                        "unknown field {k} in [background] (image, schemes, where, fit, dim, blur)"
                    ),
                );
            }
        }
        let load = |path: &str, line: usize, w: &mut Vec<String>| -> Option<Vec<u8>> {
            match read(path).and_then(check_background) {
                Ok(b) => Some(b),
                Err(e) => {
                    warn(w, line, format!("background {path}: {e}; left out"));
                    None
                }
            }
        };
        let image = t
            .get("image")
            .and_then(|v| v.as_str())
            .and_then(|p| load(p, at("background", "image"), warnings).map(|b| (p.to_string(), b)));
        let mut per = Vec::new();
        if let Some(s) = t.get("schemes").and_then(|v| v.as_table()) {
            for (stem, v) in s {
                let Some(path) = v.as_str() else { continue };
                let line = at("background.schemes", stem);
                let Some((_, name, ..)) = schemes.iter().find(|(file, ..)| {
                    file.rsplit('/')
                        .next()
                        .and_then(|f| f.strip_suffix(".toml"))
                        == Some(stem.as_str())
                }) else {
                    warn(warnings, line, format!("no scheme file named {stem}.toml"));
                    continue;
                };
                if let Some(b) = load(path, line, warnings) {
                    per.push((name.clone(), path.to_string(), b));
                }
            }
        }
        let place = match t.get("where").and_then(|v| v.as_str()) {
            None | Some("decks") => Where::Decks,
            Some("window") => Where::Window,
            Some("library") => Where::Library,
            Some(o) => {
                warn(
                    warnings,
                    at("background", "where"),
                    format!("where = \"{o}\": use decks, window or library"),
                );
                Where::Decks
            }
        };
        let fit = match t.get("fit").and_then(|v| v.as_str()) {
            None | Some("fill") => Fit::Fill,
            Some("tile") => Fit::Tile,
            Some("center") => Fit::Center,
            Some(o) => {
                warn(
                    warnings,
                    at("background", "fit"),
                    format!("fit = \"{o}\": use fill, tile or center"),
                );
                Fit::Fill
            }
        };
        let mut amount = |k: &str, default: f32| -> f32 {
            match t
                .get(k)
                .and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64)))
            {
                None => default,
                Some(v) if (0.0..=1.0).contains(&v) => v as f32,
                Some(v) => {
                    warn(
                        warnings,
                        at("background", k),
                        format!("{k} = {v}: use 0 to 1"),
                    );
                    (v as f32).clamp(0.0, 1.0)
                }
            }
        };
        let (dim, blur) = (amount("dim", 0.35), amount("blur", 0.2));
        Background {
            image,
            schemes: per,
            place,
            fit,
            dim,
            blur,
        }
    });
    let background = background.filter(|b| b.image.is_some() || !b.schemes.is_empty());
    // Text over the picture, per scheme.
    if let Some(b) = &background {
        for (_, name, light, panel, ink) in schemes {
            let Some((path, bytes)) = b.for_scheme(name) else {
                continue;
            };
            if let Some(r) = picture_contrast(bytes, b.dim, *light, *panel, *ink) {
                if r < MIN_CONTRAST {
                    warnings.push(format!(
                        "{path}: {name}: text is {r:.1}:1 over the picture, under {MIN_CONTRAST}:1; raise dim or use a calmer picture"
                    ));
                }
            }
        }
    }
    let logo = doc.get("logo").and_then(|v| v.as_table()).map(|t| {
        for k in t.keys() {
            if !["image", "image-light", "show"].contains(&k.as_str()) {
                warn(
                    warnings,
                    at("logo", k),
                    format!("unknown field {k} in [logo] (image, image-light, show)"),
                );
            }
        }
        let load = |k: &str, w: &mut Vec<String>| -> Option<(String, Vec<u8>)> {
            let path = t.get(k)?.as_str()?;
            let line = at("logo", k);
            match read(path) {
                Ok(b) if is_opendj_logo(&b) => {
                    warn(
                        w,
                        line,
                        format!("logo {path}: that's openDJ's own logo; left out"),
                    );
                    None
                }
                Ok(b) => match check_logo(b) {
                    Ok(b) => Some((path.to_string(), b)),
                    Err((_, e)) => {
                        warn(w, line, format!("logo {path}: {e}; left out"));
                        None
                    }
                },
                Err(e) => {
                    warn(w, line, format!("logo {path}: {e}; left out"));
                    None
                }
            }
        };
        let dark = load("image", warnings);
        let light = load("image-light", warnings);
        let show: Vec<String> = match t.get("show").and_then(|v| v.as_array()) {
            None => LOGO_PLACES.iter().map(|s| s.to_string()).collect(),
            Some(a) => a
                .iter()
                .filter_map(|v| v.as_str())
                .filter(|s| {
                    let ok = LOGO_PLACES.contains(s);
                    if !ok {
                        warn(
                            warnings,
                            at("logo", "show"),
                            format!("show: \"{s}\" isn't a place for a skin logo (jog, deck-art)"),
                        );
                    }
                    ok
                })
                .map(str::to_string)
                .collect(),
        };
        Logo { dark, light, show }
    });
    let logo = logo.filter(|l| l.dark.is_some() || l.light.is_some());
    (background, logo)
}

/// openDJ's own logo files, which a skin can't use as its logo.
fn is_opendj_logo(bytes: &[u8]) -> bool {
    const OWN: [&[u8]; 3] = [
        include_bytes!("../../app/ui/icons/opendj-mark.svg"),
        include_bytes!("../../app/ui/icons/opendj-logo.svg"),
        include_bytes!("../../app/ui/icons/opendj-logo-light.svg"),
    ];
    let trim = |b: &[u8]| {
        String::from_utf8_lossy(b)
            .split_whitespace()
            .collect::<String>()
    };
    let mine = trim(bytes);
    OWN.iter().any(|o| trim(o) == mine)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb([40, 20, 60]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn jpg(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb([200, 200, 200]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
        out.into_inner()
    }

    #[test]
    fn reads_sizes_from_headers() {
        assert_eq!(size(&png(30, 20)), Some((30, 20)));
        assert_eq!(size(&jpg(64, 48)), Some((64, 48)));
        assert_eq!(kind(b"<?xml version=\"1.0\"?><svg/>"), Some(Kind::Svg));
        assert_eq!(kind(b"hello"), None);
    }

    #[test]
    fn backgrounds_are_pictures_within_4k() {
        assert!(check_background(png(1920, 1080)).is_ok());
        assert!(check_background(png(1080, 1920)).is_ok());
        assert!(check_background(png(4000, 100))
            .unwrap_err()
            .contains("3840×2160"));
        assert!(check_background(b"<svg/>".to_vec())
            .unwrap_err()
            .contains("PNG or JPG"));
    }

    #[test]
    fn logos_are_small_and_not_opendjs() {
        assert!(check_logo(png(512, 512)).is_ok());
        assert!(check_logo(png(2000, 100)).is_err());
        assert!(is_opendj_logo(include_bytes!(
            "../../app/ui/icons/opendj-mark.svg"
        )));
        assert!(!is_opendj_logo(
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"
        ));
    }

    #[test]
    fn dim_keeps_text_readable_over_a_bright_picture() {
        let white = {
            let img = image::RgbImage::from_pixel(8, 8, image::Rgb([255, 255, 255]));
            let mut out = std::io::Cursor::new(Vec::new());
            img.write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        let panel = Color::from_rgb_u8(20, 20, 24);
        let text = Color::from_rgb_u8(240, 240, 240);
        let bright = picture_contrast(&white, 0.0, false, panel, text).unwrap();
        let dimmed = picture_contrast(&white, 0.8, false, panel, text).unwrap();
        assert!(bright < MIN_CONTRAST, "{bright}");
        assert!(dimmed >= MIN_CONTRAST, "{dimmed}");
    }

    #[test]
    fn reads_background_and_logo_sections() {
        let text = r#"
[background]
image = "backgrounds/a.png"
fit = "tile"
dim = 0.5
wobble = 1

[background.schemes]
night = "backgrounds/b.png"

[logo]
image = "logo.png"
show = ["jog", "top-bar"]
"#;
        let doc: toml::Table = text.parse().unwrap();
        let files = |p: &str| match p {
            "backgrounds/a.png" | "backgrounds/b.png" => Ok(png(100, 50)),
            "logo.png" => Ok(png(64, 64)),
            _ => Err(format!("{p}: not in the skin")),
        };
        let dark = Color::from_rgb_u8(20, 20, 24);
        let ink = Color::from_rgb_u8(240, 240, 240);
        let schemes = vec![
            ("schemes/day.toml".into(), "Day".into(), false, dark, ink),
            (
                "schemes/night.toml".into(),
                "Night".into(),
                false,
                dark,
                ink,
            ),
        ];
        let mut w = Vec::new();
        let (b, l) = read(&doc, text, &files, &schemes, &mut w);
        let b = b.unwrap();
        assert_eq!(b.fit, Fit::Tile);
        assert_eq!(b.place, Where::Decks);
        assert_eq!(b.dim, 0.5);
        assert_eq!(b.for_scheme("Night").unwrap().0, "backgrounds/b.png");
        assert_eq!(b.for_scheme("Day").unwrap().0, "backgrounds/a.png");
        let l = l.unwrap();
        assert_eq!(l.show, ["jog"]);
        assert!(l.for_side(true).is_some());
        assert!(w.iter().any(|m| m.contains("wobble")), "{w:?}");
        assert!(w.iter().any(|m| m.contains("top-bar")), "{w:?}");
    }

    #[test]
    fn a_skin_folder_brings_its_picture_and_logo() {
        let d = std::env::temp_dir().join(format!("opendj-skin-pics-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("schemes")).unwrap();
        std::fs::create_dir_all(d.join("pictures")).unwrap();
        std::fs::write(
            d.join("skin.toml"),
            "id = \"test.pics\"\nname = \"Pics\"\nlicense = \"CC0-1.0\"\nskin_api = 1\n\
             schemes = [\"schemes/night.toml\"]\n\n[background]\nimage = \"pictures/bg.png\"\n\n\
             [logo]\nimage = \"pictures/logo.png\"\n",
        )
        .unwrap();
        std::fs::write(d.join("schemes/night.toml"), "name = \"Night\"\n").unwrap();
        std::fs::write(d.join("pictures/bg.png"), png(64, 36)).unwrap();
        std::fs::write(d.join("pictures/logo.png"), png(32, 32)).unwrap();
        let skin = crate::load(&d).unwrap();
        let b = skin.background.as_ref().expect("background");
        assert_eq!(
            b.for_scheme("Night").map(|(p, _)| p),
            Some("pictures/bg.png")
        );
        assert!(skin.logo.is_some());
        let chips = skin.chips();
        assert!(chips.contains(&"Background".to_string()), "{chips:?}");
        assert!(chips.contains(&"Logo".to_string()), "{chips:?}");
        assert!(
            !skin.warnings.iter().any(|w| w.contains("unknown field")),
            "{:?}",
            skin.warnings
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}

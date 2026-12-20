//! `opendj-skin` for opendj.app: the skin gallery's upload Function
//! (website/functions/api/skins) checks every `.opendjskin` with the same
//! reader and checks as `opendj skin validate`, and gets the colours it
//! draws the skin's previews with.
//!
//! Build with `scripts/build_skin_wasm.sh`. The module has no imports and a
//! plain C interface, so it runs in a Cloudflare Function without
//! wasm-bindgen:
//!
//! - `alloc(len) -> ptr` and `dealloc(ptr, len)` for the input bytes;
//! - `check(ptr, len) -> len` reads a `.opendjskin` (a zip) and returns the
//!   length of its JSON report, which `report_ptr()` points at until the
//!   next call.

use opendj_skin::{palette, resolve_in, resolve_style, Skin, LILAC, STYLE_NAMES};
use serde_json::{json, Map, Value};

/// Tokens the gallery's drawn previews use, beside the base colours.
pub const PREVIEW: [&str; 16] = [
    "background",
    "panel",
    "card",
    "panel-raised",
    "pill",
    "border",
    "text",
    "text-dim",
    "accent",
    "selection",
    "deck1",
    "deck2",
    "deck3",
    "deck4",
    "wave-well",
    "knob-arc",
];

fn hex(c: slint::Color) -> String {
    let s = format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue());
    if c.alpha() == 255 {
        s
    } else {
        format!("{s}{:02x}", c.alpha())
    }
}

/// The report on one upload: whether it can be published, its errors and
/// warnings, its manifest, and each scheme's colours for the previews.
pub fn report(bytes: &[u8]) -> Value {
    match opendj_skin::load_zip_bytes(bytes) {
        Ok(skin) => described(&skin),
        Err(e) => json!({ "ok": false, "errors": [e], "warnings": [] }),
    }
}

/// The Studio token drawn for each preview token: the gallery draws every
/// skin in the same picture.
const STUDIO_PREVIEW: [(&str, &str); 15] = [
    ("background", "bg"),
    ("panel", "panel"),
    ("card", "slot"),
    ("panel-raised", "panel-2"),
    ("pill", "slot"),
    ("border", "line"),
    ("text", "text"),
    ("text-dim", "dim"),
    ("selection", "select"),
    ("deck1", "playing"),
    ("deck2", "queued"),
    ("deck3", "effect"),
    ("deck4", "return-b"),
    ("wave-well", "grid-bg"),
    ("knob-arc", "accent"),
];

fn described(skin: &Skin) -> Value {
    let pal = palette(&skin.app);
    let schemes: Vec<Value> = skin
        .schemes
        .iter()
        .map(|sc| {
            let colors = resolve_in(&pal, sc.light && pal.light, LILAC, &sc.over);
            // The accent isn't a token in the table: it's the scheme's own.
            let accent = sc.over.base.get("accent").copied().unwrap_or(LILAC);
            let at = |n: &str| {
                if n == "accent" {
                    return Some(hex(accent));
                }
                let n = match pal.app {
                    "studio" => STUDIO_PREVIEW
                        .iter()
                        .find(|(p, _)| *p == n)
                        .map_or(n, |(_, t)| *t),
                    _ => n,
                };
                if n == "accent" {
                    return Some(hex(accent));
                }
                pal.names
                    .iter()
                    .position(|x| *x == n)
                    .map(|i| hex(colors[i]))
            };
            let tok = |t: &str| {
                if t == "accent" {
                    return Some(hex(accent));
                }
                pal.names
                    .iter()
                    .position(|x| *x == t)
                    .map(|i| hex(colors[i]))
            };
            let bases: Map<String, Value> = pal
                .bases
                .iter()
                .filter_map(|(b, t)| Some((b.to_string(), Value::from(tok(t)?))))
                .collect();
            let preview: Map<String, Value> = PREVIEW
                .iter()
                .filter_map(|t| Some((t.to_string(), Value::from(at(t)?))))
                .collect();
            let style = resolve_style(&sc.over.style);
            let style: Map<String, Value> = STYLE_NAMES
                .iter()
                .zip(style)
                .map(|(n, v)| (n.to_string(), json!(v)))
                .collect();
            let low: Vec<Value> = opendj_skin::low_contrast_in(&pal, &colors)
                .into_iter()
                .map(|(t, b, r)| json!({ "text": t, "on": b, "ratio": (r * 10.0).round() / 10.0 }))
                .collect();
            json!({
                "name": sc.name,
                "base": if sc.light { "light" } else { "dark" },
                "bases": bases,
                "preview": preview,
                "style": style,
                "low_contrast": low,
                "sets": sc.over.base.len() + sc.over.colors.len() + sc.over.style.len(),
                "picture": skin
                    .background
                    .as_ref()
                    .and_then(|b| b.for_scheme(&sc.name))
                    .and_then(|(_, bytes)| picture_thumb(bytes)),
            })
        })
        .collect();
    json!({
        "ok": true,
        "errors": [],
        "warnings": skin.warnings,
        "id": skin.id,
        "name": skin.name,
        "version": skin.version,
        "author": skin.author,
        "description": skin.description,
        "license": skin.license,
        "app": skin.app,
        "base": if skin.light { "light" } else { "dark" },
        "skin_api": opendj_skin::SKIN_API,
        "schemes": schemes,
        "previews": skin.previews,
        "assets": assets(skin),
        "chips": skin.chips(),
    })
}

/// A background picture made small for the gallery's previews: a JPEG
/// data URL, about 2 KB.
fn picture_thumb(bytes: &[u8]) -> Option<String> {
    let img = image::load_from_memory(bytes).ok()?;
    let small = img
        .resize(
            THUMB_WIDTH,
            THUMB_WIDTH,
            image::imageops::FilterType::Triangle,
        )
        .into_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 70)
        .encode_image(&small)
        .ok()?;
    Some(format!("data:image/jpeg;base64,{}", base64(&out)))
}

const THUMB_WIDTH: u32 = 128;

fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Icons the gallery draws on a skin's page, at most, each at most this big.
const SHOWN_ICONS: usize = 24;
const SHOWN_ICON_BYTES: usize = 16 * 1024;

/// What a skin brings beside colours (add-skin-assets): its icon names,
/// control faces and fonts, a few icons' pictures for its page, and its
/// layouts (add-skin-layouts). Every
/// picture here passed the SVG checks.
fn assets(skin: &Skin) -> Value {
    let shown: Map<String, Value> = skin
        .icons
        .iter()
        .filter(|(_, svg)| svg.len() <= SHOWN_ICON_BYTES)
        .take(SHOWN_ICONS)
        .filter_map(|(n, svg)| Some((n.clone(), Value::from(std::str::from_utf8(svg).ok()?))))
        .collect();
    json!({
        "icons": skin.icons.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        "faces": skin.faces.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        "fonts": {
            "ui": skin.ui_font,
            "numbers": skin.number_font,
            "files": skin.fonts.iter().map(|(f, _)| f.as_str()).collect::<Vec<_>>(),
        },
        "icon_pictures": shown,
        "layouts": skin.layouts.iter().map(|l| json!({
            "file": l.file,
            "name": l.name,
            "base": l.base,
            "bands": l.bands,
            "options": l.options.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` and `len` must come from [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
}

static REPORT: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

/// # Safety
/// The buffer must be `len` bytes written after [`alloc`].
#[no_mangle]
pub unsafe extern "C" fn check(ptr: *const u8, len: usize) -> usize {
    let bytes = std::slice::from_raw_parts(ptr, len);
    let mut kept = REPORT.lock().unwrap_or_else(|e| e.into_inner());
    *kept = report(bytes).to_string().into_bytes();
    kept.len()
}

/// The last report [`check`] wrote.
#[no_mangle]
pub extern "C" fn report_ptr() -> *const u8 {
    REPORT.lock().unwrap_or_else(|e| e.into_inner()).as_ptr()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip<T: AsRef<[u8]>>(files: &[(&str, T)]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        let mut z = zip::ZipWriter::new(&mut buf);
        for (n, t) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(t.as_ref()).unwrap();
        }
        z.finish().unwrap();
        buf.into_inner()
    }

    #[test]
    fn lists_a_skins_assets() {
        let files = opendj_skin::bundled_files("opendj.circuit").unwrap();
        let r = report(&zip(files));
        assert_eq!(r["ok"], true, "{r}");
        let a = &r["assets"];
        assert!(a["icons"].as_array().unwrap().iter().any(|n| n == "play"));
        assert_eq!(a["faces"][0], "knob");
        assert_eq!(a["fonts"]["numbers"], "Share Tech Mono");
        assert!(a["icon_pictures"]["play"]
            .as_str()
            .unwrap()
            .starts_with("<svg"));
    }

    #[test]
    fn reads_a_sample_skin() {
        let files = opendj_skin::bundled_files("opendj.nocturne").unwrap();
        let r = report(&zip(files));
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["id"], "opendj.nocturne");
        assert_eq!(r["schemes"].as_array().unwrap().len(), 3);
        assert_eq!(r["schemes"][0]["bases"]["accent"], "#5ce1b5");
        assert_eq!(r["schemes"][0]["preview"]["background"], "#0a0f1a");
    }

    #[test]
    fn refuses_a_skin_without_a_licence() {
        let r = report(&zip(&[(
            "skin.toml",
            "id = \"a\"\nname = \"A\"\nskin_api = 1\n",
        )]));
        assert_eq!(r["ok"], false);
        assert_eq!(r["errors"][0], "skin.toml: no license");
    }

    #[test]
    fn refuses_what_is_not_a_zip() {
        assert_eq!(report(b"hello")["ok"], false);
    }

    #[test]
    fn lists_a_skins_layouts() {
        let files = opendj_skin::bundled_files("opendj.circuit").unwrap();
        let r = report(&zip(files));
        let l = &r["assets"]["layouts"][0];
        assert_eq!(l["name"], "Circuit Stage", "{r}");
        assert_eq!(l["base"], "2-deck");
        assert_eq!(l["bands"][1], "waveforms");
        assert_eq!(l["options"][0], "Mic strip");
    }
}

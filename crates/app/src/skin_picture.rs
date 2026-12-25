//! A skin's background picture (add-skin-shapes 1.2): dimmed and blurred
//! once, off the UI thread, and handed to the `SkinPicture` global. Slint
//! has no backdrop blur, so the blur goes into the picture itself.

use opendj_i18n::tr_str;
use std::cell::RefCell;
use std::path::PathBuf;

use opendj_skin::{Fit, Where};
use serde_json::{json, Value};
use slint::{ComponentHandle, Rgb8Pixel, SharedPixelBuffer};

use crate::{settings, AppWindow, SkinPicture, SkinsUi};

/// Settings keys for the DJ's own choices (add-skin-shapes 1.4), which
/// apply whatever skin is in use: `{"use": "skin"|"own"|"none", "file",
/// "where", "fit", "dim", "blur"}` and `{"use", "file", "show": [..]}`.
const PICTURE_KEY: &str = "skin_picture";
const LOGO_KEY: &str = "skin_logo";

/// Whose picture or logo shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Use {
    /// The skin's own, if it has one.
    #[default]
    Skin,
    /// A file the DJ picked; it stays where it is on their computer.
    Own,
    None,
}

impl Use {
    fn from(v: &Value) -> Self {
        match v["use"].as_str() {
            Some("own") if v["file"].as_str().is_some() => Use::Own,
            Some("none") => Use::None,
            _ => Use::Skin,
        }
    }
    fn index(self) -> i32 {
        self as i32
    }
}

const WHERE: [(&str, Where); 3] = [
    ("decks", Where::Decks),
    ("window", Where::Window),
    ("library", Where::Library),
];
const FIT: [(&str, Fit); 3] = [
    ("fill", Fit::Fill),
    ("tile", Fit::Tile),
    ("center", Fit::Center),
];

fn pref(key: &str) -> Value {
    settings::read(|v| v[key].clone())
}

fn save_pref(key: &str, f: impl FnOnce(&mut serde_json::Map<String, Value>)) {
    let mut v = pref(key);
    if !v.is_object() {
        v = json!({});
    }
    if let Some(m) = v.as_object_mut() {
        f(m);
    }
    settings::set(key, v);
}

/// The background to show for Dark or Light: the skin's, the DJ's own or
/// none, with the DJ's Where, Fit, Dim and Blur over the skin's.
pub fn background(light: bool) -> Option<Wanted> {
    let p = pref(PICTURE_KEY);
    let mut w = match Use::from(&p) {
        Use::None => return None,
        Use::Skin => crate::skins::skin_background(light)?,
        Use::Own => {
            let path = p["file"].as_str()?;
            let bytes = std::fs::read(path)
                .map_err(|e| e.to_string())
                .and_then(opendj_skin::check_background)
                .inspect_err(|e| eprintln!("skins: your picture {path}: {e}; none shows"))
                .ok()?;
            Wanted {
                key: format!("own:{path}"),
                bytes,
                place: Where::default(),
                fit: Fit::default(),
                dim: 0.35,
                blur: 0.2,
            }
        }
    };
    if let Some((_, at)) = WHERE.iter().find(|(n, _)| Some(*n) == p["where"].as_str()) {
        w.place = *at;
    }
    if let Some((_, f)) = FIT.iter().find(|(n, _)| Some(*n) == p["fit"].as_str()) {
        w.fit = *f;
    }
    if let Some(d) = p["dim"].as_f64() {
        w.dim = d.clamp(0.0, 1.0) as f32;
    }
    if let Some(b) = p["blur"].as_f64() {
        w.blur = b.clamp(0.0, 1.0) as f32;
    }
    Some(w)
}

/// The logo to show for Dark or Light and where: the skin's, the DJ's own
/// or none, in the places the DJ left on.
pub fn logo(light: bool) -> Option<(Vec<u8>, Vec<String>)> {
    let p = pref(LOGO_KEY);
    let (bytes, mut show) = match Use::from(&p) {
        Use::None => return None,
        Use::Skin => crate::skins::skin_logo(light)?,
        Use::Own => {
            let path = p["file"].as_str()?;
            let bytes = std::fs::read(path)
                .map_err(|e| e.to_string())
                .and_then(|b| opendj_skin::check_logo(b).map_err(|(_, e)| e))
                .inspect_err(|e| eprintln!("skins: your logo {path}: {e}; none shows"))
                .ok()?;
            let all = opendj_skin::LOGO_PLACES
                .iter()
                .map(|s| s.to_string())
                .collect();
            (bytes, all)
        }
    };
    if let Some(on) = p["show"].as_array() {
        show.retain(|s| on.iter().any(|o| o.as_str() == Some(s)));
    }
    Some((bytes, show))
}

/// The Adjust skin panel's Background and Logo sections, from the
/// settings and the skin in use.
pub fn refresh_ui(app: &AppWindow) {
    let ui = app.global::<SkinsUi>();
    let light = app.global::<crate::Theme>().get_light();
    let p = pref(PICTURE_KEY);
    let skin_has = crate::skins::skin_background(light);
    ui.set_skin_has_picture(skin_has.is_some());
    ui.set_picture_use(Use::from(&p).index());
    let shown = background(light);
    ui.set_picture_thumb(
        shown
            .as_ref()
            .and_then(|w| thumbnail(&w.bytes, 192))
            .unwrap_or_default(),
    );
    let w = shown.or(skin_has);
    // The picture showing already has the DJ's choices over the skin's.
    let place = w.as_ref().map(|w| w.place).unwrap_or_default();
    let fit = w.as_ref().map(|w| w.fit).unwrap_or_default();
    let index = |i: Option<usize>| i.map_or(0, |i| i as i32);
    ui.set_picture_where(index(WHERE.iter().position(|(_, x)| *x == place)));
    ui.set_picture_fit(index(FIT.iter().position(|(_, x)| *x == fit)));
    ui.set_picture_dim(w.as_ref().map_or(0.35, |w| w.dim));
    ui.set_picture_blur(w.as_ref().map_or(0.2, |w| w.blur));
    let l = pref(LOGO_KEY);
    ui.set_skin_has_logo(crate::skins::skin_logo(light).is_some());
    ui.set_logo_use(Use::from(&l).index());
    let shown = logo(light);
    ui.set_logo_thumb(
        shown
            .as_ref()
            .and_then(|(b, _)| logo_thumbnail(b))
            .unwrap_or_default(),
    );
    let on = |place: &str| {
        l["show"]
            .as_array()
            .is_none_or(|a| a.iter().any(|o| o.as_str() == Some(place)))
    };
    ui.set_logo_jog(on("jog"));
    ui.set_logo_art(on("deck-art"));
}

/// Settings' callbacks for the Background and Logo sections.
pub fn install_ui(app: &AppWindow) {
    let ui = app.global::<SkinsUi>();
    let redo = {
        let weak = app.as_weak();
        move || {
            if let Some(app) = weak.upgrade() {
                crate::appearance::refresh_tokens(&app);
                refresh_ui(&app);
            }
        }
    };
    let choose = |key: &'static str, prompt: &'static str| {
        let weak = app.as_weak();
        move || {
            let weak = weak.clone();
            crate::prefs::choose_file(prompt, move |path: PathBuf| {
                let file = path.to_string_lossy().to_string();
                let _ = weak.upgrade_in_event_loop(move |app| {
                    save_pref(key, |m| {
                        m.insert("use".into(), json!("own"));
                        m.insert("file".into(), json!(file));
                    });
                    crate::appearance::refresh_tokens(&app);
                    refresh_ui(&app);
                });
            });
        }
    };
    let names = ["skin", "own", "none"];
    {
        let redo = redo.clone();
        let choose = choose(PICTURE_KEY, tr_str!("Choose a picture (PNG or JPG)"));
        ui.on_picture_use_picked(move |i| {
            match names.get(i as usize) {
                Some(&"own") => return choose(),
                Some(n) => save_pref(PICTURE_KEY, |m| {
                    m.insert("use".into(), json!(n));
                }),
                None => return,
            }
            redo();
        });
    }
    ui.on_picture_own(choose(
        PICTURE_KEY,
        tr_str!("Choose a picture (PNG or JPG)"),
    ));
    {
        let redo = redo.clone();
        ui.on_picture_where_picked(move |i| {
            if let Some((n, _)) = WHERE.get(i as usize) {
                save_pref(PICTURE_KEY, |m| {
                    m.insert("where".into(), json!(n));
                });
                redo();
            }
        });
    }
    {
        let redo = redo.clone();
        ui.on_picture_fit_picked(move |i| {
            if let Some((n, _)) = FIT.get(i as usize) {
                save_pref(PICTURE_KEY, |m| {
                    m.insert("fit".into(), json!(n));
                });
                redo();
            }
        });
    }
    {
        let redo = redo.clone();
        // Applied when the drag ends: the picture is prepared again each
        // time.
        let weak = app.as_weak();
        ui.on_picture_slider(move |which, v, done| {
            if !done {
                if let Some(app) = weak.upgrade() {
                    let ui = app.global::<SkinsUi>();
                    if which == 0 {
                        ui.set_picture_dim(v);
                    } else {
                        ui.set_picture_blur(v);
                    }
                }
                return;
            }
            let key = if which == 0 { "dim" } else { "blur" };
            let v = (v.clamp(0.0, 1.0) * 100.0).round() / 100.0;
            save_pref(PICTURE_KEY, |m| {
                m.insert(key.into(), json!(v));
            });
            redo();
        });
    }
    {
        let redo = redo.clone();
        let choose = choose(LOGO_KEY, tr_str!("Choose a logo (SVG or PNG)"));
        ui.on_logo_use_picked(move |i| {
            match names.get(i as usize) {
                Some(&"own") => return choose(),
                Some(n) => save_pref(LOGO_KEY, |m| {
                    m.insert("use".into(), json!(n));
                }),
                None => return,
            }
            redo();
        });
    }
    ui.on_logo_own(choose(LOGO_KEY, tr_str!("Choose a logo (SVG or PNG)")));
    ui.on_logo_show(move |place, on| {
        let place = place.to_string();
        save_pref(LOGO_KEY, |m| {
            let mut list: Vec<String> = m
                .get("show")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|s| s.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_else(|| {
                    opendj_skin::LOGO_PLACES
                        .iter()
                        .map(|s| s.to_string())
                        .collect()
                });
            list.retain(|s| *s != place);
            if on {
                list.push(place);
            }
            m.insert("show".into(), json!(list));
        });
        redo();
    });
    refresh_ui(app);
}

/// A small copy of a picture for the panel.
fn thumbnail(bytes: &[u8], width: u32) -> Option<slint::Image> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = img
        .resize(width, width, image::imageops::FilterType::Triangle)
        .into_rgba8();
    let buf = SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
        img.as_raw(),
        img.width(),
        img.height(),
    );
    Some(slint::Image::from_rgba8(buf))
}

/// A logo for the panel: SVG as is, PNG made small.
fn logo_thumbnail(bytes: &[u8]) -> Option<slint::Image> {
    if bytes.starts_with(b"\x89PNG") {
        return thumbnail(bytes, 128);
    }
    slint::Image::load_from_svg_data(bytes).ok()
}

/// The picture the skin in use wants, as [`crate::skins::active_background`]
/// gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    /// Names the picture (skin id and path), to skip work when unchanged.
    pub key: String,
    pub bytes: Vec<u8>,
    pub place: Where,
    pub fit: Fit,
    pub dim: f32,
    pub blur: f32,
}

/// The longest side kept: enough for a full-screen deck band, small enough
/// to blur quickly.
const MAX_SIDE: u32 = 2560;

thread_local! {
    /// What is showing: (key, dim, blur, light), to skip unchanged work.
    static SHOWN: RefCell<Option<(String, u32, u32, bool)>> = const { RefCell::new(None) };
}

/// Shows the skin's picture (`None`: none) on the main window, for a light
/// or dark scheme. The picture is prepared on a worker thread.
pub fn set(app: &AppWindow, wanted: Option<Wanted>, light: bool) {
    let g = app.global::<SkinPicture>();
    let Some(w) = wanted else {
        SHOWN.set(None);
        g.set_on(false);
        g.set_picture(slint::Image::default());
        return;
    };
    let id = (w.key.clone(), w.dim.to_bits(), w.blur.to_bits(), light);
    g.set_place(match w.place {
        Where::Decks => 0,
        Where::Window => 1,
        Where::Library => 2,
    });
    g.set_fit(match w.fit {
        Fit::Fill => 0,
        Fit::Tile => 1,
        Fit::Center => 2,
    });
    if SHOWN.with_borrow(|s| s.as_ref() == Some(&id)) {
        return;
    }
    SHOWN.set(Some(id.clone()));
    let weak = app.as_weak();
    std::thread::Builder::new()
        .name("skin-picture".into())
        .spawn(move || {
            let Some(picture) = prepare(&w.bytes, w.dim, w.blur, light) else {
                eprintln!("skins: background {} can't be read; none shows", w.key);
                return;
            };
            let _ = weak.upgrade_in_event_loop(move |app| {
                // A newer picture may have been asked for meanwhile.
                if SHOWN.with_borrow(|s| s.as_ref() != Some(&id)) {
                    return;
                }
                let g = app.global::<SkinPicture>();
                g.set_picture(slint::Image::from_rgb8(picture));
                g.set_on(true);
            });
        })
        .ok();
}

type Buffer = SharedPixelBuffer<Rgb8Pixel>;

/// The picture dimmed by `dim` and blurred by `blur` (both 0 to 1).
pub fn prepare(bytes: &[u8], dim: f32, blur: f32, light: bool) -> Option<Buffer> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width().max(img.height()) > MAX_SIDE {
        img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut rgb = img.into_rgb8();
    // Blur in proportion to the picture: 1 is a soft wash, 0.2 just takes
    // the edge off fine detail behind text.
    let sigma = blur.clamp(0.0, 1.0) * rgb.width().max(rgb.height()) as f32 / 80.0;
    if sigma > 0.3 {
        rgb = image::imageops::fast_blur(&rgb, sigma);
    }
    let (w, h) = rgb.dimensions();
    let mut out = Buffer::new(w, h);
    for (o, p) in out.make_mut_slice().iter_mut().zip(rgb.pixels()) {
        let [r, g, b] = p.0.map(|c| dim_channel(c, dim, light));
        *o = Rgb8Pixel { r, g, b };
    }
    Some(out)
}

/// One colour channel dimmed by `amount`: towards black on dark schemes,
/// towards white on light ones.
fn dim_channel(c: u8, amount: f32, light: bool) -> u8 {
    let a = amount.clamp(0.0, 1.0);
    let c = c as f32;
    let v = if light {
        c + (255.0 - c) * a
    } else {
        c * (1.0 - a)
    };
    v.round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, px: [u8; 3]) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb(px));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn dims_towards_the_schemes_side() {
        assert_eq!(dim_channel(200, 0.5, false), 100);
        assert_eq!(dim_channel(100, 0.5, true), 178);
        assert_eq!(dim_channel(200, 0.0, false), 200);
    }

    #[test]
    fn the_picture_is_dimmed() {
        let p = prepare(&png(8, 4, [200, 200, 200]), 0.25, 0.0, false).unwrap();
        assert_eq!(p.as_slice()[0].r, 150);
        assert_eq!((p.width(), p.height()), (8, 4));
    }

    #[test]
    fn big_pictures_are_scaled_down() {
        let p = prepare(&png(3000, 100, [10, 20, 30]), 0.0, 0.5, false).unwrap();
        assert_eq!(p.width(), MAX_SIDE);
        assert!(prepare(b"not a picture", 0.0, 0.0, false).is_none());
    }
}

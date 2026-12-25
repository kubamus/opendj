//! A skin's own icons (add-skin-assets 2.1) and control faces (2.2).
//!
//! Icons: each window's `Icons` global
//! gets the skin's picture for every name it replaces, and the built-in one
//! back for every name it doesn't. Icons stay one colour: places colour
//! them with their theme token, so a skin's icons follow its scheme.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::{Faces, Icons};

#[derive(Default)]
struct State {
    /// The skin icons in use, as given (name, SVG), to skip unchanged work.
    given: Vec<(String, Vec<u8>)>,
    /// The skin's pictures in use, by name.
    current: HashMap<String, slint::Image>,
    /// The built-in picture of every name a skin has ever replaced, kept
    /// from before the first change so it can be put back.
    builtin: HashMap<&'static str, slint::Image>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// The control faces in use, as given, to skip unchanged work.
    static FACES: RefCell<Vec<(String, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
    /// The logo in use, as given, to skip unchanged work.
    static LOGO: RefCell<Option<(Vec<u8>, Vec<String>)>> = const { RefCell::new(None) };
}

/// Uses these control faces (`[]` for none) on the main window: each name
/// the skin has gets its picture, every other an empty one (built-in look).
/// `var(--token)` colours in them are filled in from `colors`, the Theme
/// colours showing, in `opendj_skin::NAMES` order, and `accent`
/// (add-skin-shapes 2.1).
pub fn set_faces(
    faces: &Faces,
    given: &[(String, Vec<u8>)],
    colors: &[slint::Color],
    accent: slint::Color,
) {
    // The accent is its own Theme colour, not one of the tokens.
    let names: Vec<&str> = opendj_skin::NAMES
        .iter()
        .copied()
        .chain(["accent"])
        .collect();
    let colors: Vec<slint::Color> = colors.iter().copied().chain([accent]).collect();
    let filled: Vec<(String, Vec<u8>)> = given
        .iter()
        .map(|(n, svg)| (n.clone(), opendj_skin::fill_tokens(svg, &names, &colors)))
        .collect();
    if FACES.with_borrow(|f| *f == filled) {
        return;
    }
    FACES.with_borrow_mut(|f| f.clone_from(&filled));
    let given = &filled;
    let picture = |name: &str| {
        let (_, svg) = given.iter().find(|(n, _)| n == name)?;
        slint::Image::load_from_svg_data(svg)
            .inspect_err(|e| {
                eprintln!(
                    "skins: control face {name} can't be drawn ({e:?}); the built-in look stays"
                )
            })
            .ok()
    };
    for (name, _) in opendj_skin::FACES {
        let image = picture(name).unwrap_or_default();
        match name {
            "knob" => faces.set_knob(image),
            "fader-cap" => faces.set_fader_cap(image),
            "crossfader-cap" => faces.set_crossfader_cap(image),
            "jog-center" => faces.set_jog_center(image),
            "jog-ring" => faces.set_jog_ring(image),
            _ => {}
        }
    }
}

/// Uses a skin's logo (SVG or PNG bytes, and the places it shows) in empty
/// jogs and cover boxes on the main window; `None` puts openDJ's look back.
pub fn set_logo(faces: &Faces, given: Option<(Vec<u8>, Vec<String>)>) {
    if LOGO.with_borrow(|l| *l == given) {
        return;
    }
    LOGO.with_borrow_mut(|l| l.clone_from(&given));
    let (image, show) = match &given {
        Some((bytes, show)) => (logo_image(bytes), show.as_slice()),
        None => (None, &[][..]),
    };
    let at = |place: &str| {
        image
            .clone()
            .filter(|_| show.iter().any(|s| s == place))
            .unwrap_or_default()
    };
    faces.set_logo_jog(at("jog"));
    faces.set_logo_art(at("deck-art"));
}

/// A logo's picture: SVG drawn as is, PNG decoded.
fn logo_image(bytes: &[u8]) -> Option<slint::Image> {
    if bytes.starts_with(b"\x89PNG") {
        let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .inspect_err(|e| eprintln!("skins: logo can't be read ({e}); openDJ's look stays"))
            .ok()?
            .into_rgba8();
        let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
            img.as_raw(),
            img.width(),
            img.height(),
        );
        return Some(slint::Image::from_rgba8(buf));
    }
    slint::Image::load_from_svg_data(bytes)
        .inspect_err(|e| eprintln!("skins: logo can't be drawn ({e:?}); openDJ's look stays"))
        .ok()
}

/// Uses these skin icons (`[]` for none) on the main window's `Icons`.
pub fn set(icons: &Icons, given: &[(String, Vec<u8>)]) {
    let changed = STATE.with_borrow_mut(|s| {
        if s.given == given {
            return false;
        }
        s.given = given.to_vec();
        s.current.clear();
        for (name, svg) in given {
            let Some(&known) = opendj_skin::ICON_NAMES.iter().find(|n| *n == name) else {
                continue;
            };
            match slint::Image::load_from_svg_data(svg) {
                Ok(image) => {
                    s.builtin.entry(known).or_insert_with(|| {
                        opendj_skin::get_icon!(icons, known).unwrap_or_default()
                    });
                    s.current.insert(name.clone(), image);
                }
                Err(e) => eprintln!(
                    "skins: icons/{name}.svg can't be drawn ({e:?}); the built-in icon stays"
                ),
            }
        }
        true
    });
    if changed {
        paint(icons);
    }
}

/// Gives a window's `Icons` the pictures in use: the skin's, and the
/// built-in ones for names a skin replaced before.
pub fn paint(icons: &Icons) {
    STATE.with_borrow(|s| {
        for (name, builtin) in &s.builtin {
            let image = s.current.get(*name).unwrap_or(builtin).clone();
            opendj_skin::set_icon!(icons, *name, image);
        }
    });
}

/// For Inspect skin: which icon draws each pixel of the window, as the
/// icon's place in `ICON_NAMES` plus one (0 where none does), or None when
/// the window can't be read. `base` is the window's picture as it is.
///
/// Each pass draws the window once with some icons left see-through (the
/// same size, so nothing moves): those whose number has that bit set. A
/// pixel that changes in a pass is drawn by an icon with that bit, so nine
/// passes name every icon. The window on screen never shows a pass: each
/// picture is taken off screen and every icon is put back before the next
/// frame.
pub fn icon_map(
    window: &slint::Window,
    icons: &Icons,
    base: &slint::SharedPixelBuffer<slint::Rgba8Pixel>,
) -> Option<Vec<u16>> {
    let names = opendj_skin::ICON_NAMES;
    let shown: Vec<slint::Image> = names
        .iter()
        .map(|n| opendj_skin::get_icon!(icons, *n).unwrap_or_default())
        .collect();
    let mut clear: HashMap<(u32, u32), slint::Image> = HashMap::new();
    let mut see_through = |image: &slint::Image| {
        let size = image.size();
        clear
            .entry((size.width, size.height))
            .or_insert_with(|| {
                slint::Image::from_rgba8(slint::SharedPixelBuffer::new(
                    size.width.max(1),
                    size.height.max(1),
                ))
            })
            .clone()
    };
    let (w, h) = (base.width(), base.height());
    let mut map = vec![0u16; (w * h) as usize];
    let bits = usize::BITS - names.len().leading_zeros();
    let mut ok = true;
    for bit in 0..bits {
        for (i, name) in names.iter().enumerate() {
            if (i + 1) >> bit & 1 == 1 {
                opendj_skin::set_icon!(icons, *name, see_through(&shown[i]));
            }
        }
        let pass = window.take_snapshot();
        for (i, name) in names.iter().enumerate() {
            if (i + 1) >> bit & 1 == 1 {
                opendj_skin::set_icon!(icons, *name, shown[i].clone());
            }
        }
        let Ok(pass) = pass else {
            ok = false;
            break;
        };
        if pass.width() != w || pass.height() != h {
            ok = false;
            break;
        }
        for ((code, a), b) in map.iter_mut().zip(base.as_slice()).zip(pass.as_slice()) {
            if a != b {
                *code |= 1 << bit;
            }
        }
    }
    ok.then_some(map)
}

/// The icon nearest `(x, y)` (physical pixels) in an `icon_map`, looking
/// up to `reach` pixels away so a point inside an outline still counts.
pub fn icon_at(map: &[u16], width: u32, x: u32, y: u32, reach: u32) -> Option<&'static str> {
    let height = map.len() as u32 / width.max(1);
    let at = |x: u32, y: u32| -> Option<&'static str> {
        let code = *map.get((y * width + x) as usize)? as usize;
        (code > 0)
            .then(|| opendj_skin::ICON_NAMES.get(code - 1).copied())
            .flatten()
    };
    if x >= width || y >= height {
        return None;
    }
    if let Some(n) = at(x, y) {
        return Some(n);
    }
    let mut best: Option<(u32, &'static str)> = None;
    for dy in -(reach as i64)..=reach as i64 {
        for dx in -(reach as i64)..=reach as i64 {
            let (px, py) = (x as i64 + dx, y as i64 + dy);
            if px < 0 || py < 0 || px >= width as i64 || py >= height as i64 {
                continue;
            }
            let d = (dx * dx + dy * dy) as u32;
            if d > reach * reach || best.is_some_and(|(b, _)| b <= d) {
                continue;
            }
            if let Some(n) = at(px as u32, py as u32) {
                best = Some((d, n));
            }
        }
    }
    best.map(|(_, n)| n)
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_nearest_icon() {
        // A 6x3 map: icon 1 ("acapella") at (4, 1).
        let mut map = vec![0u16; 18];
        map[6 + 4] = 1;
        let first = opendj_skin::ICON_NAMES[0];
        assert_eq!(super::icon_at(&map, 6, 4, 1, 0), Some(first));
        assert_eq!(super::icon_at(&map, 6, 3, 1, 2), Some(first));
        assert_eq!(super::icon_at(&map, 6, 0, 1, 2), None);
        assert_eq!(super::icon_at(&map, 6, 9, 1, 2), None);
    }
}

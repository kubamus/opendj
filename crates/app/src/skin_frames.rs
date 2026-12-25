//! A skin's frames and button faces (add-skin-shapes 3): each SVG gets
//! its `var(--token)` colours filled in for the scheme showing, is drawn
//! to pixels at twice its size (three times on screens scaled past 2), and
//! goes to the `Frames` and `ButtonFaces` globals with its unstretched
//! edges in those pixels, for `NineSlice` to stretch.

use std::cell::RefCell;

use opendj_skin::Art;
use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer};

use crate::{AppWindow, ButtonFace, ButtonFaces, CanvasPart, DeckCanvas, Frames, SkinArt};

thread_local! {
    /// What was drawn last (filled-in files and the scale), to skip
    /// unchanged work.
    static LAST: RefCell<(Vec<Art>, Vec<Art>, u32)> = const { RefCell::new((Vec::new(), Vec::new(), 0)) };
    /// The deck canvas's background drawn last (filled in) and its scale.
    static LAST_CANVAS: RefCell<(Option<Art>, u32, bool)> = const { RefCell::new((None, 0, true)) };
}

/// Pixels per SVG unit to draw at for a window scale factor.
fn draw_scale(window_scale: f32) -> u32 {
    if window_scale > 2.0 {
        3
    } else {
        2
    }
}

/// Every art with its colours filled in from `colors` (Theme tokens in
/// `opendj_skin::NAMES` order) and `accent`.
fn filled(given: &[Art], colors: &[slint::Color], accent: slint::Color) -> Vec<Art> {
    let names: Vec<&str> = opendj_skin::NAMES
        .iter()
        .copied()
        .chain(["accent"])
        .collect();
    let colors: Vec<slint::Color> = colors.iter().copied().chain([accent]).collect();
    given
        .iter()
        .map(|a| Art {
            bytes: opendj_skin::fill_tokens(&a.bytes, &names, &colors),
            ..a.clone()
        })
        .collect()
}

/// One picture drawn to pixels at `scale` per unit, with its edges in
/// those pixels; `None` when it can't be drawn.
pub fn draw(art: &Art, scale: u32) -> Option<SkinArt> {
    let options = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(&art.bytes, &options)
        .inspect_err(|e| {
            eprintln!(
                "skins: {} can't be drawn ({e}); the built-in look stays",
                art.name
            )
        })
        .ok()?;
    let s = scale as f32;
    let w = (art.size.0 * s).round().max(1.0) as u32;
    let h = (art.size.1 * s).round().max(1.0) as u32;
    if w > 4096 || h > 4096 {
        eprintln!(
            "skins: {} is too big to draw ({w}×{h}); the built-in look stays",
            art.name
        );
        return None;
    }
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    // The tree's own size can differ from the viewBox when width and
    // height are set: fit it to the pixels.
    let size = tree.size();
    let transform =
        resvg::tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    // Pixmap holds premultiplied RGBA: undo that for a plain RGBA image.
    for (out, px) in buffer.make_mut_slice().iter_mut().zip(pixmap.pixels()) {
        let c = px.demultiply();
        *out = Rgba8Pixel::new(c.red(), c.green(), c.blue(), c.alpha());
    }
    // Edges in pixels, leaving the middle at least one pixel each way
    // after rounding.
    let edges = |a: f32, b: f32, most: u32| {
        let px = |e: f32| (e * s).round().max(0.0) as i32;
        let (mut a, mut b) = (px(a), px(b));
        while a + b >= most as i32 && a + b > 0 {
            if a >= b {
                a -= 1;
            } else {
                b -= 1;
            }
        }
        (a, b)
    };
    let (top, bottom) = edges(art.slice[0], art.slice[2], h);
    let (right, left) = edges(art.slice[1], art.slice[3], w);
    Some(SkinArt {
        art: slint::Image::from_rgba8(buffer),
        top,
        right,
        bottom,
        left,
        scale: s,
    })
}

/// Uses these frames and button faces on the main window (`[]` for none):
/// each name the skin has gets its picture, every other an empty one
/// (openDJ's own look).
pub fn set(
    app: &AppWindow,
    frames: &[Art],
    buttons: &[Art],
    colors: &[slint::Color],
    accent: slint::Color,
) {
    let scale = draw_scale(app.window().scale_factor());
    let frames = filled(frames, colors, accent);
    let buttons = filled(buttons, colors, accent);
    let same = LAST.with_borrow(|l| l.0 == frames && l.1 == buttons && l.2 == scale);
    if !same {
        apply(app, frames, buttons, scale);
    }
}

/// After the window's scale changed (another screen, or the interface
/// scale): draws the art again when it needs more or fewer pixels.
pub fn scale_changed(app: &AppWindow) {
    let weak = app.as_weak();
    // After the interface scale has gone back on top of the screen's.
    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
        let Some(app) = weak.upgrade() else {
            return;
        };
        let scale = draw_scale(app.window().scale_factor());
        let redraw = LAST.with_borrow(|l| {
            (l.2 != scale && !(l.0.is_empty() && l.1.is_empty()))
                .then(|| (l.0.clone(), l.1.clone()))
        });
        if let Some((frames, buttons)) = redraw {
            apply(&app, frames, buttons, scale);
        }
        let canvas = LAST_CANVAS.with_borrow(|l| {
            (l.1 != scale)
                .then(|| l.0.clone().map(|a| (a, l.2)))
                .flatten()
        });
        if let Some((art, mirror)) = canvas {
            draw_canvas(&app, art, scale, mirror);
        }
    });
}

/// Uses a skin layout's deck canvas on the decks (`None`: their own
/// layout): its parts, and its background with the scheme's colours.
pub fn set_canvas(app: &AppWindow, canvas: Option<&opendj_skin::DeckCanvas>) {
    let ui = app.global::<DeckCanvas>();
    let Some(c) = canvas else {
        ui.set_on(false);
        ui.set_parts(slint::ModelRc::default());
        set_canvas_art(app, None, true);
        return;
    };
    ui.set_width(c.size.0);
    ui.set_height(c.size.1);
    ui.set_mirror(c.mirror);
    let parts: Vec<CanvasPart> = c
        .places
        .iter()
        .map(|p| CanvasPart {
            part: p.part.as_str().into(),
            x: p.at.0,
            y: p.at.1,
            w: p.size.0,
            h: p.size.1,
        })
        .collect();
    ui.set_parts(slint::ModelRc::new(slint::VecModel::from(parts)));
    let accent = app.global::<crate::Theme>().get_accent();
    let art = c.art.as_ref().map(|a| {
        filled(
            std::slice::from_ref(a),
            &crate::skins::current_colors(),
            accent,
        )
        .remove(0)
    });
    set_canvas_art(app, art, c.mirror);
    ui.set_on(true);
}

/// Draws the canvas background when it changed (or clears it).
fn set_canvas_art(app: &AppWindow, art: Option<Art>, mirror: bool) {
    let scale = draw_scale(app.window().scale_factor());
    if LAST_CANVAS.with_borrow(|l| l.0 == art && l.1 == scale && l.2 == mirror) {
        return;
    }
    match art {
        Some(a) => draw_canvas(app, a, scale, mirror),
        None => {
            let ui = app.global::<DeckCanvas>();
            ui.set_background(slint::Image::default());
            ui.set_background_flipped(slint::Image::default());
            LAST_CANVAS.with_borrow_mut(|l| *l = (None, scale, mirror));
        }
    }
}

/// Draws a canvas background as it is and, for a mirrored canvas,
/// flipped left to right. A big canvas draws at fewer pixels per unit to
/// stay within what `draw` takes.
fn draw_canvas(app: &AppWindow, art: Art, scale: u32, mirror: bool) {
    let ui = app.global::<DeckCanvas>();
    let most = art.size.0.max(art.size.1).max(1.0);
    let fits = ((4096.0 / most).floor() as u32).clamp(1, scale);
    let plain = draw(&art, fits).map(|d| d.art).unwrap_or_default();
    let flipped = if mirror {
        flip(&plain).unwrap_or_default()
    } else {
        slint::Image::default()
    };
    ui.set_background(plain);
    ui.set_background_flipped(flipped);
    LAST_CANVAS.with_borrow_mut(|l| *l = (Some(art), scale, mirror));
}

/// A picture flipped left to right.
fn flip(image: &slint::Image) -> Option<slint::Image> {
    let pixels = image.to_rgba8()?;
    let w = pixels.width() as usize;
    let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(pixels.width(), pixels.height());
    for (to, from) in out
        .make_mut_slice()
        .chunks_mut(w)
        .zip(pixels.as_slice().chunks(w))
    {
        for (t, f) in to.iter_mut().zip(from.iter().rev()) {
            *t = *f;
        }
    }
    Some(slint::Image::from_rgba8(out))
}

/// Draws filled-in art at `scale` and puts it on the window.
fn apply(app: &AppWindow, frames: Vec<Art>, buttons: Vec<Art>, scale: u32) {
    let pick = |list: &[Art], name: &str| -> Option<SkinArt> {
        list.iter()
            .find(|a| a.name == name)
            .and_then(|a| draw(a, scale))
    };
    let f = app.global::<Frames>();
    let frame = |name: &str| pick(&frames, name).unwrap_or_default();
    f.set_deck(frame("deck"));
    f.set_mixer(frame("mixer"));
    f.set_fx_slot(frame("fx-slot"));
    f.set_card(frame("card"));
    f.set_top_bar(frame("top-bar"));
    f.set_library(frame("library"));
    f.set_waveform(frame("waveform"));
    let b = app.global::<ButtonFaces>();
    let face = |name: &str| -> ButtonFace {
        let Some(plain) = pick(&buttons, name) else {
            return ButtonFace::default();
        };
        let state = |s: &str| pick(&buttons, &format!("{name}-{s}"));
        let on = state("on").unwrap_or_else(|| plain.clone());
        ButtonFace {
            hover: state("hover").unwrap_or_else(|| plain.clone()),
            pressed: state("pressed").unwrap_or_else(|| on.clone()),
            on,
            plain,
        }
    };
    b.set_button(face("button"));
    b.set_pill(face("pill"));
    b.set_pad(face("pad"));
    b.set_play(face("play"));
    b.set_cue(face("cue"));
    b.set_sync(face("sync"));
    b.set_tab(face("tab"));
    LAST.with_borrow_mut(|l| *l = (frames, buttons, scale));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_at_twice_the_size_with_edges_in_pixels() {
        let art = Art {
            name: "deck".into(),
            bytes: br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 30"><rect width="40" height="30" rx="8" fill="#ff0000"/></svg>"##.to_vec(),
            size: (40.0, 30.0),
            slice: [8.0, 10.0, 8.0, 10.0],
        };
        let a = draw(&art, 2).unwrap();
        assert_eq!((a.art.size().width, a.art.size().height), (80, 60));
        assert_eq!((a.top, a.right, a.bottom, a.left), (16, 20, 16, 20));
        assert_eq!(a.scale, 2.0);
        let px = a.art.to_rgba8().unwrap();
        // The middle is red and solid; the rounded corner's very tip is empty.
        let mid = px.as_slice()[(30 * 80 + 40) as usize];
        assert_eq!((mid.r, mid.a), (255, 255));
        assert_eq!(px.as_slice()[0].a, 0);
    }

    #[test]
    fn rounding_leaves_a_middle() {
        let art = Art {
            name: "button".into(),
            bytes: br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"/>"#.to_vec(),
            size: (10.0, 10.0),
            slice: [4.75; 4],
        };
        let a = draw(&art, 2).unwrap();
        assert!(a.left + a.right < 20 && a.top + a.bottom < 20);
        assert_eq!(draw_scale(1.0), 2);
        assert_eq!(draw_scale(2.0), 2);
        assert_eq!(draw_scale(2.5), 3);
    }

    #[test]
    fn a_broken_file_keeps_the_built_in_look() {
        let art = Art {
            name: "deck".into(),
            bytes: b"<svg".to_vec(),
            size: (10.0, 10.0),
            slice: [0.0; 4],
        };
        assert!(draw(&art, 2).is_none());
    }

    #[test]
    fn a_canvas_background_flips_left_to_right() {
        let mut px = SharedPixelBuffer::<Rgba8Pixel>::new(2, 1);
        px.make_mut_slice()[0] = Rgba8Pixel::new(255, 0, 0, 255);
        let f = flip(&slint::Image::from_rgba8(px))
            .unwrap()
            .to_rgba8()
            .unwrap();
        assert_eq!(f.as_slice()[0], Rgba8Pixel::new(0, 0, 0, 0));
        assert_eq!(f.as_slice()[1], Rgba8Pixel::new(255, 0, 0, 255));
    }
}

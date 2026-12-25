//! The sample editor's panel: an audio clip's Clip View, as Live lays it
//! out. The view itself (the open clip, zoom, drags, what to draw) is
//! `opendj_studio_engine::sample_view`, shared with openDJ's Session deck;
//! this puts its frames on `ui/sample_editor.slint`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::control::Controls;
use crate::sample_view::{Frame, Pointer, Time, View};
use crate::{color, AppWindow, Sample, SampleLabel, SampleTime};

/// The view, the studio and the window it shows in.
pub struct Ctx {
    view: RefCell<View>,
    controls: Arc<Controls>,
    main: slint::Weak<AppWindow>,
}

impl Ctx {
    pub fn new(controls: Arc<Controls>, main: &AppWindow) -> Rc<Ctx> {
        let ctx = Rc::new(Ctx {
            view: RefCell::new(View::default()),
            controls,
            main: main.as_weak(),
        });
        wire(&main.global::<Sample>(), &ctx);
        ctx
    }

    /// Opens a slot's audio clip in the panel; false when it holds none.
    pub fn open(&self, track: usize, scene: usize) -> bool {
        if !self.view.borrow_mut().show(&self.controls, track, scene) {
            return false;
        }
        if let Some(w) = self.main.upgrade() {
            w.set_notes_shown(false);
            w.set_sample_shown(true);
        }
        true
    }

    fn close(&self) {
        self.view.borrow_mut().close();
        if let Some(w) = self.main.upgrade() {
            w.set_sample_shown(false);
        }
    }

    /// Called on the window's timer: follows the selected slot, redraws
    /// when anything changed and moves the playhead. Returns a slot whose
    /// notes should open in its place, when a note clip was selected.
    pub fn tick(&self, changed: bool) -> Option<(usize, usize)> {
        let main = self.main.upgrade()?;
        let c = &self.controls;
        let selected = c.selected_scene().map(|s| (c.selected_track(), s));
        if !main.get_sample_shown() {
            // The piano roll hands over when an audio clip is selected.
            if changed && main.get_notes_shown() {
                if let Some((t, s)) = selected.filter(|&(t, s)| View::opens(c, t, s)) {
                    self.open(t, s);
                }
            }
            return None;
        }
        if changed {
            self.view.borrow_mut().redraw();
            let open = self.view.borrow().open();
            if let Some((t, s)) = selected.filter(|&at| Some(at) != open) {
                if View::opens(c, t, s) {
                    self.open(t, s);
                } else if c.has_clip(t, s) {
                    self.close();
                    return Some((t, s));
                }
            }
        }
        let p = main.global::<Sample>();
        let mut view = self.view.borrow_mut();
        if let Some(f) = view.frame(c) {
            show(&p, &f);
        }
        if view.open().is_none() {
            drop(view);
            self.close();
            return None;
        }
        p.set_playhead(view.playhead(c) as f32);
        p.set_cursor(view.cursor());
        None
    }
}

fn time(t: &Time) -> SampleTime {
    SampleTime {
        bars: t.bars.as_str().into(),
        beats: t.beats.as_str().into(),
        sixteenths: t.sixteenths.as_str().into(),
    }
}

/// Puts a frame on the panel.
fn show(p: &Sample, f: &Frame) {
    p.set_track_name(f.track_name.as_str().into());
    p.set_track_color(color(f.color));
    p.set_clip_name(f.clip_name.as_str().into());
    p.set_file(f.file.as_str().into());
    p.set_missing(f.missing);
    p.set_start(time(&f.start));
    p.set_end(time(&f.end));
    p.set_position(time(&f.position));
    p.set_length(time(&f.length));
    p.set_looped(f.looped);
    p.set_tempo(f.tempo.as_str().into());
    p.set_gain_text(f.gain.as_str().into());
    p.set_semitones(f.semitones.as_str().into());
    p.set_cents(f.cents.as_str().into());
    p.set_wave(f.wave.as_str().into());
    p.set_wave_loop(f.wave_loop.as_str().into());
    p.set_bar_lines(f.bar_lines.as_str().into());
    p.set_beat_lines(f.beat_lines.as_str().into());
    let labels: Vec<SampleLabel> = f
        .labels
        .iter()
        .map(|(x, text)| SampleLabel {
            x: *x as f32,
            text: text.as_str().into(),
        })
        .collect();
    p.set_labels(ModelRc::from(Rc::new(VecModel::from(labels))));
    p.set_file_x(f.file_x as f32);
    p.set_file_w(f.file_w as f32);
    p.set_loop_x(f.loop_x as f32);
    p.set_loop_w(f.loop_w as f32);
    p.set_begin_x(f.begin_x as f32);
}

fn wire(p: &Sample, ctx: &Rc<Ctx>) {
    let weak = Rc::downgrade(ctx);
    p.on_resized(move |w, h| {
        if let Some(ctx) = weak.upgrade() {
            ctx.view.borrow_mut().resized(w as f64, h as f64);
        }
    });
    let weak = Rc::downgrade(ctx);
    p.on_scroll(move |dx, dy, zoom, at| {
        if let Some(ctx) = weak.upgrade() {
            ctx.view
                .borrow_mut()
                .scroll(dx as f64, dy as f64, zoom, at as f64);
        }
    });
    let weak = Rc::downgrade(ctx);
    p.on_pointer(move |kind, x, y, free| {
        if let Some(ctx) = weak.upgrade() {
            ctx.view.borrow_mut().pointer(
                &ctx.controls,
                Pointer::from_index(kind),
                x as f64,
                y as f64,
                free,
            );
        }
    });
    let weak = Rc::downgrade(ctx);
    p.on_step(move |what: SharedString, part, steps| {
        if let Some(ctx) = weak.upgrade() {
            ctx.view
                .borrow_mut()
                .step(&ctx.controls, what.as_str(), part, steps);
        }
    });
    let weak = Rc::downgrade(ctx);
    p.on_set(move |what: SharedString, v| {
        if let Some(ctx) = weak.upgrade() {
            ctx.view.borrow_mut().set(&ctx.controls, what.as_str(), v);
        }
    });
    let weak = Rc::downgrade(ctx);
    p.on_close(move || {
        if let Some(ctx) = weak.upgrade() {
            ctx.close();
        }
    });
}

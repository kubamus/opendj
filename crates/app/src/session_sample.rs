//! The Session's sample editor: an audio clip's Clip View in the device
//! bar's place. The view (the open clip, zoom, drags, what to draw) is
//! `opendj_studio_engine::sample_view`, the one openDJ Studio shows; this
//! puts its frames on `ui/session_sample.slint`.

use std::rc::Rc;

use opendj_studio_engine::control::Controls;
use opendj_studio_engine::sample_view::{Frame, Pointer, Time, View};
use slint::{Color, ComponentHandle, ModelRc, VecModel};

use crate::session::with_running;
use crate::{AppWindow, SessionSample, SessionSampleLabel, SessionSampleTime};

/// The editor of the Session that is open.
#[derive(Default)]
pub(crate) struct Panel {
    view: View,
    /// The Session's track count when the clip opened: a track put in or
    /// taken out moves the slots, so the editor closes.
    tracks: usize,
}

impl Panel {
    /// Opens a slot's audio clip; false when it holds none.
    pub(crate) fn open(&mut self, c: &Controls, track: usize, scene: usize) -> bool {
        self.tracks = c.tracks().len();
        self.view.show(c, track, scene)
    }

    /// Called on the Session's timer: follows the picked slot to another
    /// audio clip, redraws when anything changed and moves the playhead.
    pub(crate) fn tick(&mut self, app: &AppWindow, c: &Controls, changed: bool) {
        let p = app.global::<SessionSample>();
        if !p.get_shown() {
            return;
        }
        if changed {
            self.view.redraw();
            if c.tracks().len() != self.tracks {
                self.view.close();
            }
            let picked = c.selected_scene().map(|s| (c.selected_track(), s));
            if let Some((t, s)) = picked.filter(|&at| Some(at) != self.view.open()) {
                if View::opens(c, t, s) {
                    self.view.show(c, t, s);
                }
            }
        }
        if let Some(f) = self.view.frame(c) {
            show(&p, &f);
        }
        if self.view.open().is_none() {
            p.set_shown(false);
            return;
        }
        p.set_playhead(self.view.playhead(c) as f32);
        p.set_cursor(self.view.cursor());
    }
}

fn time(t: &Time) -> SessionSampleTime {
    SessionSampleTime {
        bars: t.bars.as_str().into(),
        beats: t.beats.as_str().into(),
        sixteenths: t.sixteenths.as_str().into(),
    }
}

/// Puts a frame on the panel.
fn show(p: &SessionSample, f: &Frame) {
    p.set_track_name(f.track_name.as_str().into());
    p.set_track_color(Color::from_rgb_u8(
        (f.color >> 16) as u8,
        (f.color >> 8) as u8,
        f.color as u8,
    ));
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
    let labels: Vec<SessionSampleLabel> = f
        .labels
        .iter()
        .map(|(x, text)| SessionSampleLabel {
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

/// The panel's callbacks, and opening a clip from the grid.
pub(crate) fn install(app: &AppWindow) {
    let p = app.global::<SessionSample>();
    let weak = app.as_weak();
    app.global::<crate::SessionUi>()
        .on_edit_sample(move |track, scene| {
            let (Ok(t), Ok(s)) = (usize::try_from(track), usize::try_from(scene)) else {
                return;
            };
            let mut opened = false;
            with_running(|r| {
                let c = r.controls.clone();
                opened = r.sample.open(&c, t, s);
            });
            if let (true, Some(app)) = (opened, weak.upgrade()) {
                app.global::<SessionSample>().set_shown(true);
            }
        });
    p.on_resized(|w, h| with_running(|r| r.sample.view.resized(w as f64, h as f64)));
    p.on_scroll(|dx, dy, zoom, at| {
        with_running(|r| r.sample.view.scroll(dx as f64, dy as f64, zoom, at as f64));
    });
    p.on_pointer(|kind, x, y, free| {
        with_running(|r| {
            let c = r.controls.clone();
            let kind = Pointer::from_index(kind);
            r.sample.view.pointer(&c, kind, x as f64, y as f64, free);
        });
    });
    p.on_step(|what, part, steps| {
        with_running(|r| {
            let c = r.controls.clone();
            r.sample.view.step(&c, what.as_str(), part, steps);
        });
    });
    p.on_set(|what, v| {
        with_running(|r| {
            let c = r.controls.clone();
            r.sample.view.set(&c, what.as_str(), v);
        });
    });
    let weak = app.as_weak();
    p.on_close(move || {
        with_running(|r| r.sample.view.close());
        if let Some(app) = weak.upgrade() {
            app.global::<SessionSample>().set_shown(false);
        }
    });
}

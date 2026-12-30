//! The phone remote's Session page, on the app's side: the open Session's
//! clips, mixer and picked track's devices for an iPad, and what it may
//! change.
//!
//! The page reads what the app's own Session grid shows (the `SessionUi`
//! models, which the Session's tick keeps current), and its buttons call the
//! grid's own callbacks, so the iPad and the screen always do the same thing.
//!
//! Two topics go out, each only when it changed:
//!
//! - `session`: the set's tracks, scenes, clips, mixer, launch quantize,
//!   key and the picked track's devices, five times a second.
//! - `session_live`: each track's clip progress and meters, and where the
//!   Session is in beats, twenty times a second.
//!
//! Notes from the page's keys and pads don't wait for a frame: they are
//! played on the remote's socket thread through [`notes`], straight into the
//! Session's command queue.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use opendj_remote::Server;
use opendj_studio_engine::control::Controls;
use opendj_studio_engine::scale::SCALES;
use serde_json::{json, Value};
use slint::{ComponentHandle, Model};

use crate::{AppWindow, SessionUi};

const STATE_EVERY: Duration = Duration::from_millis(200);
const LIVE_EVERY: Duration = Duration::from_millis(50);

/// The open Session's controls, for notes played on the remote's thread.
static CONTROLS: Mutex<Option<Arc<Controls>>> = Mutex::new(None);

/// Shares the open Session's controls with the remote's thread (None once
/// it closes). Called from the Session's tick.
pub(crate) fn share(controls: Option<&Arc<Controls>>) {
    let Ok(mut shared) = CONTROLS.lock() else {
        return;
    };
    let same = match (&*shared, controls) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    };
    if !same {
        *shared = controls.cloned();
    }
}

pub struct SessionRemote {
    last_state: Instant,
    last_live: Instant,
}

impl SessionRemote {
    pub fn new() -> Self {
        let long_ago = Instant::now() - STATE_EVERY;
        Self {
            last_state: long_ago,
            last_live: long_ago,
        }
    }

    /// Carries out a Session page request; `None` when `method` isn't one.
    pub fn handle(
        &mut self,
        method: &str,
        params: &Value,
        app: &AppWindow,
    ) -> Option<Result<Value, String>> {
        if !method.starts_with("session.") {
            return None;
        }
        let ui = app.global::<SessionUi>();
        if !ui.get_open() {
            return Some(Err("No Session is open in openDJ.".into()));
        }
        let int = |k: &str| params[k].as_i64().map(|v| v as i32);
        let track = || {
            int("t")
                .filter(|&t| t >= 0 && (t as usize) < ui.get_tracks().row_count())
                .ok_or_else(|| "No such track".to_string())
        };
        let value = || {
            params["v"]
                .as_f64()
                .map(|v| v.clamp(0.0, 1.0) as f32)
                .ok_or_else(|| "Missing value".to_string())
        };
        let result = match method {
            "session.launch" => track().and_then(|t| {
                let s = int("s").ok_or("Missing scene")?;
                ui.invoke_launch(t, s);
                Ok(())
            }),
            "session.stop" => track().map(|t| ui.invoke_stop(t)),
            "session.scene" => int("s")
                .ok_or("Missing scene".into())
                .map(|s| ui.invoke_scene(s)),
            "session.stop_all" => {
                ui.invoke_stop_all();
                Ok(())
            }
            "session.play" => {
                if params["on"].as_bool().unwrap_or(true) {
                    ui.invoke_transport_play();
                } else {
                    ui.invoke_transport_stop();
                }
                Ok(())
            }
            "session.quantize" => int("i")
                .ok_or("Missing choice".into())
                .map(|i| ui.invoke_pick_quantize(i)),
            "session.key" => {
                if let Some(root) = int("root") {
                    ui.invoke_pick_key_root(root);
                }
                if let Some(scale) = int("scale") {
                    ui.invoke_pick_key_scale(scale);
                }
                Ok(())
            }
            // A track's fader, pan or sends; a return's fader; the main fader.
            "session.mix" => match params["what"].as_str().unwrap_or("") {
                "main" => value().map(|v| ui.invoke_set_main_volume(v)),
                "return" => {
                    let bus = int("r")
                        .filter(|&b| b == 0 || b == 1)
                        .ok_or("No such return");
                    bus.map_err(String::from)
                        .and_then(|b| value().map(|v| ui.invoke_set_return_volume(b, v)))
                }
                what => track().and_then(|t| {
                    let v = value()?;
                    match what {
                        "vol" => ui.invoke_set_volume(t, v),
                        "pan" => ui.invoke_set_pan(t, v),
                        "a" => ui.invoke_set_send(t, 0, v),
                        "b" => ui.invoke_set_send(t, 1, v),
                        _ => return Err(format!("The remote can't set {what}")),
                    }
                    Ok(())
                }),
            },
            "session.toggle" => match params["what"].as_str().unwrap_or("") {
                "return_mute" => int("r")
                    .filter(|&b| b == 0 || b == 1)
                    .ok_or("No such return".into())
                    .map(|b| ui.invoke_toggle_return_mute(b)),
                what => track().and_then(|t| {
                    match what {
                        "mute" => ui.invoke_toggle_mute(t),
                        "solo" => ui.invoke_toggle_solo(t),
                        "cue" => ui.invoke_toggle_cue(t),
                        "arm" => ui.invoke_toggle_arm(t),
                        _ => return Err(format!("The remote can't toggle {what}")),
                    }
                    Ok(())
                }),
            },
            // The track Devices, Keys and XY play: the one the device bar
            // shows, on the screen too.
            "session.pick" => track().map(|t| ui.set_focus_track(t)),
            // On a deck of its own, or back in the Session only.
            "session.deck" => track().and_then(|t| {
                let action = match int("deck") {
                    Some(0) => "back".to_string(),
                    Some(d @ 1..=4) => format!("deck-{d}"),
                    _ => return Err("No such deck".into()),
                };
                crate::session::track_action(app, t, &action);
                Ok(())
            }),
            // Knobs of a track's devices, by place in its chain: the
            // Devices view's and the XY balls' (several at once).
            "session.knobs" => (|| {
                let list = params["list"]
                    .as_array()
                    .ok_or_else(|| "Missing knobs".to_string())?;
                let n = ui.get_tracks().row_count();
                for k in list.iter().take(16) {
                    let at = |i: usize| k[i].as_u64().map(|v| v as usize);
                    if let (Some(t), Some(d), Some(knob), Some(v)) =
                        (at(0), at(1), at(2), k[3].as_f64())
                    {
                        if t < n {
                            crate::session::set_knob(t, d, knob, v.clamp(0.0, 1.0) as f32);
                        }
                    }
                }
                Ok(())
            })(),
            "session.switch" => int("d")
                .zip(int("k"))
                .ok_or("Missing knob".into())
                .map(|(d, k)| ui.invoke_device_switch(d, k)),
            "session.device_on" => int("d")
                .ok_or("Missing device".into())
                .map(|d| ui.invoke_device_on(d, params["on"].as_bool().unwrap_or(true))),
            _ => Err(format!("Unknown request {method}")),
        };
        // Show the change on the page straight away.
        self.last_state = Instant::now() - STATE_EVERY;
        Some(result.map(|()| Value::Bool(true)))
    }

    /// Pushes what changed.
    pub fn publish(&mut self, server: &Server, app: &AppWindow) {
        let now = Instant::now();
        let ui = app.global::<SessionUi>();
        if now.duration_since(self.last_state) >= STATE_EVERY {
            self.last_state = now;
            server.publish("session", state(&ui));
        }
        if now.duration_since(self.last_live) >= LIVE_EVERY {
            self.last_live = now;
            server.publish("session_live", live(&ui));
        }
    }
}

fn hex(c: slint::Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue())
}

fn round3(v: f32) -> f64 {
    (f64::from(v) * 1000.0).round() / 1000.0
}

/// Everything but the meters and progress.
fn state(ui: &SessionUi) -> Value {
    if !ui.get_open() {
        return json!({"open": false});
    }
    let tracks = ui.get_tracks();
    let returns = ui.get_returns();
    let strip = |t: &crate::SessionTrack| {
        json!({
            "vol": round3(t.volume),
            "pan": round3(t.pan),
            "pan_text": t.pan_text.as_str(),
            "mute": t.mute,
            "solo": t.solo,
            "cue": t.cue,
            "a": round3(t.send_a),
            "b": round3(t.send_b),
        })
    };
    let track_list: Vec<Value> = tracks
        .iter()
        .map(|t| {
            let mut v = strip(&t);
            v["name"] = t.name.as_str().into();
            v["color"] = hex(t.color).into();
            v["midi"] = (t.kind.as_str() != "AUDIO").into();
            v["devices"] = t.devices.as_str().into();
            v["deck"] = t.deck.into();
            v["armed"] = t.armed.into();
            v["can_arm"] = t.can_arm.into();
            v["warning"] = (!t.warning.is_empty()).into();
            v
        })
        .collect();
    let return_list: Vec<Value> = returns
        .iter()
        .map(|r| {
            let mut v = strip(&r);
            v["name"] = r.name.as_str().into();
            v
        })
        .collect();
    let n = tracks.row_count();
    let slots: Vec<Value> = ui
        .get_slots()
        .iter()
        .map(|s| {
            json!([
                s.name.as_str(),
                s.state,
                if s.own { hex(s.color) } else { String::new() }
            ])
        })
        .collect();
    let scenes: Vec<Value> = ui
        .get_scene_rows()
        .iter()
        .map(|s| {
            json!([
                s.name.as_str(),
                if s.own { hex(s.color) } else { String::new() }
            ])
        })
        .collect();
    let devices: Vec<Value> = ui
        .get_devices()
        .iter()
        .map(|d| {
            let knobs: Vec<Value> = d
                .knobs
                .iter()
                .map(|k| json!([k.name.as_str(), k.text.as_str(), round3(k.value), k.bipolar, k.switch]))
                .collect();
            json!({"name": d.name.as_str(), "kind": d.kind.as_str(), "on": d.on, "rack": d.rack, "knobs": knobs})
        })
        .collect();
    let picked = ui.get_device_track();
    let key_scale = usize::try_from(ui.get_key_scale())
        .unwrap_or(0)
        .min(SCALES.len() - 1);
    // A drum track's pads: their sounds' names and notes, bottom left first.
    let drums = usize::try_from(picked)
        .ok()
        .and_then(|t| crate::session::with_controls(|c| drums(c, t)))
        .flatten();
    json!({
        "open": true,
        "name": ui.get_name().as_str(),
        "playing": ui.get_playing(),
        "tempo": ui.get_tempo_text().as_str(),
        "quantize": ui.get_quantize_text().as_str(),
        "quantizes": ui.get_quantize_options().iter().map(|q| q.to_string()).collect::<Vec<_>>(),
        "key_root": ui.get_key_root(),
        "key_scale": key_scale,
        "key_text": ui.get_key_text().as_str(),
        "scale_steps": SCALES[key_scale].steps,
        "scales": SCALES.iter().map(|s| s.name).collect::<Vec<_>>(),
        "tracks": track_list,
        "returns": return_list,
        "main": {"vol": round3(ui.get_main_volume())},
        "scenes": scenes,
        "slots": slots,
        "width": n,
        "picked": picked,
        "devices": devices,
        "drums": drums,
    })
}

/// A drum track's 16 pads as [name, note], or None for other tracks.
fn drums(c: &Arc<Controls>, t: usize) -> Option<Vec<Value>> {
    let info = c.tracks();
    if !info.get(t)?.drums() {
        return None;
    }
    Some(
        (0..16)
            .filter_map(|i| Some(json!([c.drum_name(t, i), c.drum_note(t, i)?])))
            .collect(),
    )
}

/// The moving parts: clip progress, meters and the beat.
fn live(ui: &SessionUi) -> Value {
    if !ui.get_open() {
        return Value::Null;
    }
    let beat = crate::session::with_controls(|c| c.monitor.beat()).unwrap_or(0.0);
    let meter = |t: &crate::SessionTrack| {
        json!([
            round3(t.level),
            round3(t.level_r),
            round3(t.peak.max(-120.0))
        ])
    };
    json!({
        "beat": (beat * 100.0).round() / 100.0,
        "progress": ui.get_tracks().iter().map(|t| round3(t.progress)).collect::<Vec<_>>(),
        "stopping": ui.get_tracks().iter().map(|t| t.stopping).collect::<Vec<_>>(),
        "meters": ui.get_tracks().iter().map(|t| meter(&t)).collect::<Vec<_>>(),
        "returns": ui.get_returns().iter().map(|t| meter(&t)).collect::<Vec<_>>(),
        "main": [round3(ui.get_main_level()), round3(ui.get_main_level_r()), round3(ui.get_main_peak().max(-120.0))],
    })
}

/// A finger held on the page's keys or pads: the set and track it plays,
/// and its note. Its moves and release go there even when the picked
/// track changed meanwhile.
struct Finger {
    controls: Arc<Controls>,
    track: usize,
    pitch: u8,
}

/// Fingers held, by phone and the page's finger id.
static FINGERS: Mutex<Option<HashMap<(u64, i64), Finger>>> = Mutex::new(None);

/// Plays a note message from the page (see [`opendj_remote::NoteSink`]).
/// Moves go to the note's own expression; the engine decides how the
/// instrument hears it (channel bend, CC 74 and pressure while one key
/// holds the track, per-note where the instrument takes it).
pub fn notes(client: u64, method: &str, params: &Value) {
    let Ok(mut fingers) = FINGERS.lock() else {
        return;
    };
    let fingers = fingers.get_or_insert_with(HashMap::new);
    let id = params["f"].as_i64().unwrap_or(0);
    match method {
        "note.on" => {
            // The same finger again before its release: that note ends.
            if let Some(old) = fingers.remove(&(client, id)) {
                release(old);
            }
            let Some(controls) = CONTROLS.lock().ok().and_then(|c| c.clone()) else {
                return;
            };
            let (Some(track), Some(pitch)) = (
                params["t"].as_u64().map(|t| t as usize),
                params["p"]
                    .as_u64()
                    .and_then(|p| u8::try_from(p).ok())
                    .filter(|&p| p < 128),
            ) else {
                return;
            };
            let velocity = params["v"].as_f64().unwrap_or(0.8).clamp(0.01, 1.0) as f32;
            controls.note(track, pitch, velocity);
            fingers.insert(
                (client, id),
                Finger {
                    controls,
                    track,
                    pitch,
                },
            );
        }
        "note.move" => {
            if let Some(f) = fingers.get(&(client, id)) {
                let (bend, slide, press) = expression(params);
                f.controls
                    .note_expression(f.track, f.pitch, bend, slide, press);
            }
        }
        "note.off" => {
            if let Some(f) = fingers.remove(&(client, id)) {
                release(f);
            }
        }
        // The phone went away: every note it held ends.
        "note.gone" => {
            let held: Vec<_> = fingers.keys().filter(|k| k.0 == client).copied().collect();
            for k in held {
                if let Some(f) = fingers.remove(&k) {
                    release(f);
                }
            }
        }
        _ => {}
    }
}

fn release(f: Finger) {
    f.controls.note(f.track, f.pitch, 0.0);
}

/// A finger's move: bend in semitones from its note, slide and pressure
/// 0..1. A value the page left out is at rest.
fn expression(params: &Value) -> (f32, f32, f32) {
    let get = |k: &str| params[k].as_f64().unwrap_or(0.0) as f32;
    (
        get("bend").clamp(-48.0, 48.0),
        get("slide").clamp(0.0, 1.0),
        get("press").clamp(0.0, 1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_are_kept_in_range() {
        assert_eq!(
            expression(&json!({"bend": 1.5, "slide": 2.0, "press": -1.0})),
            (1.5, 1.0, 0.0)
        );
        assert_eq!(expression(&json!({})), (0.0, 0.0, 0.0));
        assert_eq!(expression(&json!({"bend": -99.0})).0, -48.0);
    }
}

//! Settings › Instruments & plugins › Hardware synths: the hardware synths and other MIDI instruments
//! the DJ owns, added here before the Jam list shows them, each with its
//! setup (the one the deck's SETUP panel edits; see
//! `crate::hardware_synths`).

use super::*;
use crate::hardware_synths::{self, Change};
use opendj_i18n::{tr, tr_str};

/// Input gain steps offered, in dB (the deck's knob goes to +18).
const GAINS_DB: [f64; 7] = [0.0, 3.0, 6.0, 9.0, 12.0, 15.0, 18.0];
/// Latencies offered, in ms.
const LATENCIES_MS: [f64; 16] = [
    0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 75.0, 100.0, 150.0,
];
/// The pick row's first line, before anything is picked.
const PICK_PROMPT: &str = "Pick an instrument…";
const OTHER_CHOICE: &str = "Other MIDI instrument";

/// The place in `steps` nearest `v`.
fn nearest(steps: &[f64], v: f64) -> i32 {
    steps
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - v).abs().total_cmp(&(b.1 - v).abs()))
        .map_or(0, |(i, _)| i as i32)
}

impl Prefs {
    /// The page: a line for each known synth plugged in but not added,
    /// the added instruments (the open one, or every one for a search,
    /// with its setup under it), then + to add one.
    pub(super) fn instruments_page(&self, all: bool) -> Vec<PrefItem> {
        let mut items = Vec::new();
        for (id, name) in hardware_synths::found() {
            items.push(PrefItem {
                action: tr!("Add").into(),
                ..item(
                    &format!("instr_found:{id}"),
                    BUTTON,
                    &tr!("{} is plugged in", name),
                    &tr!("Add it to play it from the Jam list."),
                )
            });
        }
        let listed = hardware_synths::added_list();
        items.push(item("", HEADING, &tr!("Your instruments"), ""));
        if listed.is_empty() {
            items.push(item(
                "",
                NOTE,
                "",
                &tr!(
                    "Add the synths you own to play them from the Jam list: openDJ sends them \
                 notes, knobs and clock over MIDI and plays their sound from an audio input."
                ),
            ));
        }
        for l in &listed {
            let open = all || self.open_instrument.as_deref() == Some(l.id.as_str());
            let mut detail = if l.other {
                "Other MIDI instrument".to_string()
            } else {
                l.maker.clone()
            };
            if l.beta {
                detail.push_str(" · Beta");
            }
            detail.push_str(if l.plugged_in {
                " · Connected"
            } else {
                " · Not plugged in"
            });
            if !l.input.is_empty() {
                detail.push_str(&format!(" · {}", l.input));
            }
            items.push(PrefItem {
                on: crate::instruments::hardware_starred(&l.id),
                chosen: if l.plugged_in { 1 } else { 0 },
                action: if open { "▾" } else { "▸" }.into(),
                value: "star".into(),
                ..item(&format!("instr:{}", l.id), SOURCE_ROW, &l.name, &detail)
            });
            if open {
                items.extend(self.instrument_setup(&l.id, l.beta));
            }
        }
        if self.adding_instrument {
            let mut choices = vec![PICK_PROMPT.to_string()];
            choices.extend(
                hardware_synths::addable()
                    .into_iter()
                    .map(|(_, label, beta)| {
                        if beta {
                            format!("{label} (Beta)")
                        } else {
                            label
                        }
                    }),
            );
            choices.push(OTHER_CHOICE.into());
            items.push(PrefItem {
                choices: strings(&choices),
                chosen: 0,
                ..item("instr_pick", PICK_ROW, &tr!("Add instrument"), "")
            });
        } else {
            items.push(item(
                "instr_add",
                ADD_ROW,
                &tr!("Add instrument"),
                &tr!(
                    "A synth openDJ knows (named knobs and presets), or any other MIDI instrument."
                ),
            ));
        }
        items
    }

    /// The rows under an open instrument: its setup, then Remove.
    fn instrument_setup(&self, id: &str, beta: bool) -> Vec<PrefItem> {
        let Some(v) = hardware_synths::setup_view(id) else {
            return Vec::new();
        };
        let mut items = Vec::new();
        if beta {
            items.push(item(
                "",
                NOTE,
                "",
                &tr!("Beta: written from the synth's published MIDI chart and not yet tried on one. \
                 Tell us how it plays."),
            ));
        }
        if v.other {
            items.push(PrefItem {
                value: v.name.as_str().into(),
                ..item(&format!("instr_name:{id}"), TEXT, &tr!("Name"), "")
            });
            items.push(PrefItem {
                choices: strings(&[tr!("Mono"), tr!("Stereo")]),
                chosen: i32::from(v.stereo),
                ..item(
                    &format!("instr_sound:{id}"),
                    SEGMENTED,
                    &tr!("Sound"),
                    &tr!("Its line out: one input, or a pair."),
                )
            });
        }
        let none = |list: &[String]| list.is_empty();
        items.push(PrefItem {
            value: if v.port < 0 {
                if none(&v.ports) {
                    tr_str!("No MIDI outputs").into()
                } else {
                    tr_str!("Pick one").into()
                }
            } else {
                Default::default()
            },
            choices: strings(&v.ports),
            chosen: v.port.max(0),
            ..item(
                &format!("instr_port:{id}"),
                MENU,
                &tr!("MIDI out"),
                &tr!("Where its notes, knobs and clock go: its USB port, or a MIDI interface's."),
            )
        });
        items.push(PrefItem {
            choices: strings(&(1..=16).map(|c| c.to_string()).collect::<Vec<_>>()),
            chosen: i32::from(v.channel),
            ..item(&format!("instr_channel:{id}"), MENU, &tr!("Channel"), "")
        });
        items.push(PrefItem {
            choices: strings(&v.devices),
            chosen: v.device,
            ..item(
                &format!("instr_device:{id}"),
                MENU,
                &tr!("Audio interface"),
                &tr!("The interface its line out is plugged into."),
            )
        });
        if v.device > 0 {
            items.push(PrefItem {
                value: if v.input < 0 {
                    tr_str!("Pick one").into()
                } else {
                    Default::default()
                },
                choices: strings(&v.inputs),
                chosen: v.input.max(0),
                ..item(&format!("instr_input:{id}"), MENU, &tr!("Audio in"), "")
            });
        }
        items.push(PrefItem {
            choices: strings(
                &GAINS_DB
                    .iter()
                    .map(|g| format!("+{g:.0} dB"))
                    .collect::<Vec<_>>(),
            ),
            chosen: nearest(&GAINS_DB, v.gain_db),
            ..item(
                &format!("instr_gain:{id}"),
                MENU,
                &tr!("Input gain"),
                &tr!("Lifts a quiet line out to the level of a track."),
            )
        });
        items.push(PrefItem {
            on: v.limit,
            ..item(
                &format!("instr_limit:{id}"),
                SWITCH,
                &tr!("Limiter"),
                &tr!("Keeps the gain from clipping."),
            )
        });
        items.push(PrefItem {
            choices: strings(
                &LATENCIES_MS
                    .iter()
                    .map(|l| format!("{l:.0} ms"))
                    .collect::<Vec<_>>(),
            ),
            chosen: nearest(&LATENCIES_MS, v.latency),
            ..item(
                &format!("instr_latency:{id}"),
                MENU,
                &tr!("Latency"),
                &tr!(
                    "How long its sound takes to come back. Sequenced notes go out this much \
                 early so they land on the beat."
                ),
            )
        });
        items.push(PrefItem {
            on: v.clock,
            ..item(
                &format!("instr_clock:{id}"),
                SWITCH,
                &tr!("Send clock"),
                &tr!(
                    "MIDI clock and Start/Stop follow the deck it plays on, so its own \
                 sequencer and arpeggiator run with the mix."
                ),
            )
        });
        let asking = self.removing_instrument.as_deref() == Some(id);
        items.push(PrefItem {
            action: if asking {
                tr_str!("Remove now")
            } else {
                tr_str!("Remove")
            }
            .into(),
            ..item(
                &format!("instr_remove:{id}"),
                BUTTON,
                &tr!("Remove from openDJ"),
                &if asking {
                    tr!("Its setup is forgotten. Press again to remove it.")
                } else {
                    tr!("It leaves the Jam list. Add it again any time.")
                },
            )
        });
        items
    }

    /// A switch or star on the page; true when it was one.
    pub(super) fn instruments_toggled(&mut self, id: &str, on: bool) -> bool {
        if let Some(i) = id.strip_prefix("instr:") {
            if let Some(app) = self.app.upgrade() {
                crate::instruments::set_hardware_starred(&app, i, on);
            }
        } else if let Some(i) = id.strip_prefix("instr_limit:") {
            hardware_synths::change(i, Change::Limit(on));
        } else if let Some(i) = id.strip_prefix("instr_clock:") {
            hardware_synths::change(i, Change::Clock(on));
        } else {
            return false;
        }
        self.refresh();
        true
    }

    /// A menu or segmented pick on the page; true when it was one.
    pub(super) fn instruments_picked(&mut self, id: &str, index: usize) -> bool {
        if id == "instr_pick" {
            if index == 0 {
                return true;
            }
            let addable = hardware_synths::addable();
            let added = match addable.get(index - 1) {
                Some((pid, _, _)) => hardware_synths::add(Some(pid)),
                None => hardware_synths::add(None),
            };
            self.adding_instrument = false;
            self.open_instrument = added;
            self.refresh();
            return true;
        }
        let Some((what, i)) = id.split_once(':') else {
            return false;
        };
        let view = || hardware_synths::setup_view(i);
        let change = match what {
            "instr_port" => view()
                .and_then(|v| v.port_names.get(index).cloned())
                .map(Change::Port),
            "instr_channel" => Some(Change::Channel(index.min(15) as u8)),
            "instr_device" => view()
                .and_then(|v| v.device_names.get(index).cloned())
                .map(Change::Device),
            "instr_input" => Some(Change::Input(index as u16)),
            "instr_gain" => GAINS_DB.get(index).map(|&g| Change::GainDb(g)),
            "instr_latency" => LATENCIES_MS.get(index).map(|&l| Change::Latency(l)),
            "instr_sound" => Some(Change::Stereo(index == 1)),
            _ => return false,
        };
        if let Some(c) = change {
            hardware_synths::change(i, c);
        }
        self.refresh();
        true
    }

    /// Typing an Other MIDI instrument's name; true when it was that.
    pub(super) fn instruments_typed(&mut self, id: &str, text: &str) -> bool {
        let Some(i) = id.strip_prefix("instr_name:") else {
            return false;
        };
        hardware_synths::change(i, Change::Name(text.to_string()));
        true
    }

    /// A button, a fold or + on the page; true when it was one.
    pub(super) fn instruments_pressed(&mut self, id: &str) -> bool {
        if id == "instr_add" {
            self.adding_instrument = true;
        } else if id == "instr_pick#remove" {
            self.adding_instrument = false;
        } else if let Some(i) = id
            .strip_prefix("instr:")
            .and_then(|i| i.strip_suffix("#fold"))
        {
            self.removing_instrument = None;
            self.open_instrument =
                (self.open_instrument.as_deref() != Some(i)).then(|| i.to_string());
        } else if let Some(pid) = id.strip_prefix("instr_found:") {
            self.open_instrument = hardware_synths::add(Some(pid));
        } else if let Some(i) = id.strip_prefix("instr_remove:") {
            if self.removing_instrument.as_deref() == Some(i) {
                hardware_synths::remove(i);
                self.removing_instrument = None;
                self.open_instrument = None;
                if let Some(app) = self.app.upgrade() {
                    crate::instruments::set_hardware_starred(&app, i, false);
                }
            } else {
                self.removing_instrument = Some(i.to_string());
            }
        } else {
            return false;
        }
        self.refresh();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_picks_the_nearest_step() {
        assert_eq!(nearest(&GAINS_DB, 0.0), 0);
        assert_eq!(nearest(&GAINS_DB, 7.9), 3);
        assert_eq!(nearest(&LATENCIES_MS, 10.0), 5);
        assert_eq!(nearest(&LATENCIES_MS, 500.0), 15);
    }
}

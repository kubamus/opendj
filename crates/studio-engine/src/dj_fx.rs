//! DJ FX: one of openDJ's effect units as a device, so a recorded set
//! rebuilt in the Arrangement keeps the deck effects heard on the
//! recording. Three slots, each an openDJ effect switched on and off with
//! its four parameters, run one after the other, then the unit's dry/wet.
//! It runs openDJ's own effects (see [`SoloEffect`]).
//!
//! The settings are the values openDJ's controls hold, so the control
//! log's moves become automation as they are: a slot's effect is its
//! `loaded_effect` number, its parameters its `parameterK` values.

use std::sync::OnceLock;

use opendj_engine::{effect_name, parameter_names, SoloEffect, AVAILABLE_EFFECTS, MAX_PARAMETERS};

use crate::devices::{Param, Unit};

/// A unit's slots.
pub const SLOTS: usize = 3;
/// Settings per slot: the effect, on, then its parameters.
pub const PER_SLOT: usize = 2 + MAX_PARAMETERS;
/// The dry/wet setting, after the slots'.
pub const MIX: usize = SLOTS * PER_SLOT;

/// Slot `slot`'s effect setting.
pub const fn effect(slot: usize) -> usize {
    slot * PER_SLOT
}

/// Slot `slot`'s on/off setting.
pub const fn on(slot: usize) -> usize {
    slot * PER_SLOT + 1
}

/// Slot `slot`'s parameter `k` (from 0).
pub const fn parameter(slot: usize, k: usize) -> usize {
    slot * PER_SLOT + 2 + k
}

/// The effect picker's names: none, then openDJ's effects by number.
fn effect_names() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        std::iter::once("None")
            .chain(AVAILABLE_EFFECTS.iter().copied())
            .collect()
    })
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DjFxSlot {
    /// openDJ's `loaded_effect` number: 0 none, 1.. [`AVAILABLE_EFFECTS`].
    pub effect: usize,
    pub on: bool,
    pub params: [f32; MAX_PARAMETERS],
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DjFxSettings {
    pub slots: [DjFxSlot; SLOTS],
    /// Dry/wet, 0..1.
    pub mix: f32,
}

impl Default for DjFxSettings {
    fn default() -> Self {
        DjFxSettings {
            slots: Default::default(),
            mix: 1.0,
        }
    }
}

impl DjFxSettings {
    pub fn summary(&self) -> String {
        let used: Vec<&str> = self
            .slots
            .iter()
            .map(|s| effect_name(s.effect as f64))
            .filter(|n| !n.is_empty())
            .collect();
        if used.is_empty() {
            "No effects".into()
        } else {
            used.join(" · ")
        }
    }

    pub fn params(&self) -> Vec<Param> {
        let mut out = Vec::with_capacity(MIX + 1);
        for (k, s) in self.slots.iter().enumerate() {
            let n = k + 1;
            out.push(Param::choice(
                format!("FX {n}"),
                s.effect.min(AVAILABLE_EFFECTS.len()),
                effect_names(),
            ));
            out.push(Param::toggle(format!("FX {n} On"), s.on));
            let names = parameter_names(s.effect as f64);
            for (p, v) in s.params.iter().enumerate() {
                let name = names.get(p).copied().unwrap_or("—");
                out.push(Param::knob(
                    format!("{n} {name}"),
                    *v,
                    0.0,
                    1.0,
                    Unit::Percent,
                ));
            }
        }
        out.push(Param::knob("Mix", self.mix, 0.0, 1.0, Unit::Percent));
        out
    }

    /// Never allocates, so the audio thread runs it too.
    pub fn set(&mut self, i: usize, v: f32) {
        if i == MIX {
            self.mix = v.clamp(0.0, 1.0);
            return;
        }
        let Some(s) = self.slots.get_mut(i / PER_SLOT) else {
            return;
        };
        match i % PER_SLOT {
            0 => s.effect = (v.round().max(0.0) as usize).min(AVAILABLE_EFFECTS.len()),
            1 => s.on = v > 0.5,
            k => s.params[k - 2] = v.clamp(0.0, 1.0),
        }
    }
}

/// The device as the audio thread runs it.
pub struct DjFx {
    s: DjFxSettings,
    fx: [SoloEffect; SLOTS],
    /// The dry/wet, gliding.
    mix: f32,
}

impl DjFx {
    pub fn new(s: &DjFxSettings, rate: f64) -> DjFx {
        DjFx {
            s: s.clone(),
            fx: std::array::from_fn(|_| SoloEffect::new(rate)),
            mix: s.mix,
        }
    }

    pub fn set(&mut self, i: usize, v: f32) {
        self.s.set(i, v);
    }

    /// Processes `buf` in place; `tempo` times the synced effects.
    pub fn process(&mut self, buf: &mut [[f32; 2]], tempo: f64) {
        let beat = 60.0 / tempo.max(1.0);
        for (fx, s) in self.fx.iter_mut().zip(&self.s.slots) {
            fx.prepare(s.effect, s.on, &s.params, beat);
        }
        if !self.fx.iter().any(SoloEffect::active) {
            self.mix = self.s.mix;
            return;
        }
        let to = self.s.mix;
        for f in buf.iter_mut() {
            self.mix += (to - self.mix) * 0.004;
            let mut y = *f;
            for fx in &mut self.fx {
                y = fx.process(y);
            }
            for c in 0..2 {
                f[c] += (y[c] - f[c]) * self.mix;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|i| {
                let v = (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5;
                [v, v]
            })
            .collect()
    }

    #[test]
    fn off_passes_and_on_changes_the_sound() {
        let mut s = DjFxSettings::default();
        s.slots[0].effect = 5; // Bitcrusher
        s.slots[0].params = [0.1, 0.1, 0.0, 0.0];
        let dry = tone(4800);
        let mut buf = dry.clone();
        let mut fx = DjFx::new(&s, 48_000.0);
        fx.process(&mut buf, 120.0);
        assert_eq!(buf, dry, "off: untouched");
        fx.set(on(0), 1.0);
        let mut buf = dry.clone();
        fx.process(&mut buf, 120.0);
        let diff: f32 = buf[1000..]
            .iter()
            .zip(&dry[1000..])
            .map(|(a, b)| (a[0] - b[0]).abs())
            .sum();
        assert!(diff > 1.0, "on: crushed ({diff})");
    }

    #[test]
    fn settings_round_trip_through_their_indices() {
        let mut s = DjFxSettings::default();
        s.set(effect(2), 1.0);
        s.set(on(2), 1.0);
        s.set(parameter(2, 3), 0.25);
        s.set(MIX, 0.5);
        assert_eq!(s.slots[2].effect, 1);
        assert!(s.slots[2].on);
        assert_eq!(s.slots[2].params[3], 0.25);
        let p = s.params();
        assert_eq!(p.len(), MIX + 1);
        assert_eq!(p[effect(2)].value, 1.0);
        assert_eq!(p[MIX].value, 0.5);
        assert_eq!(s.summary(), "Echo");
    }
}

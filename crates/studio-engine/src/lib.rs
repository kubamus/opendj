//! openDJ Studio's engine: tracks of clips and scenes, the clock (its own,
//! Ableton Link, or a leader's beat), built-in devices and plug-ins, and
//! Live sets. No sound card, MIDI port or UI here, so the Studio app and
//! openDJ's Session deck both run it.
//!
//! [`engine::Studio`] renders on the audio thread; [`engine::Remote`] is
//! the UI's end: commands in, the [`engine::Monitor`] to read.

pub mod align;
pub mod als;
pub mod als_write;
pub mod analog;
pub mod arrangement;
pub mod autofilter;
pub mod clip;
pub mod collect;
pub mod control;
pub mod conv;
pub mod dawproject;
pub mod devices;
pub mod dj_fx;
pub mod dj_mixer;
pub mod drift;
pub mod drum_sampler;
pub mod drum_synth;
pub mod engine;
pub mod fm_synth;
pub mod freeze;
pub mod fx;
pub mod guitar_dev;
pub mod kit;
pub mod limiter;
#[cfg(feature = "link")]
pub mod link;
pub mod midifx;
pub mod note_edit;
/// Without Ableton Link (openDJ's Session): a clock that can't exist, so
/// the engine's Link paths compile away.
#[cfg(not(feature = "link"))]
pub mod link {
    use crate::engine::Span;

    pub enum LinkClock {}

    impl LinkClock {
        pub fn begin(&mut self, _frames: usize) -> Option<Span> {
            match *self {}
        }

        pub fn set_tempo(&mut self, _bpm: f64) {
            match *self {}
        }
    }
}
mod akwf_tables;
pub mod peaks;
pub mod plugins;
#[cfg(test)]
mod quality;
pub mod rack;
pub mod recording;
pub mod recovery;
pub mod sample_view;
pub mod saturator;
pub mod scale;
pub mod session;
pub mod set_file;
pub mod simpler;
pub mod sound;
pub mod steps;
pub mod stock_fx;
pub mod stream;
pub mod synth_profile;
pub mod takes;
pub mod tracklist;
pub mod wavetable;

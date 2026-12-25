//! Timecode vinyl driving a deck, with timecode from the decoder crate's
//! generator coming in as an input device would send it.

use std::sync::atomic::AtomicUsize;

use opendj_timecode::{Format, Generator, Lookup};

use super::*;
use crate::vinyl::{
    build_decoder, VinylSetup, CUEING_CUE, CUEING_HOTCUE, MODE_CONSTANT, MODE_RELATIVE,
    STATUS_NO_SIGNAL, STATUS_OFF, STATUS_OK, STATUS_SPEED,
};

const SR: f64 = 48_000.0;
const BUFFER: usize = 512;

/// A turntable: a generator playing Serato CV02 side A into deck 1's
/// timecode input.
struct Turntable {
    generator: Generator,
    tx: rtrb::Producer<f32>,
    /// The record's speed, in multiples of normal speed.
    speed: f64,
    /// The needle is up: silence.
    lifted: bool,
}

impl Turntable {
    /// Renders one buffer into the input.
    fn spin(&mut self) {
        let mut buf = vec![0.0f32; BUFFER * 2];
        if !self.lifted {
            self.generator.render(self.speed, &mut buf);
        }
        for v in buf {
            let _ = self.tx.push(v);
        }
    }

    fn seconds(&self) -> f64 {
        self.generator.position_ms() / 1000.0
    }
}

/// An engine with a minute-long track on deck 1 and a turntable wired to
/// it, with vinyl control on.
/// Boxed so the large engine stays off the test thread's stack, as in
/// `setup` in `tests.rs`.
fn rig() -> (Arc<ControlRegistry>, Box<Engine>, EngineInput, Turntable) {
    rig_with(0.0)
}

/// [`rig`] with `lead_in` seconds of record before the track.
fn rig_with(lead_in: f64) -> (Arc<ControlRegistry>, Box<Engine>, EngineInput, Turntable) {
    let reg = ControlRegistry::new();
    let (mut engine, mut input) = Engine::new(&reg, SR);
    let seconds = 60.0;
    let mut t = (*crate::synth::sample_library()[0]).clone();
    let frames = (0..(SR * seconds) as usize)
        .map(|i| {
            let v = (2.0 * std::f64::consts::PI * 220.0 * i as f64 / SR).sin() as f32 * 0.5;
            [v, v]
        })
        .collect();
    t.audio = Some(Arc::new(Audio::from_frames(SR as u32, frames)));
    t.duration = seconds;
    let track = Arc::new(crate::loader::prepare(&t).unwrap());
    input.send(Command::Load { deck: 0, track }).ok().unwrap();
    let setup = VinylSetup {
        timecode: "serato_2a".into(),
        rpm45: false,
        phono: false,
        lead_in,
    };
    assert!(engine
        .set_vinyl_decoder(0, Some(build_decoder(&setup, SR).unwrap()), lead_in)
        .is_none());
    let (tx, rx) = rtrb::RingBuffer::new(48_000);
    let feed = InputFeed {
        rx,
        period: Arc::new(AtomicUsize::new(BUFFER)),
        queued: Arc::default(),
    };
    assert!(engine.set_vinyl_feed(0, Some(feed)).is_none());
    reg.get("[Channel1]", "vinylcontrol_enabled")
        .unwrap()
        .set(1.0);
    let lookup = Arc::new(Lookup::build(Format::from_name("serato_2a").unwrap()));
    let mut generator = Generator::new(lookup, SR as u32);
    generator.set_position_ms(10_000.0);
    let turntable = Turntable {
        generator,
        tx,
        speed: 1.0,
        lifted: false,
    };
    (reg, Box::new(engine), input, turntable)
}

/// Plays the record for `seconds`, a buffer at a time.
fn spin(engine: &mut Engine, turntable: &mut Turntable, seconds: f64) {
    let mut out = vec![0.0f32; BUFFER * 2];
    for _ in 0..(seconds * SR / BUFFER as f64).ceil() as usize {
        turntable.spin();
        engine.process(&mut out, 2);
    }
}

fn control(reg: &ControlRegistry, item: &str) -> f64 {
    reg.get("[Channel1]", item).unwrap().get()
}

fn set(reg: &ControlRegistry, item: &str, value: f64) {
    reg.get("[Channel1]", item).unwrap().set(value);
}

#[test]
fn the_deck_plays_where_and_as_fast_as_the_record() {
    let (reg, mut engine, _input, mut tt) = rig();
    spin(&mut engine, &mut tt, 2.0);
    assert_eq!(control(&reg, "vinylcontrol_status"), STATUS_OK);
    assert_eq!(control(&reg, "play"), 1.0);
    let d = &engine.decks[0];
    assert!(
        (d.seconds() - tt.seconds()).abs() < 0.03,
        "deck {} record {}",
        d.seconds(),
        tt.seconds()
    );
    assert!((d.velocity - 1.0).abs() < 0.02, "speed {}", d.velocity);

    // +8% on the pitch fader of the turntable.
    tt.speed = 1.08;
    spin(&mut engine, &mut tt, 2.0);
    let d = &engine.decks[0];
    assert!((d.velocity - 1.08).abs() < 0.02, "speed {}", d.velocity);
    assert!((d.seconds() - tt.seconds()).abs() < 0.03);

    // Backwards.
    tt.speed = -1.0;
    spin(&mut engine, &mut tt, 1.0);
    let d = &engine.decks[0];
    assert!((d.velocity + 1.0).abs() < 0.05, "speed {}", d.velocity);
    assert!((d.seconds() - tt.seconds()).abs() < 0.05);
}

#[test]
fn a_needle_drop_jumps_the_deck_in_absolute_mode_only() {
    let (reg, mut engine, _input, mut tt) = rig();
    spin(&mut engine, &mut tt, 1.0);
    tt.generator.set_position_ms(40_000.0);
    spin(&mut engine, &mut tt, 1.0);
    let at = engine.decks[0].seconds();
    assert!(
        (at - tt.seconds()).abs() < 0.03,
        "deck {at} record {}",
        tt.seconds()
    );

    reg.get("[Channel1]", "vinylcontrol_mode")
        .unwrap()
        .set(MODE_RELATIVE as f64);
    spin(&mut engine, &mut tt, 0.5);
    let before = engine.decks[0].seconds();
    tt.generator.set_position_ms(5_000.0);
    spin(&mut engine, &mut tt, 1.0);
    let after = engine.decks[0].seconds();
    // The track carries on at the record's speed from where it was.
    assert!((after - before - 1.0).abs() < 0.1, "{before} -> {after}");
}

#[test]
fn lifting_the_needle_stops_the_deck_where_it_is() {
    let (reg, mut engine, _input, mut tt) = rig();
    spin(&mut engine, &mut tt, 1.0);
    tt.lifted = true;
    spin(&mut engine, &mut tt, 0.5);
    assert_eq!(control(&reg, "vinylcontrol_status"), STATUS_NO_SIGNAL);
    assert_eq!(control(&reg, "play"), 0.0);
    let at = engine.decks[0].seconds();
    spin(&mut engine, &mut tt, 0.5);
    assert_eq!(engine.decks[0].seconds(), at);
    // Down again, somewhere else: the deck goes there and plays.
    tt.lifted = false;
    tt.generator.set_position_ms(30_000.0);
    spin(&mut engine, &mut tt, 1.0);
    assert_eq!(control(&reg, "play"), 1.0);
    assert!((engine.decks[0].seconds() - tt.seconds()).abs() < 0.03);
}

#[test]
fn switched_off_the_record_lets_the_deck_be() {
    let (reg, mut engine, _input, mut tt) = rig();
    reg.get("[Channel1]", "vinylcontrol_enabled")
        .unwrap()
        .set(0.0);
    spin(&mut engine, &mut tt, 0.1);
    // Loaded and cued, it stays there while the record turns.
    let cued = engine.decks[0].seconds();
    spin(&mut engine, &mut tt, 1.0);
    assert_eq!(control(&reg, "vinylcontrol_status"), STATUS_OFF);
    assert_eq!(control(&reg, "play"), 0.0);
    assert_eq!(engine.decks[0].seconds(), cued);
}

#[test]
fn the_lead_in_holds_the_deck_at_the_start() {
    let (reg, mut engine, _input, mut tt) = rig_with(5.0);
    tt.generator.set_position_ms(2_000.0);
    spin(&mut engine, &mut tt, 1.0);
    // Three seconds into the record, two before the track.
    assert_eq!(engine.decks[0].seconds(), 0.0);
    assert_eq!(control(&reg, "play"), 0.0);
    spin(&mut engine, &mut tt, 3.0);
    // Past the lead-in, the track plays from its start.
    assert_eq!(control(&reg, "play"), 1.0);
    let at = engine.decks[0].seconds();
    assert!((at - (tt.seconds() - 5.0)).abs() < 0.05, "deck {at}");
}

#[test]
fn a_needle_drop_cues_in_relative_mode() {
    let (reg, mut engine, _input, mut tt) = rig();
    set(&reg, "vinylcontrol_mode", MODE_RELATIVE as f64);
    spin(&mut engine, &mut tt, 1.0);
    // The cue point.
    set(&reg, "vinylcontrol_cueing", CUEING_CUE as f64);
    set(&reg, "cue_point", 20.0);
    tt.generator.set_position_ms(45_000.0);
    spin(&mut engine, &mut tt, 0.5);
    let at = engine.decks[0].seconds();
    assert!((at - 20.5).abs() < 0.1, "deck {at}");
    // The hot cue nearest to where the needle lands.
    set(&reg, "vinylcontrol_cueing", CUEING_HOTCUE as f64);
    for (n, at) in [(1, 8.0), (2, 30.0), (3, 50.0)] {
        set(&reg, &format!("hotcue_{n}_enabled"), 1.0);
        set(&reg, &format!("hotcue_{n}_position"), at);
    }
    tt.generator.set_position_ms(33_000.0);
    spin(&mut engine, &mut tt, 0.5);
    let at = engine.decks[0].seconds();
    assert!((at - 30.5).abs() < 0.1, "deck {at}");
}

#[test]
fn near_the_records_end_the_deck_keeps_going() {
    let (reg, mut engine, _input, mut tt) = rig();
    let lookup = Arc::new(Lookup::build(Format::from_name("serato_2a").unwrap()));
    let safe = opendj_timecode::Decoder::new(lookup, opendj_timecode::Settings::new(SR as u32))
        .safe_ms() as f64;
    spin(&mut engine, &mut tt, 1.0);
    tt.generator.set_position_ms(safe + 1_000.0);
    spin(&mut engine, &mut tt, 0.5);
    assert_eq!(control(&reg, "vinylcontrol_mode"), MODE_CONSTANT as f64);
    assert_eq!(control(&reg, "vinylcontrol_status"), STATUS_SPEED);
    assert_eq!(control(&reg, "play"), 1.0);
    // The needle lifted and put back at the start: the deck played on
    // meanwhile, and now follows in relative mode.
    tt.lifted = true;
    spin(&mut engine, &mut tt, 0.5);
    assert_eq!(control(&reg, "play"), 1.0);
    tt.lifted = false;
    tt.generator.set_position_ms(1_000.0);
    spin(&mut engine, &mut tt, 0.5);
    assert_eq!(control(&reg, "vinylcontrol_mode"), MODE_RELATIVE as f64);
    assert_eq!(control(&reg, "vinylcontrol_status"), STATUS_OK);
}

#[test]
fn a_loop_switches_absolute_to_relative() {
    let (reg, mut engine, _input, mut tt) = rig();
    spin(&mut engine, &mut tt, 1.0);
    set(&reg, "beatloop_4_activate", 1.0);
    spin(&mut engine, &mut tt, 0.2);
    assert_eq!(control(&reg, "loop_enabled"), 1.0);
    assert_eq!(control(&reg, "vinylcontrol_mode"), MODE_RELATIVE as f64);
}

#[test]
fn passthrough_plays_the_input_and_drives_nothing() {
    let (reg, mut engine, _input, mut tt) = rig();
    for (key, value) in [("gain", 1.0), ("headMix", 0.0)] {
        reg.get("[Master]", key).unwrap().set(value);
    }
    set(&reg, "passthrough", 1.0);
    let mut out = vec![0.0f32; BUFFER * 2];
    let mut peak = 0.0f32;
    for _ in 0..(SR / BUFFER as f64) as usize {
        tt.spin();
        engine.process(&mut out, 2);
        peak = out.iter().fold(peak, |p, v| p.max(v.abs()));
    }
    assert!(peak > 0.1, "peak {peak}");
    assert_eq!(control(&reg, "vinylcontrol_status"), STATUS_OFF);
    assert_eq!(control(&reg, "play"), 0.0);
}

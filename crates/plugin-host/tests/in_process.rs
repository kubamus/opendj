//! Helpers that run inside openDJ (`IN_PROCESS`, as on iOS) behave as the
//! helper process does: blocks, parameters, notes, state, windows, ending.

use std::time::Duration;

use opendj_plugin_host::{spawn, Connection, Editor, Helper, Midi, Options, Outcome, Status};

const FRAMES: usize = 256;
const DEADLINE: Duration = Duration::from_millis(500);

fn start(effect: &str, state: Option<Vec<u8>>) -> std::io::Result<(Connection, Helper)> {
    spawn(&Options {
        picks: Vec::new(),
        helper: opendj_plugin_host::IN_PROCESS.into(),
        plugin: opendj_plugin_host::Plugin::Test(effect.into()),
        sample_rate: 48_000,
        max_frames: 1024,
        title: None,
        state,
    })
}

#[test]
fn an_in_process_effect_processes_the_audio() {
    let (mut conn, helper) = start("test-gain", None).unwrap();
    assert_eq!(helper.info().name, "test-gain");
    assert_eq!(helper.info().params[0].name, "Gain");
    conn.set_param(0, 0.5);
    let l: Vec<f32> = (0..FRAMES).map(|i| (i as f32 / 10.0).sin()).collect();
    let r: Vec<f32> = l.iter().map(|x| -x).collect();
    for _ in 0..20 {
        let mut ol = vec![9.0; FRAMES];
        let mut or = vec![9.0; FRAMES];
        let out = conn.process([&l, &r], [&mut ol, &mut or], Default::default(), DEADLINE);
        assert_eq!(out, Outcome::Wet);
        assert!(ol.iter().zip(&l).all(|(y, x)| (y - x * 0.5).abs() < 1e-6));
        assert!(or.iter().zip(&r).all(|(y, x)| (y - x * 0.5).abs() < 1e-6));
    }
}

#[test]
fn an_in_process_instrument_plays_notes() {
    let (mut conn, _helper) = start("test-synth", None).unwrap();
    let silent = vec![0.0f32; FRAMES];
    let (mut l, mut r) = (vec![9.0; FRAMES], vec![9.0; FRAMES]);
    let out = conn.process_events(
        [&silent, &silent],
        [&mut l, &mut r],
        Default::default(),
        &[Midi::note_on(100, 0, 127, 100), Midi::note_off(200, 0, 127)],
        DEADLINE,
    );
    assert_eq!(out, Outcome::Wet);
    assert!(l[..100].iter().all(|&v| v == 0.0));
    assert!(l[100..200].iter().all(|&v| v == 1.0));
}

#[test]
fn an_in_process_plugin_keeps_its_sound() {
    let (_conn, helper) = start("test-gain", Some(b"warm pad".to_vec())).unwrap();
    assert_eq!(helper.save_state().unwrap(), b"warm pad");
    helper.load_state(b"acid bass").unwrap();
    assert_eq!(helper.save_state().unwrap(), b"acid bass");
}

#[test]
fn an_unknown_in_process_plugin_fails_to_start() {
    let err = start("no-such-plugin", None).err().expect("refused");
    assert!(err.to_string().contains("unknown effect"), "{err}");
}

#[test]
fn an_in_process_helper_ends_when_let_go_or_stopped() {
    let (conn, mut helper) = start("test-gain", None).unwrap();
    assert_eq!(helper.status(), Status::Running);
    drop(conn);
    assert!(matches!(
        helper.wait_exit(Duration::from_secs(5)),
        Status::Exited(_)
    ));
    let (_conn, mut helper) = start("test-gain", None).unwrap();
    helper.kill();
    assert!(matches!(
        helper.wait_exit(Duration::from_secs(5)),
        Status::Exited(_)
    ));
}

#[test]
fn an_in_process_window_without_a_view_says_so() {
    // The test gain has an editor only in the helper process's window; in
    // process there is no view of its own to show, so the ask is let go.
    let (_conn, helper) = start("test-gain", None).unwrap();
    helper.set_editor(true);
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while helper.editor_asked() && std::time::Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!helper.editor_asked());
    assert_eq!(helper.editor(), Editor::Missing);
}

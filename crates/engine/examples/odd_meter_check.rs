//! Reports what the meter, beat-grid and bar measurement infer for audio
//! files and the synthetic odd-meter fixtures, for the odd-meter
//! ground-truth checks:
//! `cargo run --release -p opendj-engine --example odd_meter_check -- [--fixtures] [FILE[=EXPECTED_METER]...]`
//! (Beat This! models from `OPENDJ_MODELS`, as in the app).
//!
//! Each row is one file: the expected meter when given, the inferred beats
//! per bar, the share of detected beats on the grid and their median
//! distance from it, the downbeat phase counts across the inferred bar and
//! the share on its busiest beat, how many downbeats there are per beat,
//! near-identical duplicate downbeats, whether the grid is unsure, and the
//! number of whole bars the measured meter gives. Files are named by their
//! file stem only; tags, titles and IDs are not read, so neutral symlinks
//! keep a check anonymous.

use std::path::Path;
use std::sync::Arc;

use opendj_engine::track::{Audio, Source, Track};
use opendj_engine::{analysis, beatthis, decode, fixtures, gridfit, phrases};

fn main() {
    let mut run_fixtures = false;
    let mut files: Vec<(String, Option<usize>)> = Vec::new();
    for arg in std::env::args().skip(1) {
        if arg == "--fixtures" {
            run_fixtures = true;
            continue;
        }
        let (path, expected) = match arg.rsplit_once('=') {
            Some((p, m)) if m.parse::<usize>().is_ok() => (p.to_string(), m.parse().ok()),
            _ => (arg, None),
        };
        files.push((path, expected));
    }
    if !run_fixtures && files.is_empty() {
        eprintln!(
            "usage: odd_meter_check --fixtures [FILE[=EXPECTED_METER]...]\n       \
             odd_meter_check FILE[=EXPECTED_METER]..."
        );
        std::process::exit(2);
    }
    for fixture in fixtures::all().into_iter().filter(|_| run_fixtures) {
        report(
            &format!("fixture {}", fixture.name),
            Some(fixture.meter),
            &fixture.audio,
        );
    }
    for (path, expected) in files {
        let path = Path::new(&path);
        let audio = match decode::decode(path) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                continue;
            }
        };
        let label = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        report(&label, expected, &audio);
    }
}

fn report(label: &str, expected: Option<usize>, audio: &Audio) {
    let mut a = analysis::analyse(audio, None);
    if let Err(e) = beatthis::refine(&mut a, audio, None) {
        eprintln!("{label}: no Beat This! beats: {e}");
        return;
    }
    let d = gridfit::diagnose(&a.grid, &a.beats, &a.downbeats);
    let mut t = Track {
        id: 600,
        artist: String::new(),
        title: label.to_string(),
        album: String::new(),
        genre: String::new(),
        rating: 0,
        bpm: 0.0,
        key: String::new(),
        duration: audio.duration(),
        first_beat: 0.0,
        grid: Default::default(),
        source: Source::Synth { seed: 0 },
        waveform: Arc::new(a.waveform),
        audio: None,
        cover: None,
        info: Default::default(),
    };
    t.set_grid(a.grid);
    let bars = phrases::bar_features(&t).map_or(0, |f| f.starts.len());
    let phase = d
        .downbeat_phase
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    println!(
        "{label}  expected={}  inferred={:.0} beats/bar  on-grid={:.0}%  beat-offset={:.0} ms  \
         downbeat-phase=[{phase}] on beats 1..{:.0} ({:.0}% on one)  downbeats/beat={:.0}%  \
         duplicates={}  unsure={}  bars={bars}",
        expected.map_or_else(|| "-".to_string(), |m| m.to_string()),
        d.beats_per_bar,
        100.0 * d.on_grid,
        1000.0 * d.median_error,
        d.downbeat_phase.len(),
        100.0 * d.phase_share,
        100.0 * d.downbeats_per_beat,
        d.duplicate_downbeats,
        a.grid_unsure,
    );
}

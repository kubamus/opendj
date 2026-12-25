//! Prints where tracks change key, as openDJ finds it on load:
//! `cargo run --release -p opendj-engine --example key_segments -- FILE...`

use std::path::Path;
use std::sync::Arc;

use opendj_engine::{analysis, decode, key_changes, phrases, Source, Track};

fn main() {
    for path in std::env::args().skip(1) {
        let audio = match decode::decode(Path::new(&path)) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("{e}");
                continue;
            }
        };
        let a = analysis::analyse(&audio, None);
        let mut t = Track {
            id: 0,
            artist: String::new(),
            title: String::new(),
            album: String::new(),
            genre: String::new(),
            rating: 0,
            bpm: 0.0,
            key: String::new(),
            duration: audio.duration(),
            first_beat: 0.0,
            grid: Default::default(),
            source: Source::Synth { seed: 0 },
            waveform: Default::default(),
            audio: None,
            cover: None,
            info: Default::default(),
        };
        if a.grid.is_empty() {
            t.bpm = a.bpm;
            t.first_beat = a.first_beat;
        } else {
            t.set_grid(a.grid.clone());
        }
        t.waveform = Arc::new(a.waveform);
        let bar = 60.0 / t.bpm.max(1.0) * t.beats_per_bar();
        let first_bar = t.first_bar_beat();
        println!(
            "{path}\n  {:.1} s, {:.2} BPM, {:.0} beats/bar, key {}",
            t.duration,
            t.bpm,
            t.beats_per_bar(),
            a.key.map(|k| k.name()).unwrap_or_default()
        );
        for p in phrases::detect(&t) {
            print!("  {} {}", clock(p.start), p.kind.name());
        }
        println!();
        let parts = key_changes::detect(&t);
        if parts.is_empty() {
            println!("  no key changes");
        }
        for (i, p) in parts.iter().enumerate() {
            let end = parts.get(i + 1).map_or(t.duration, |n| n.start);
            let bar_of = |s: f64| {
                ((t.beat_at(s) - first_bar) / t.beats_per_bar())
                    .max(0.0)
                    .round() as i64
                    + 1
            };
            println!(
                "  {:>6} - {:>6}  bar {:>3}  {:<4} {}  ({:.0} bars)",
                clock(p.start),
                clock(end),
                bar_of(p.start),
                p.key.name(),
                p.key.camelot(),
                (end - p.start) / bar
            );
        }
    }
}

fn clock(t: f64) -> String {
    format!("{}:{:04.1}", (t / 60.0) as u32, t % 60.0)
}

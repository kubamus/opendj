//! Shows the grid each mode fits to Beat This!'s beats for audio files,
//! next to a reference tempo when one is given:
//! `cargo run --release -p opendj-engine --example grid_check -- FILE[=BPM]...`
//! (models from `OPENDJ_MODELS`). For each mode: the tempo sections, the
//! main tempo and how far it is from the reference, the inferred meter
//! (beats per bar), the share of the detected beats that fall on the grid,
//! and where the downbeats fall across that bar.
//!
//! `grid_check --list LIST.tsv [OUT.tsv]` checks a list exported from
//! another app instead: one track per line, tab-separated, with a header
//! row naming the columns `path`, `bpm` (or `djay_bpm`) and optionally
//! `straight` (or `straight_grid`: 1 when that app keeps one steady tempo,
//! 0 when its grid moves, empty when unknown); other columns are ignored. It fits the Auto grid to each file, writes one row
//! per track to OUT.tsv (default stdout) and prints how often the tempos
//! agree (same, half or double, 2/3 or 3/2, 3/4 or 4/3, off) and how often
//! both call the track steady or both call it changing.

use std::path::Path;

use opendj_engine::analysis::{self, Analysis, TempoHint};
use opendj_engine::gridfit::{self, GridMode};
use opendj_engine::{beatthis, decode};

/// Ratios of one tempo to another that DJs read as the same tempo heard
/// differently, with the name each is counted under.
const RATIOS: [(f64, &str); 7] = [
    (1.0, "same"),
    (0.5, "half/double"),
    (2.0, "half/double"),
    (2.0 / 3.0, "2/3 or 3/2"),
    (1.5, "2/3 or 3/2"),
    (0.75, "3/4 or 4/3"),
    (4.0 / 3.0, "3/4 or 4/3"),
];

/// Within this share of a ratio, two tempos agree.
const AGREE: f64 = 0.02;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--list") {
        let Some(list) = args.get(1) else {
            eprintln!("usage: grid_check --list LIST.tsv [OUT.tsv]");
            std::process::exit(2);
        };
        compare_list(Path::new(list), args.get(2).map(Path::new));
        return;
    }
    for arg in args {
        let (path, reference) = match arg.rsplit_once('=') {
            Some((p, b)) => (p.to_string(), b.parse::<f64>().ok()),
            None => (arg.clone(), None),
        };
        let Some((a, duration, dsp)) = analyse(Path::new(&path)) else {
            continue;
        };
        let name = Path::new(&path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        if let Ok(dir) = std::env::var("GRID_DUMP") {
            let text = |v: &[f64]| v.iter().map(|t| format!("{t:.4}\n")).collect::<String>();
            let _ = std::fs::write(format!("{dir}/{name}.beats"), text(&a.beats));
            let _ = std::fs::write(format!("{dir}/{name}.downbeats"), text(&a.downbeats));
        }
        println!(
            "\n{name}  ({duration:.0} s, {} beats, {} downbeats; standard {:.2} BPM in {} sections){}",
            a.beats.len(),
            a.downbeats.len(),
            dsp.0,
            dsp.1,
            reference.map_or(String::new(), |r| format!("; reference {r} BPM"))
        );
        for mode in [GridMode::Auto, GridMode::Fixed, GridMode::Flexible] {
            let Some(b) = refit(&a, duration, mode) else {
                continue;
            };
            let share = gridfit::share_on(&a.beats, &b.grid);
            // Where Beat This!'s downbeats fall across the inferred bar.
            let meter = b.grid.beats_per_bar().round().max(1.0) as usize;
            let mut bar = vec![0usize; meter];
            for &d in &a.downbeats {
                let n = b.grid.beat_at(d);
                if (n - n.round()).abs() < 0.15 {
                    bar[(n.round() as i64).rem_euclid(meter as i64) as usize] += 1;
                }
            }
            let err = reference.map_or(String::new(), |r| {
                let (near, off) = nearest(b.bpm, r);
                format!("  tempo {:+.1}% (x{near:.2})", 100.0 * off)
            });
            let sections: Vec<String> = b
                .grid
                .markers()
                .iter()
                .take(8)
                .map(|m| format!("{:.0}s@{:.1}", m.seconds, m.bpm))
                .collect();
            println!(
                "  {:<8} {:>7.2} BPM  first beat {:>6.3}  meter {:>2}  on grid {:>3.0}%  unsure {:<5}  downbeats on beats 1..{:<2} {:?}{}  [{}{}]",
                mode.name(),
                b.bpm,
                b.first_beat,
                meter,
                100.0 * share,
                b.grid_unsure,
                meter,
                bar,
                err,
                sections.join(" "),
                if b.grid.markers().len() > 8 {
                    " …"
                } else {
                    ""
                }
            );
        }
    }
}

/// The analysis with Beat This!'s beats, the file's length, and the
/// standard analysis's tempo and section count.
fn analyse(path: &Path) -> Option<(Analysis, f64, (f64, usize))> {
    let audio = match decode::decode(path) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            return None;
        }
    };
    let mut a = analysis::analyse(&audio, None);
    let dsp = (a.bpm, a.grid.markers().len());
    if let Err(e) = beatthis::refine(&mut a, &audio, None) {
        eprintln!("{}: {e}", path.display());
        return None;
    }
    Some((a, audio.duration(), dsp))
}

fn refit(a: &Analysis, duration: f64, mode: GridMode) -> Option<Analysis> {
    let hint = TempoHint {
        mode,
        ..TempoHint::from(None)
    };
    let mut b = a.clone();
    beatthis::refit(&mut b, duration, hint).ok()?;
    Some(b)
}

/// The ratio of `bpm` to `reference` nearest a DJ reading, and how far off
/// it is (0.01 = 1 %).
fn nearest(bpm: f64, reference: f64) -> (f64, f64) {
    let ratio = bpm / reference;
    let near = RATIOS
        .iter()
        .map(|r| r.0)
        .min_by(|x, y| (ratio / x - 1.0).abs().total_cmp(&(ratio / y - 1.0).abs()))
        .unwrap_or(1.0);
    (near, ratio / near - 1.0)
}

/// How a tempo compares with another app's: one of `RATIOS`' names, or
/// "off".
fn agreement(bpm: f64, reference: f64) -> &'static str {
    let (near, off) = nearest(bpm, reference);
    if off.abs() > AGREE {
        return "off";
    }
    RATIOS.iter().find(|r| r.0 == near).map_or("off", |r| r.1)
}

fn compare_list(list: &Path, out: Option<&Path>) {
    let text = match std::fs::read_to_string(list) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{}: {e}", list.display());
            std::process::exit(1);
        }
    };
    let mut rows = vec![
        "path\tref_bpm\tref_straight\tbpm\tagree\toff_pct\tsections\tsteady_ok\ton_grid\tunsure"
            .to_string(),
    ];
    let mut tempo: Vec<(&str, usize)> = Vec::new();
    let (mut steady_same, mut steady_known) = (0, 0);
    let mut both = [[0usize; 2]; 2];
    let mut lines = text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty());
    let header: Vec<&str> = lines.next().unwrap_or_default().split('\t').collect();
    let column = |names: &[&str]| header.iter().position(|h| names.contains(&h.trim()));
    let (Some(path_at), Some(bpm_at)) = (column(&["path"]), column(&["bpm", "djay_bpm"])) else {
        eprintln!("{}: needs a header with path and bpm", list.display());
        std::process::exit(1);
    };
    let straight_at = column(&["straight", "straight_grid"]);
    for line in lines {
        let cols: Vec<&str> = line.split('\t').collect();
        let Some(path) = cols.get(path_at).map(Path::new) else {
            continue;
        };
        let Some(reference) = cols.get(bpm_at).and_then(|b| b.trim().parse::<f64>().ok()) else {
            eprintln!("{}: no BPM", path.display());
            continue;
        };
        let straight = straight_at
            .and_then(|i| cols.get(i))
            .and_then(|s| match s.trim() {
                "1" | "true" => Some(true),
                "0" | "false" => Some(false),
                _ => None,
            });
        let Some((a, duration, _)) = analyse(path) else {
            continue;
        };
        let Some(b) = refit(&a, duration, GridMode::Auto) else {
            continue;
        };
        let agree = agreement(b.bpm, reference);
        let (_, off) = nearest(b.bpm, reference);
        match tempo.iter_mut().find(|t| t.0 == agree) {
            Some(t) => t.1 += 1,
            None => tempo.push((agree, 1)),
        }
        let sections = b.grid.markers().len().max(1);
        let ours = sections == 1;
        let steady_ok = straight.map(|s| {
            steady_known += 1;
            both[usize::from(s)][usize::from(ours)] += 1;
            if s == ours {
                steady_same += 1;
            }
            s == ours
        });
        let share = gridfit::share_on(&a.beats, &b.grid);
        rows.push(format!(
            "{}\t{reference:.2}\t{}\t{:.2}\t{agree}\t{:.1}\t{sections}\t{}\t{:.0}\t{}",
            path.display(),
            straight.map_or("", |s| if s { "1" } else { "0" }),
            b.bpm,
            100.0 * off,
            steady_ok.map_or("", |s| if s { "1" } else { "0" }),
            100.0 * share,
            b.grid_unsure,
        ));
        eprintln!("{}", rows.last().map(String::as_str).unwrap_or_default());
    }
    let table = rows.join("\n") + "\n";
    match out {
        Some(p) => {
            if let Err(e) = std::fs::write(p, &table) {
                eprintln!("{}: {e}", p.display());
            }
        }
        None => print!("{table}"),
    }
    let total: usize = tempo.iter().map(|t| t.1).sum();
    eprintln!("\n{total} tracks. Tempo against the list:");
    for (name, n) in &tempo {
        eprintln!(
            "  {name:<12} {n:>5}  {:>3.0}%",
            100.0 * *n as f64 / total.max(1) as f64
        );
    }
    if steady_known > 0 {
        eprintln!(
            "Steady or changing, where the list says: {steady_same} of {steady_known} agree \
             (list steady: {} steady here, {} sectioned; list changing: {} steady here, {} sectioned)",
            both[1][1], both[1][0], both[0][1], both[0][0]
        );
    }
}

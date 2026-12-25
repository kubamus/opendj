//! Rates the energy of audio files, to compare with other tools or with a
//! DJ's own ratings.
//!
//! ```text
//! cargo run --release -p opendj-engine --example energy_bench -- [--list FILE.tsv] [FILE|DIR]...
//! ```
//!
//! `--list` reads paths from the first column of a TSV with a header row.
//! Prints a TSV: path, rating (1-10), score (0-1), the loudness range in LU
//! and seconds taken, then the mean time per track on stderr.

use std::path::{Path, PathBuf};
use std::time::Instant;

use opendj_engine::decode;
use opendj_engine::energy;

fn main() {
    let mut paths = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--list" {
            let list = args.next().expect("--list needs a file");
            let text = std::fs::read_to_string(&list).expect("can't read the list");
            paths.extend(
                text.lines()
                    .skip(1)
                    .filter_map(|l| l.split('\t').next())
                    .filter(|p| !p.is_empty())
                    .map(PathBuf::from),
            );
        } else {
            collect(Path::new(&a), &mut paths);
        }
    }
    println!("path\trating\tscore\trange\tseconds");
    let (mut total, mut n) = (0.0, 0usize);
    for path in &paths {
        let audio = match decode::decode(path) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                continue;
            }
        };
        let start = Instant::now();
        let energy = energy::measure(&audio);
        let took = start.elapsed().as_secs_f64();
        total += took;
        n += 1;
        match energy {
            Some(e) => println!(
                "{}\t{}\t{:.4}\t{}\t{took:.3}",
                path.display(),
                e.rating(),
                e.score,
                e.range.map_or(String::new(), |r| format!("{r:.2}")),
            ),
            None => println!("{}\t\t\t\t{took:.3}", path.display()),
        }
    }
    eprintln!("{n} tracks, {:.3} s/track", total / n.max(1) as f64);
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let Ok(entries) = std::fs::read_dir(path) else {
            return;
        };
        let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            collect(&p, out);
        }
    } else {
        out.push(path.to_path_buf());
    }
}

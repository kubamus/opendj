//! Compares openDJ's key detectors on files with known keys:
//! `cargo run --release -p opendj-engine --example key_bench -- [OPTIONS] PATH...`
//!
//! PATHs are audio files or folders (searched recursively). Each file's
//! reference key comes from, in order:
//! - `--keys DIR`: `DIR/<file stem>.key`, as the GiantSteps key datasets
//!   keep them ("A minor"; the first of "A minor | C major");
//! - `--labels FILE`: lines of `<path, file name or stem><TAB><key>`, or a
//!   TSV whose header names a `path` column and a key column (the first
//!   whose name ends in `key`, such as djay's export's `djay_key`);
//! - the file's own key tag.
//!
//! Files without one are skipped. Keys can be Camelot, Open Key or notes.
//! Prints each file's keys and a summary per detector: exact, a fifth,
//! relative, parallel and other, the MIREX score (1, 0.5, 0.3, 0.2), and
//! seconds per track. `--only standard,neural,compact` picks detectors.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use opendj_engine::analysis::detect_key;
use opendj_engine::key::{Detector, Key};
use opendj_engine::{decode, tags};

const AUDIO: [&str; 9] = [
    "mp3", "flac", "wav", "aif", "aiff", "m4a", "mp4", "ogg", "opus",
];

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut keys_dir, mut labels, mut paths) = (None, HashMap::new(), Vec::new());
    let mut detectors = Detector::ALL.to_vec();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--keys" => keys_dir = args.next().map(PathBuf::from),
            "--labels" => {
                let file = args.next().expect("--labels needs a file");
                let text = std::fs::read_to_string(&file).expect("labels file reads");
                let mut lines = text.lines().peekable();
                let header: Vec<&str> = lines.peek().map_or(vec![], |l| l.split('\t').collect());
                let path_col = header.iter().position(|c| *c == "path");
                let key_col = header.iter().position(|c| c.ends_with("key"));
                let (p, k) = match (path_col, key_col) {
                    (Some(p), Some(k)) => {
                        lines.next();
                        (p, k)
                    }
                    _ => (0, 1),
                };
                for line in lines {
                    let cols: Vec<&str> = line.split('\t').collect();
                    if let (Some(name), Some(key)) = (cols.get(p), cols.get(k)) {
                        labels.insert(name.trim().to_string(), key.trim().to_string());
                    }
                }
            }
            "--only" => {
                let list = args.next().unwrap_or_default();
                detectors = list.split(',').filter_map(detector).collect();
            }
            _ => collect(Path::new(&a), &mut paths),
        }
    }
    paths.sort();
    let mut totals: Vec<Totals> = detectors.iter().map(|_| Totals::default()).collect();
    for path in &paths {
        let Some(reference) = reference(path, keys_dir.as_deref(), &labels) else {
            continue;
        };
        let audio = match decode::decode(path) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                continue;
            }
        };
        print!("{}\n  reference {}", path.display(), reference.camelot());
        for (d, t) in detectors.iter().zip(&mut totals) {
            let start = Instant::now();
            let key = detect_key(&audio, *d);
            t.seconds += start.elapsed().as_secs_f64();
            let relation = key.map_or(Relation::Other, |k| relation(k, reference));
            t.counts[relation as usize] += 1;
            print!(
                "  {:?} {} ({})",
                d,
                key.map(|k| k.camelot()).unwrap_or_else(|| "-".into()),
                relation.name()
            );
        }
        println!();
    }
    println!();
    for (d, t) in detectors.iter().zip(&totals) {
        let n = t.counts.iter().sum::<usize>().max(1) as f64;
        let pct = |i: usize| t.counts[i] as f64 / n * 100.0;
        let mirex = (0..5).map(|i| t.counts[i] as f64 * WEIGHTS[i]).sum::<f64>() / n * 100.0;
        println!(
            "{:<9} n {:>4}  exact {:5.1}%  fifth {:4.1}%  relative {:4.1}%  parallel {:4.1}%  other {:4.1}%  MIREX {:5.1}%  {:.2} s/track",
            format!("{d:?}"),
            n as usize,
            pct(0),
            pct(1),
            pct(2),
            pct(3),
            pct(4),
            mirex,
            t.seconds / n
        );
    }
}

fn detector(name: &str) -> Option<Detector> {
    Detector::ALL
        .into_iter()
        .find(|d| format!("{d:?}").eq_ignore_ascii_case(name.trim()))
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        for e in std::fs::read_dir(path).into_iter().flatten().flatten() {
            collect(&e.path(), out);
        }
    } else if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO.contains(&e.to_ascii_lowercase().as_str()))
    {
        out.push(path.to_path_buf());
    }
}

fn reference(path: &Path, keys: Option<&Path>, labels: &HashMap<String, String>) -> Option<Key> {
    let stem = path.file_stem()?.to_str()?;
    if let Some(dir) = keys {
        let text = std::fs::read_to_string(dir.join(format!("{stem}.key"))).ok()?;
        return parse(&text);
    }
    if !labels.is_empty() {
        let name = path.file_name()?.to_str()?;
        return labels
            .get(path.to_str()?)
            .or_else(|| labels.get(name))
            .or_else(|| labels.get(stem))
            .and_then(|k| parse(k));
    }
    tags::read(path).and_then(|t| parse(&t.key))
}

/// A key as the datasets write it ("A minor", "Eb major") or as tags do.
fn parse(text: &str) -> Option<Key> {
    let first = text.split('|').next()?.trim();
    let short = first.replace(" minor", "m").replace(" major", "");
    Key::parse(&short)
}

#[derive(Clone, Copy)]
enum Relation {
    Exact,
    Fifth,
    Relative,
    Parallel,
    Other,
}

impl Relation {
    fn name(self) -> &'static str {
        ["exact", "fifth", "relative", "parallel", "other"][self as usize]
    }
}

const WEIGHTS: [f64; 5] = [1.0, 0.5, 0.3, 0.2, 0.0];

/// How an estimate stands to the reference, as MIREX scores it (a fifth up
/// or down both count).
fn relation(k: Key, r: Key) -> Relation {
    let interval = (k.tonic as i32 - r.tonic as i32).rem_euclid(12);
    match (k.minor == r.minor, interval) {
        (true, 0) => Relation::Exact,
        (true, 5 | 7) => Relation::Fifth,
        (false, 3) if r.minor => Relation::Relative,
        (false, 9) if !r.minor => Relation::Relative,
        (false, 0) => Relation::Parallel,
        _ => Relation::Other,
    }
}

#[derive(Default)]
struct Totals {
    counts: [usize; 5],
    seconds: f64,
}

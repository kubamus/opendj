//! `beat-bench compare BASE.csv HEAD.csv`: the tracks whose grid got worse
//! (or better) between two `--csv` runs, for checking a change against
//! `main`. Exits 1 when any track got worse, so CI can gate on it.
//!
//! A grid counts as worse on a track when its tempo stops being right, bar 1
//! stops being right, or its beat F-measure, bar F-measure or CMLt drops by
//! more than [`SLACK`]. Tracks only in one file are listed, not judged.

use std::collections::BTreeMap;
use std::fs;

/// How far a score may drop before it counts as worse: the analysis is the
/// same from run to run, so this only absorbs rounding.
const SLACK: f64 = 0.02;

/// One grid's scores on one track, as `--csv` prints them.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    tempo_ok: bool,
    beat_f: f64,
    bar_f: Option<f64>,
    bar1_ok: bool,
    cmlt: f64,
    shown: String,
}

/// Rows keyed by (set, track, mode).
type Rows = BTreeMap<(String, String, String), Row>;

fn parse(text: &str) -> Result<Rows, String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header: Vec<&str> = lines.next().ok_or("empty file")?.split(',').collect();
    let col = |name: &str| {
        header
            .iter()
            .position(|h| *h == name)
            .ok_or(format!("no {name} column"))
    };
    let (set, track, mode) = (col("set")?, col("track")?, col("mode")?);
    let (tempo, beat_f, bar_f) = (col("tempo")?, col("beat_f")?, col("bar_f")?);
    let (bar_offset, bar_share, cmlt) = (col("bar_offset")?, col("bar_share")?, col("cmlt")?);
    let mut rows = Rows::new();
    for line in lines {
        let f: Vec<&str> = line.split(',').collect();
        let get = |i: usize| f.get(i).copied().unwrap_or("");
        let num = |i: usize| get(i).parse::<f64>().ok();
        let bar1_ok = get(bar_offset) == "0" && num(bar_share).is_some_and(|s| s > 0.5);
        let row = Row {
            tempo_ok: get(tempo) == "ok",
            beat_f: num(beat_f).unwrap_or(0.0),
            bar_f: num(bar_f),
            bar1_ok,
            cmlt: num(cmlt).unwrap_or(0.0),
            shown: format!(
                "{} beats {} bars {} bar 1 {} CMLt {}",
                get(tempo),
                get(beat_f),
                if get(bar_f).is_empty() {
                    "-"
                } else {
                    get(bar_f)
                },
                if bar1_ok { "ok" } else { get(bar_offset) },
                get(cmlt),
            ),
        };
        rows.insert((get(set).into(), get(track).into(), get(mode).into()), row);
    }
    Ok(rows)
}

/// What changed from `a` to `b`: the ways `b` is worse, and better.
fn judge(a: &Row, b: &Row) -> (Vec<&'static str>, Vec<&'static str>) {
    let mut worse = Vec::new();
    let mut better = Vec::new();
    let mut flag = |was: bool, now: bool, what| match (was, now) {
        (true, false) => worse.push(what),
        (false, true) => better.push(what),
        _ => {}
    };
    flag(a.tempo_ok, b.tempo_ok, "tempo");
    flag(a.bar1_ok, b.bar1_ok, "bar 1");
    let mut drop = |was: f64, now: f64, what| {
        if now < was - SLACK {
            worse.push(what);
        } else if now > was + SLACK {
            better.push(what);
        }
    };
    drop(a.beat_f, b.beat_f, "beats");
    drop(a.bar_f.unwrap_or(0.0), b.bar_f.unwrap_or(0.0), "bars");
    drop(a.cmlt, b.cmlt, "CMLt");
    (worse, better)
}

/// Prints the changes and returns how many tracks got worse.
fn report(base: &Rows, head: &Rows) -> usize {
    let mut worse_count = 0;
    let mut better_count = 0;
    for (key, b) in head {
        let (set, track, mode) = key;
        let Some(a) = base.get(key) else {
            println!("new      {set}/{track} [{mode}]: {}", b.shown);
            continue;
        };
        let (worse, better) = judge(a, b);
        if worse.is_empty() && better.is_empty() {
            continue;
        }
        let tag = if worse.is_empty() {
            better_count += 1;
            "better"
        } else {
            worse_count += 1;
            "WORSE"
        };
        let what: Vec<&str> = worse.iter().chain(&better).copied().collect();
        println!(
            "{tag:8} {set}/{track} [{mode}] ({}): {} -> {}",
            what.join(", "),
            a.shown,
            b.shown
        );
    }
    for (set, track, mode) in base.keys().filter(|k| !head.contains_key(*k)) {
        println!("gone     {set}/{track} [{mode}]");
    }
    println!(
        "\n{} grids compared: {worse_count} worse, {better_count} better, the rest unchanged",
        head.keys().filter(|k| base.contains_key(*k)).count()
    );
    worse_count
}

/// Runs the comparison; the process exit code.
pub fn run(base: &str, head: &str) -> i32 {
    let read = |path: &str| {
        fs::read_to_string(path)
            .map_err(|e| format!("{path}: {e}"))
            .and_then(|t| parse(&t).map_err(|e| format!("{path}: {e}")))
    };
    match (read(base), read(head)) {
        (Ok(a), Ok(b)) => i32::from(report(&a, &b) > 0),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("{e}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "set,track,ref_bpm,mode,bpm,tempo,beat_f,bar_f,bar_offset,bar_share,cmlt,amlt,unsure,net_beat_f,net_downbeat_f";

    fn rows(lines: &[&str]) -> Rows {
        parse(
            &[HEADER]
                .iter()
                .chain(lines)
                .copied()
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap()
    }

    #[test]
    fn same_scores_are_not_worse() {
        let a = rows(&["rendered,house-124,124.00,Beat This!,124.00,ok,0.985,0.982,0,1.00,1.000,1.000,false,0.989,0.691"]);
        assert_eq!(report(&a, &a.clone()), 0);
    }

    #[test]
    fn a_lost_bar_one_is_worse() {
        let a = rows(&[
            "rendered,dembow-96,96.00,Beat This!,96.00,ok,0.990,0.980,0,1.00,1.000,1.000,false,,",
        ]);
        let b = rows(&[
            "rendered,dembow-96,96.00,Beat This!,96.00,ok,0.990,0.980,-1,1.00,1.000,1.000,false,,",
        ]);
        let (worse, better) = judge(
            &a.values().next().unwrap().clone(),
            b.values().next().unwrap(),
        );
        assert_eq!(worse, vec!["bar 1"]);
        assert!(better.is_empty());
        assert_eq!(report(&a, &b), 1);
    }

    #[test]
    fn a_beat_drop_past_the_slack_is_worse_and_a_gain_is_better() {
        let a =
            rows(&["dir,jazz.00000,121.0,Beat This!,121.0,ok,0.540,,-2,1.00,0.610,0.900,false,,"]);
        let worse =
            rows(&["dir,jazz.00000,121.0,Beat This!,121.0,ok,0.460,,-2,1.00,0.610,0.900,false,,"]);
        let tiny =
            rows(&["dir,jazz.00000,121.0,Beat This!,121.0,ok,0.530,,-2,1.00,0.610,0.900,false,,"]);
        let better = rows(&[
            "dir,jazz.00000,121.0,Beat This!,121.0,ok,0.540,0.260,0,1.00,0.610,0.900,false,,",
        ]);
        assert_eq!(report(&a, &worse), 1);
        assert_eq!(report(&a, &tiny), 0);
        assert_eq!(report(&a, &better), 0);
    }

    #[test]
    fn a_tempo_that_stops_being_right_is_worse() {
        let a =
            rows(&["dir,jazz.00000,121.0,Beat This!,121.0,ok,0.540,,-2,1.00,0.610,0.900,false,,"]);
        let b = rows(&[
            "dir,jazz.00000,121.0,Beat This!,90.0,WRONG,0.540,,-2,1.00,0.610,0.900,false,,",
        ]);
        assert_eq!(report(&a, &b), 1);
    }

    #[test]
    fn tracks_in_one_run_only_are_listed_not_judged() {
        let a =
            rows(&["rendered,old-track,120.0,Standard,120.0,ok,0.9,0.9,0,1.00,1.0,1.0,false,,"]);
        let b =
            rows(&["rendered,new-track,120.0,Standard,120.0,WRONG,0.1,0.1,2,1.00,0.1,0.1,false,,"]);
        assert_eq!(report(&a, &b), 0);
    }
}

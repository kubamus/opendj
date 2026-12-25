//! `opendj plugins check`: every plug-in openDJ's scan found, run through
//! loading, playing, and saving and reloading its sound in helpers of its
//! own, with a table to read or attach to a report.

use std::io::Write;
use std::path::PathBuf;

use opendj_plugin_host::check::{self, Row};

const HELP: &str =
    "opendj plugins check [--only <text>] [--out <folder>] [--timeout <seconds>] [--json]

Runs every plug-in in openDJ's scan list (Settings › Plugins) through four
steps, each plug-in in helpers of its own: load it, play two seconds through
it (a note for an instrument), save its sound, and play again from the saved
sound in a fresh helper. A plug-in that crashes or hangs ends its own row.
No plug-in window is opened and none of your settings or sets change.

  --only <text>   only plug-ins with this in their name, maker or format
  --out <folder>  where results.md and results.json go (default: the
                  current folder)
  --timeout <s>   how long one plug-in may take to play (default 60)
  --json          print the results as JSON instead of the table

Run it while openDJ isn't playing: the helpers work at audio priority.
The exit code is 1 when a plug-in had a problem.";

/// Runs `opendj plugins …`; returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    let mut out = std::io::stdout().lock();
    let mut err = std::io::stderr().lock();
    if args.first().map(String::as_str) != Some("check") {
        let _ = writeln!(out, "{HELP}");
        return if args.is_empty() || args[0].contains("help") {
            0
        } else {
            2
        };
    }
    let mut only = None;
    let mut folder = PathBuf::from(".");
    let mut json = false;
    let mut limit = check::TIMEOUT;
    let mut rest = args[1..].iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--only" => only = rest.next().map(|s| s.to_lowercase()),
            "--out" => folder = rest.next().map(PathBuf::from).unwrap_or(folder),
            "--json" => json = true,
            "--timeout" => match rest.next().and_then(|s| s.parse::<u64>().ok()) {
                Some(seconds) if seconds > 0 => limit = std::time::Duration::from_secs(seconds),
                _ => {
                    let _ = writeln!(err, "--timeout takes a number of seconds");
                    return 2;
                }
            },
            other => {
                let _ = writeln!(err, "unknown option {other}\n\n{HELP}");
                return 2;
            }
        }
    }
    let Some(helper) = opendj_plugin_host::client::helper_path() else {
        let _ = writeln!(
            err,
            "the plug-in helper (opendj-plugin-host) isn't beside openDJ"
        );
        return 1;
    };
    let list = scan_list();
    let Some(list) = list else {
        let _ = writeln!(
            err,
            "no scan list yet: open openDJ's Settings › Plugins once, so it finds your plug-ins"
        );
        return 1;
    };
    let targets: Vec<_> = check::targets(&list)
        .into_iter()
        .filter(|t| {
            only.as_ref().is_none_or(|text| {
                format!("{} {} {}", t.name, t.vendor, t.format)
                    .to_lowercase()
                    .contains(text)
            })
        })
        .collect();
    if targets.is_empty() {
        let _ = writeln!(err, "no plug-ins to check");
        return 1;
    }
    let mut rows: Vec<Row> = Vec::new();
    for (i, target) in targets.iter().enumerate() {
        let _ = write!(
            err,
            "{}/{} {} ({}) … ",
            i + 1,
            targets.len(),
            target.name,
            target.format
        );
        let _ = err.flush();
        let row = check::check(&helper, target, limit);
        let _ = writeln!(err, "{}", if row.ok() { "ok" } else { "PROBLEM" });
        rows.push(row);
    }
    let table = check::markdown(&rows);
    let as_json = serde_json::to_string_pretty(&check::json(&rows)).unwrap_or_default();
    let _ = std::fs::create_dir_all(&folder);
    for (name, text) in [("results.md", &table), ("results.json", &as_json)] {
        let path = folder.join(name);
        match std::fs::write(&path, text) {
            Ok(()) => {
                let _ = writeln!(err, "wrote {}", path.display());
            }
            Err(e) => {
                let _ = writeln!(err, "can't write {}: {e}", path.display());
            }
        }
    }
    let _ = writeln!(out, "{}", if json { &as_json } else { &table });
    i32::from(rows.iter().any(|r| !r.ok()))
}

/// openDJ's scan list, from its settings folder (`OPENDJ_CONFIG`, else
/// the system's).
fn scan_list() -> Option<serde_json::Value> {
    let dir = match std::env::var_os("OPENDJ_CONFIG") {
        Some(d) => PathBuf::from(d),
        None => opendj_engine::paths::config_base()?.join(opendj_engine::paths::app_folder_name()),
    };
    opendj_plugin_host::scan_list::read(&dir)
}

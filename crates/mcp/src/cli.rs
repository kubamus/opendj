//! `opendj <command>`: the library tools from a terminal or a script.
//!
//! Each command turns its words into one tool call. `--json` prints the
//! tool's result as it is; otherwise a short text form.

use std::io::Write;

use serde_json::{json, Value};

use crate::tools::{self, Ctx, Job};
use crate::Config;

/// The commands the app binary hands to [`run`].
pub const COMMANDS: [&str; 15] = [
    "search", "track", "lists", "list", "rate", "tag", "analyze", "stems", "health", "plan",
    "next", "history", "mcp", "mapping", "plugins",
];

const HELP: &str = "openDJ library commands (they never touch the decks)

  opendj search <words or fields> [--limit N]
  opendj track <id>
  opendj lists [--history]
  opendj list <list>                       tracks in a list (id or name)
  opendj list create <name> [--crate] [--in <folder>]
  opendj list create <name> --smart <search> [--in <folder>] [--keep <n>] [--by <which>]
  opendj list edit <smart list> [--smart <search>] [--keep <n>] [--by <which>]
  opendj list add <list> <ids…> | --where <search>
  opendj rate <0-5> <ids…> | --where <search>
  opendj tag add|remove <group> <tag> <ids…> | --where <search>
  opendj analyze <ids…> | --where <search> | --missing [--fresh]
  opendj stems <ids…> | --where <search> | --list <list>
  opendj health                            what the library is missing
  opendj plan <list> [--order flow|harmonic|bpm_up|bpm_down] [--first <id>] [--save <name>]
  opendj next <id> [--where <search> | --from <list>] [--limit N]
  opendj history [--days N | --from <date> --to <date>]   sets played, by day
  opendj history --most [--days N] [--where <search>]     most played tracks
  opendj history --not-played [--days N] [--never] [--where <search>]
  opendj mcp                               MCP server on stdin/stdout for AI assistants
  opendj mapping validate|convert|test …   controller mapping tools (opendj mapping help)
  opendj skin validate|list …              skin tools (opendj skin help)
  opendj plugins check [--only <text>] [--out <folder>]   test every scanned plug-in

  --json       print the result as JSON
  --dry-run    say what a change would do without making it

Searches use the browser's syntax: bpm:120-124 key:8A genre:house rating:4+
analyze and stems wait while a deck plays in openDJ.";

/// Runs a command; returns the process exit code.
pub fn run(args: &[String], config: &Config) -> i32 {
    let mut out = std::io::stdout().lock();
    let mut err = std::io::stderr().lock();
    let Some(command) = args.first().map(String::as_str) else {
        let _ = writeln!(out, "{HELP}");
        return 0;
    };
    if matches!(command, "help" | "--help" | "-h") {
        let _ = writeln!(out, "{HELP}");
        return 0;
    }
    // Mapping tools need no library.
    if command == "mapping" {
        drop(out);
        return crate::mapping_cli::run(&args[1..]);
    }
    // Nor does the plug-in check.
    if command == "plugins" {
        drop(out);
        return crate::plugins_cli::run(&args[1..]);
    }
    let mut cx = match crate::open(config) {
        Ok(cx) => cx,
        Err(e) => {
            let _ = writeln!(err, "{e}");
            return 1;
        }
    };
    if command == "mcp" {
        drop(out);
        let stdin = std::io::BufReader::new(std::io::stdin());
        return match crate::server::serve(&mut cx, stdin, std::io::stdout()) {
            Ok(()) => 0,
            Err(e) => {
                let _ = writeln!(err, "{e}");
                1
            }
        };
    }
    let words = Words::new(&args[1..]);
    let json_out = words.flag("--json");
    let result = if matches!(command, "analyze" | "stems") {
        batch(&mut cx, command, &words)
    } else {
        execute(&mut cx, command, words)
    };
    match result {
        Ok((tool, v)) => {
            let _ = if json_out {
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&v).unwrap_or_default()
                )
            } else {
                writeln!(out, "{}", text(tool, &v))
            };
            0
        }
        Err(e) => {
            let _ = writeln!(err, "{e}");
            1
        }
    }
}

/// A command's words, with its `--flags` picked out.
struct Words {
    plain: Vec<String>,
    flags: Vec<(String, Option<String>)>,
}

/// Flags that take the next word as their value.
const VALUED: [&str; 13] = [
    "--limit", "--where", "--in", "--list", "--order", "--first", "--save", "--from", "--to",
    "--days", "--smart", "--keep", "--by",
];

impl Words {
    fn new(args: &[String]) -> Self {
        let mut plain = Vec::new();
        let mut flags = Vec::new();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if VALUED.contains(&a.as_str()) {
                flags.push((a.clone(), it.next().cloned()));
            } else if a.starts_with("--") {
                flags.push((a.clone(), None));
            } else {
                plain.push(a.clone());
            }
        }
        Words { plain, flags }
    }

    fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|(f, _)| f == name)
    }

    fn value(&self, name: &str) -> Result<Option<&str>, String> {
        match self.flags.iter().find(|(f, _)| f == name) {
            None => Ok(None),
            Some((_, Some(v))) => Ok(Some(v)),
            Some((_, None)) => Err(format!("{name} needs a value")),
        }
    }

    fn unknown_flag(&self, known: &[&str]) -> Result<(), String> {
        match self
            .flags
            .iter()
            .find(|(f, _)| f != "--json" && !known.contains(&f.as_str()))
        {
            Some((f, _)) => Err(format!("Unknown option {f}")),
            None => Ok(()),
        }
    }
}

/// The tool a command calls, and its result.
fn execute(cx: &mut Ctx, command: &str, w: Words) -> Result<(&'static str, Value), String> {
    let p = &w.plain;
    let dry = w.flag("--dry-run");
    let (tool, args) = match command {
        "search" => {
            w.unknown_flag(&["--limit"])?;
            let mut a = json!({"query": p.join(" ")});
            if let Some(n) = w.value("--limit")? {
                a["limit"] = json!(number(n)?);
            }
            ("search_tracks", a)
        }
        "track" => {
            w.unknown_flag(&[])?;
            let [id] = p.as_slice() else {
                return Err("Usage: opendj track <id>".into());
            };
            ("get_track", json!({"id": number(id)?}))
        }
        "lists" => {
            w.unknown_flag(&["--history"])?;
            (
                "list_lists",
                json!({"include_history": w.flag("--history")}),
            )
        }
        "list" => match p.first().map(String::as_str) {
            Some("create") if p.len() == 2 => {
                w.unknown_flag(&["--crate", "--in", "--smart", "--keep", "--by"])?;
                let smart = w.value("--smart")?;
                let mut a = json!({
                    "name": p[1],
                    "kind": if smart.is_some() { "smart" } else if w.flag("--crate") { "crate" } else { "list" },
                });
                if let Some(q) = smart {
                    a["query"] = json!(q);
                }
                if let Some(f) = w.value("--in")? {
                    a["parent"] = list_value(f);
                }
                if let Some(n) = w.value("--keep")? {
                    a["limit_count"] = json!(number(n)?);
                }
                if let Some(by) = w.value("--by")? {
                    a["limit_by"] = json!(by);
                }
                ("create_list", a)
            }
            Some("edit") if p.len() == 2 => {
                w.unknown_flag(&["--smart", "--keep", "--by"])?;
                let mut a = json!({"list": list_value(&p[1])});
                if let Some(q) = w.value("--smart")? {
                    a["query"] = json!(q);
                }
                if let Some(n) = w.value("--keep")? {
                    a["limit_count"] = json!(number(n)?);
                }
                if let Some(by) = w.value("--by")? {
                    a["limit_by"] = json!(by);
                }
                ("edit_smart_list", a)
            }
            Some("add") if p.len() >= 2 => {
                w.unknown_flag(&["--where", "--dry-run"])?;
                let ids = track_ids(cx, &p[2..], &w)?;
                (
                    "add_to_list",
                    json!({"list": list_value(&p[1]), "track_ids": ids, "dry_run": dry}),
                )
            }
            Some("create" | "add" | "edit") => {
                return Err(
                    "Usage: opendj list create <name> | opendj list edit <smart list> --smart <search> | opendj list add <list> <ids…>".into(),
                )
            }
            Some(_) if p.len() == 1 => {
                w.unknown_flag(&["--limit"])?;
                let mut a = json!({"list": list_value(&p[0])});
                if let Some(n) = w.value("--limit")? {
                    a["limit"] = json!(number(n)?);
                }
                ("get_list", a)
            }
            _ => return Err("Usage: opendj list <list> (quote a name with spaces)".into()),
        },
        "rate" => {
            w.unknown_flag(&["--where", "--dry-run"])?;
            let Some(rating) = p.first() else {
                return Err("Usage: opendj rate <0-5> <ids…>".into());
            };
            let ids = track_ids(cx, &p[1..], &w)?;
            (
                "set_rating",
                json!({"rating": number(rating)?, "track_ids": ids, "dry_run": dry}),
            )
        }
        "tag" => {
            w.unknown_flag(&["--where", "--dry-run"])?;
            let (Some(verb), Some(group), Some(tag)) = (p.first(), p.get(1), p.get(2)) else {
                return Err("Usage: opendj tag add|remove <group> <tag> <ids…>".into());
            };
            let remove = match verb.as_str() {
                "add" => false,
                "remove" => true,
                _ => return Err("Usage: opendj tag add|remove <group> <tag> <ids…>".into()),
            };
            let ids = track_ids(cx, &p[3..], &w)?;
            (
                "tag_tracks",
                json!({"group": group, "tag": tag, "remove": remove, "track_ids": ids, "dry_run": dry}),
            )
        }
        "health" => {
            w.unknown_flag(&[])?;
            ("health_report", json!({}))
        }
        "plan" => {
            w.unknown_flag(&["--order", "--first", "--save"])?;
            let [list] = p.as_slice() else {
                return Err(
                    "Usage: opendj plan <list> [--order flow] [--first <id>] [--save <name>]"
                        .into(),
                );
            };
            let mut a =
                json!({"list": list_value(list), "order": w.value("--order")?.unwrap_or("flow")});
            if let Some(f) = w.value("--first")? {
                a["first"] = json!(number(f)?);
            }
            if let Some(name) = w.value("--save")? {
                a["save_as"] = json!(name);
            }
            ("plan_set", a)
        }
        "next" => {
            w.unknown_flag(&["--where", "--from", "--limit"])?;
            let [id] = p.as_slice() else {
                return Err("Usage: opendj next <id> [--where <search> | --from <list>]".into());
            };
            let mut a = json!({"track_id": number(id)?});
            if let Some(q) = w.value("--where")? {
                a["query"] = json!(q);
            }
            if let Some(l) = w.value("--from")? {
                a["list"] = list_value(l);
            }
            if let Some(n) = w.value("--limit")? {
                a["limit"] = json!(number(n)?);
            }
            ("suggest_next", a)
        }
        "history" => {
            w.unknown_flag(&[
                "--days",
                "--from",
                "--to",
                "--most",
                "--not-played",
                "--never",
                "--where",
                "--limit",
            ])?;
            if !p.is_empty() {
                return Err("Usage: opendj history [--most | --not-played] [--days N]".into());
            }
            let view = match (w.flag("--most"), w.flag("--not-played")) {
                (true, true) => return Err("Pick --most or --not-played, not both".into()),
                (true, false) => "most_played",
                (false, true) => "not_played",
                (false, false) => "sets",
            };
            let mut a = json!({"view": view});
            if w.flag("--never") {
                a["include_never"] = json!(true);
            }
            for (flag, key) in [("--from", "from"), ("--to", "to"), ("--where", "query")] {
                if let Some(v) = w.value(flag)? {
                    a[key] = json!(v);
                }
            }
            for (flag, key) in [("--days", "days"), ("--limit", "limit")] {
                if let Some(v) = w.value(flag)? {
                    a[key] = json!(number(v)?);
                }
            }
            ("play_history", a)
        }
        _ => return Err(format!("Unknown command {command}; try opendj help")),
    };
    Ok((tool, tools::call(cx, tool, &args)?))
}

/// `analyze` and `stems`: any number of tracks, a tool call per chunk,
/// waiting while a deck plays, with progress on stderr.
fn batch(cx: &mut Ctx, command: &str, w: &Words) -> Result<(&'static str, Value), String> {
    w.unknown_flag(&["--where", "--missing", "--fresh", "--list", "--dry-run"])?;
    let p = &w.plain;
    let (tool, chunk) = if command == "analyze" {
        ("analyze_tracks", tools::MAX_TRACKS)
    } else {
        ("separate_stems", crate::prep::STEMS_MAX)
    };
    let ids: Vec<i64> = if let Some(l) = w.value("--list")? {
        let v = tools::call(
            cx,
            "get_list",
            &json!({"list": list_value(l), "limit": tools::MAX_RESULTS}),
        )?;
        v["tracks"]
            .as_array()
            .map(|a| a.iter().filter_map(|t| t["id"].as_i64()).collect())
            .unwrap_or_default()
    } else if w.flag("--missing") {
        if !p.is_empty() || w.value("--where")?.is_some() {
            return Err("Give track ids, --where or --missing".into());
        }
        tools::search(cx, "")?
            .iter()
            .filter(|t| t.bpm <= 0.0 || t.key.is_empty() || t.grid.is_empty())
            .map(|t| t.id as i64)
            .collect()
    } else if let Some(q) = w.value("--where")? {
        if !p.is_empty() {
            return Err("Give track ids or --where, not both".into());
        }
        tools::search(cx, q)?.iter().map(|t| t.id as i64).collect()
    } else {
        p.iter().map(|s| number(s)).collect::<Result<_, _>>()?
    };
    if ids.is_empty() {
        return Err("No tracks to do".into());
    }
    let progress = |done: f64, total: f64, what: &str| {
        eprint!("\r\x1b[2K{:.0}/{:.0}  {what}", done.floor(), total);
    };
    let job = Job {
        progress: &progress,
        cancelled: &|| false,
        wait_while_playing: true,
    };
    let mut sum = json!({});
    for (n, part) in ids.chunks(chunk).enumerate() {
        let args =
            json!({"track_ids": part, "fresh": w.flag("--fresh"), "dry_run": w.flag("--dry-run")});
        if n > 0 {
            eprintln!();
        }
        let v = tools::call_with(cx, tool, &args, &job)?;
        for (k, x) in v.as_object().into_iter().flatten() {
            match (x, sum.get(k)) {
                (Value::Number(a), Some(Value::Number(b))) => {
                    sum[k] = json!(a.as_u64().unwrap_or(0) + b.as_u64().unwrap_or(0))
                }
                (Value::Array(a), Some(Value::Array(b))) => {
                    sum[k] = json!(b.iter().chain(a).cloned().collect::<Vec<_>>())
                }
                _ => sum[k] = x.clone(),
            }
        }
    }
    eprintln!();
    Ok((tool, sum))
}

/// The tracks a write names: ids, or `--where` with a search.
fn track_ids(cx: &Ctx, ids: &[String], w: &Words) -> Result<Vec<i64>, String> {
    match w.value("--where")? {
        Some(_) if !ids.is_empty() => Err("Give track ids or --where, not both".into()),
        Some(q) => {
            let found = tools::search(cx, q)?;
            if found.len() > tools::MAX_TRACKS {
                return Err(format!(
                    "That search finds {} tracks; at most {} at a time",
                    found.len(),
                    tools::MAX_TRACKS
                ));
            }
            Ok(found.iter().map(|t| t.id as i64).collect())
        }
        None => ids.iter().map(|s| number(s)).collect(),
    }
}

fn number(s: &str) -> Result<i64, String> {
    s.parse().map_err(|_| format!("{s} is not a number"))
}

/// A list named on the command line: its id when it's a number.
fn list_value(s: &str) -> Value {
    s.parse::<i64>().map_or_else(|_| json!(s), |n| json!(n))
}

/// Failures and why a batch stopped, for its summary line.
fn failures(v: &Value) -> String {
    let mut out = String::new();
    let failed = v["failed"].as_array().map_or(0, Vec::len);
    if failed > 0 {
        out.push_str(&format!(", {failed} failed"));
    }
    if let Some(why) = v["stopped"].as_str() {
        out.push_str(&format!(" (stopped: {why}, {} left)", v["left"]));
    }
    out
}

/// A result as a person reads it.
fn text(tool: &str, v: &Value) -> String {
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let track_line = |t: &Value| {
        let mut name = format!("{} - {}", s(t, "artist"), s(t, "title"));
        if !s(t, "remix").is_empty() {
            name.push_str(&format!(" ({})", s(t, "remix")));
        }
        let bpm = t["bpm"]
            .as_f64()
            .map(|b| format!("{b:.1}"))
            .unwrap_or_default();
        let stars = "★".repeat(t["rating"].as_u64().unwrap_or(0) as usize);
        format!("{:>6}  {name}  {bpm}  {}  {stars}", t["id"], s(t, "key"))
    };
    let tracks = |v: &Value| {
        let list: Vec<String> = v["tracks"]
            .as_array()
            .map(|a| a.iter().map(track_line).collect())
            .unwrap_or_default();
        let shown = list.len() as u64;
        let total = v["total"].as_u64().unwrap_or(shown);
        let mut out = list.join("\n");
        if total > shown {
            out.push_str(&format!("\n… {shown} of {total} shown (--limit)"));
        } else if total == 0 {
            out.push_str("No tracks.");
        }
        out
    };
    let dry = |v: &Value| {
        if v["dry_run"].as_bool() == Some(true) {
            " (dry run, nothing changed)"
        } else {
            ""
        }
    };
    match tool {
        "search_tracks" => tracks(v),
        "get_list" => format!("{} ({})\n{}", s(v, "name"), s(v, "kind"), tracks(v)),
        "get_track" => {
            let mut out = track_line(v);
            for (k, label) in [
                ("album", "Album"),
                ("genre", "Genre"),
                ("label", "Label"),
                ("year", "Year"),
                ("grouping", "Grouping"),
                ("comment", "Comment"),
                ("file", "File"),
            ] {
                if !s(v, k).is_empty() {
                    out.push_str(&format!("\n  {label}: {}", s(v, k)));
                }
            }
            let tags: Vec<String> = v["tags"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|t| format!("{}: {}", s(t, "group"), s(t, "tag")))
                        .collect()
                })
                .unwrap_or_default();
            if !tags.is_empty() {
                out.push_str(&format!("\n  Tags: {}", tags.join(", ")));
            }
            let lists: Vec<String> = v["lists"]
                .as_array()
                .map(|a| a.iter().map(|l| s(l, "name")).collect())
                .unwrap_or_default();
            if !lists.is_empty() {
                out.push_str(&format!("\n  In: {}", lists.join(", ")));
            }
            out.push_str(&format!(
                "\n  Played {} times, {} hot cues",
                v["play_count"], v["hot_cues"]
            ));
            out
        }
        "list_lists" => v["lists"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|l| {
                        let n = l["tracks"]
                            .as_u64()
                            .map(|n| format!("  {n} tracks"))
                            .unwrap_or_default();
                        format!("{:>6}  {} ({}){n}", l["id"], s(l, "name"), s(l, "kind"))
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default(),
        "create_list" => format!("Made {} {} ({})", s(v, "kind"), s(v, "name"), v["id"]),
        "edit_smart_list" => format!(
            "{} ({}) now finds: {}{}",
            s(v, "name"),
            v["id"],
            s(v, "query"),
            v["limit"]
                .as_str()
                .map(|l| format!(", keeping {l}"))
                .unwrap_or_default()
        ),
        "add_to_list" => format!(
            "Added {}, {} already in the list{}",
            v["added"],
            v["already_in"],
            dry(v)
        ),
        "set_rating" | "tag_tracks" => format!(
            "Changed {}, {} already so{}",
            v["changed"],
            v["unchanged"],
            dry(v)
        ),
        "analyze_tracks" => format!(
            "Analysed {}, {} already analysed{}",
            v["analysed"],
            v["already_analysed"],
            failures(v)
        ),
        "separate_stems" if v["dry_run"].as_bool() == Some(true) => format!(
            "Would separate {}, {} have stems (dry run)",
            v["would_separate"], v["have_stems"]
        ),
        "separate_stems" => format!(
            "Separated {}, {} had stems{}",
            v["separated"],
            v["have_stems"],
            failures(v)
        ),
        "health_report" => v["checks"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|c| format!("{:>6}  {}", c["tracks"], s(c, "check")))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default(),
        "plan_set" | "suggest_next" => {
            let rows = v["tracks"].as_array().or(v["suggestions"].as_array());
            let mut out: Vec<String> = rows
                .map(|a| {
                    a.iter()
                        .map(|t| {
                            let step = &t["from_previous"];
                            let how = if step.is_null() {
                                String::new()
                            } else {
                                format!(
                                    "   [{} key steps, {}% tempo]",
                                    step["key_steps"], step["bpm_change_pct"]
                                )
                            };
                            format!("{}{how}", track_line(t))
                        })
                        .collect()
                })
                .unwrap_or_default();
            if let Some(m) = v["total_minutes"].as_f64() {
                out.push(format!("{m:.0} minutes"));
            }
            if v["saved_as"].is_object() {
                out.push(format!(
                    "Saved as {} ({})",
                    s(&v["saved_as"], "name"),
                    v["saved_as"]["id"]
                ));
            }
            out.join("\n")
        }
        "play_history" => history_text(v, &track_line),
        _ => v.to_string(),
    }
}

/// `opendj history`: sets under their day, or a ranked list of tracks.
fn history_text(v: &Value, track_line: &dyn Fn(&Value) -> String) -> String {
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let mut out: Vec<String> = Vec::new();
    if let Some(sets) = v["sets"].as_array() {
        let mut day = String::new();
        for set in sets {
            if s(set, "day_name") != day {
                day = s(set, "day_name");
                if !out.is_empty() {
                    out.push(String::new());
                }
                out.push(day.clone());
            }
            let started = s(set, "started");
            let when = started.get(11..).unwrap_or("").to_string();
            out.push(format!(
                "  {}  {} tracks",
                if when.is_empty() {
                    s(set, "name")
                } else {
                    when
                },
                set["track_count"]
            ));
            for t in set["tracks"].as_array().into_iter().flatten() {
                let at = s(t, "played_at");
                out.push(format!(
                    "  {:>5} {}",
                    at.get(11..).unwrap_or(""),
                    track_line(t)
                ));
            }
        }
        if out.is_empty() {
            out.push(format!(
                "Nothing played from {} to {}.",
                s(v, "from"),
                s(v, "to")
            ));
        } else if v["total_sets"].as_u64() > Some(sets.len() as u64) {
            out.push(format!(
                "… {} of {} sets shown (--limit)",
                sets.len(),
                v["total_sets"]
            ));
        }
        return out.join("\n");
    }
    for t in v["tracks"].as_array().into_iter().flatten() {
        let how = match (t["plays"].as_u64(), t["last_played"].as_str()) {
            (Some(n), Some(last)) => format!("   [{n}x, last {last}]"),
            (None, Some(last)) => format!("   [last {last}]"),
            _ => "   [never played]".to_string(),
        };
        out.push(format!("{}{how}", track_line(t)));
    }
    let shown = out.len() as u64;
    if shown == 0 {
        out.push("No tracks.".into());
    } else if v["total"].as_u64() > Some(shown) {
        out.push(format!("… {shown} of {} shown (--limit)", v["total"]));
    }
    out.join("\n")
}

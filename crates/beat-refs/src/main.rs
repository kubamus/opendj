//! Builds beat-grid reference sets from the DJ's own music, for beat-bench
//! (`beat-bench --dir OUT`). Everything stays on this computer: the output
//! folder holds links to the audio and a `.beats` file beside each, one
//! beat a line as `seconds [position]` (position 1 a downbeat).
//!
//!     cargo run --release -p beat-refs -- raveform RAVEFORM_DIR OUT_DIR
//!         [--copies DIR] [--library FILE] [--slack SECONDS]
//!         [--search SECONDS] [--all]
//!     cargo run --release -p beat-refs -- gold OUT_DIR
//!         [--list NAME] [--library FILE]
//!
//! - `raveform`: finds the tracks Raveform annotated (see [`raveform`]) in
//!   the library by artist, title and length (within `--slack`, default
//!   8 s), works out where the annotated beats fall in the DJ's copy (see
//!   [`align`]) and writes the ones whose beats it is sure of, with bar
//!   positions only where it is sure of the bars too. With `--copies DIR`
//!   holding the audio Raveform was annotated on (`<youtube id>.<ext>`),
//!   the copies are lined up directly, which makes the bars sure as well.
//!   `matches.tsv` in OUT_DIR lists every match and its checks; `--all`
//!   writes the unsure ones too, named `unsure-`.
//! - `gold`: the hand-checked grids of the tracks in a library list
//!   (default "Gold grids"): those the DJ edited in grid edit mode, or
//!   whose analysed grid they locked as right. Tracks whose grid nobody
//!   checked are listed and left out.
//!
//! The library is read, never written (default `library.sqlite` in the
//! app's settings folder). Nothing here goes into the repository.

mod align;
mod raveform;

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use opendj_engine::beats::BeatGrid;
use opendj_engine::decode;
use rusqlite::{Connection, OpenFlags};

const USAGE: &str = "usage:
  beat-refs raveform RAVEFORM_DIR OUT_DIR [--copies DIR] [--library FILE] [--slack SECONDS] [--search SECONDS] [--all]
  beat-refs gold OUT_DIR [--list NAME] [--library FILE]";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("raveform") => run_raveform(&args[1..]),
        Some("gold") => run_gold(&args[1..]),
        _ => Err(USAGE.to_string()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(2);
    }
}

/// Options after the positional arguments.
struct Flags {
    positional: Vec<String>,
    library: Option<PathBuf>,
    list: String,
    slack: f64,
    search: f64,
    all: bool,
    copies: Option<PathBuf>,
}

fn flags(args: &[String]) -> Result<Flags, String> {
    let mut f = Flags {
        positional: Vec::new(),
        library: None,
        list: "Gold grids".into(),
        slack: 8.0,
        search: 3.0,
        all: false,
        copies: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or(format!("{a} needs a value\n{USAGE}"))
        };
        match a.as_str() {
            "--library" => f.library = Some(PathBuf::from(value()?)),
            "--list" => f.list = value()?,
            "--slack" => f.slack = value()?.parse().map_err(|_| "--slack: seconds")?,
            "--search" => f.search = value()?.parse().map_err(|_| "--search: seconds")?,
            "--all" => f.all = true,
            "--copies" => f.copies = Some(PathBuf::from(value()?)),
            s if s.starts_with("--") => return Err(format!("unknown option {s}\n{USAGE}")),
            s => f.positional.push(s.to_string()),
        }
    }
    Ok(f)
}

fn library(path: Option<&Path>) -> Result<Connection, String> {
    let path = match path {
        Some(p) => p.to_path_buf(),
        None => std::env::var_os("OPENDJ_CONFIG")
            .map(PathBuf::from)
            .or_else(|| {
                opendj_engine::paths::config_base()
                    .map(|b| b.join(opendj_engine::paths::app_folder_name()))
            })
            .ok_or("no settings folder: pass --library FILE")?
            .join("library.sqlite"),
    };
    Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// A file name from a track's name: no slashes or other characters some
/// systems refuse.
fn file_stem(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c => c,
        })
        .collect();
    s.trim().chars().take(120).collect()
}

/// Puts the audio at `out/stem.ext` (a link, else a copy) and its beats
/// beside it.
fn write_case(
    out: &Path,
    stem: &str,
    audio: &Path,
    beats: &[(f64, Option<u32>)],
) -> Result<(), String> {
    let ext = audio
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("audio");
    let target = out.join(format!("{stem}.{ext}"));
    let _ = fs::remove_file(&target);
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(audio, &target).is_ok();
    #[cfg(not(unix))]
    let linked = fs::hard_link(audio, &target).is_ok();
    if !linked {
        fs::copy(audio, &target).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    let mut text = String::new();
    for (t, p) in beats {
        match p {
            Some(p) => text.push_str(&format!("{t:.4} {p}\n")),
            None => text.push_str(&format!("{t:.4}\n")),
        }
    }
    fs::write(out.join(format!("{stem}.beats")), text).map_err(|e| e.to_string())
}

/// The annotated copy of track `id` in `dir`: a file named after the id,
/// any audio extension. WAV is safest (`yt-dlp -x --audio-format wav -o
/// '%(id)s.%(ext)s'`): ffmpeg trims the AAC encoder delay when it decodes,
/// as most analysis tools do, where reading the `.m4a` here would put
/// every beat 21 ms late.
fn copy_of(dir: &Path, id: &str) -> Option<PathBuf> {
    ["wav"]
        .iter()
        .chain(decode::EXTENSIONS)
        .map(|e| dir.join(format!("{id}.{e}")))
        .find(|p| p.exists())
}

fn run_raveform(args: &[String]) -> Result<(), String> {
    let f = flags(args)?;
    let [dir, out] = f.positional.as_slice() else {
        return Err(USAGE.into());
    };
    let (dir, out) = (Path::new(dir), Path::new(out));
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let annotated = raveform::load(dir)?;
    eprintln!("{} annotated tracks in {}", annotated.len(), dir.display());

    let db = library(f.library.as_deref())?;
    let mut q = db
        .prepare("SELECT path, artist, title, duration FROM tracks")
        .map_err(|e| e.to_string())?;
    let owned: Vec<(raveform::Owned, Vec<String>)> = q
        .query_map([], |r| {
            Ok(raveform::Owned {
                path: r.get(0)?,
                artist: r.get(1)?,
                title: r.get(2)?,
                duration: r.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|o| Path::new(&o.path).exists())
        .map(|o| {
            let w = raveform::words(&format!("{} - {}", o.artist, o.title));
            (o, w)
        })
        .collect();
    eprintln!("{} tracks in the library", owned.len());

    let mut tsv = fs::File::create(out.join("matches.tsv")).map_err(|e| e.to_string())?;
    let _ = writeln!(
        tsv,
        "id\ttitle\tpath\taligned_by\toffset\tcopy_match\ton_beat\twhole_beat\tbeats_sure\tbars_sure"
    );
    let (mut found, mut kept, mut with_bars) = (0, 0, 0);
    for t in &annotated {
        let Some(o) = raveform::find(t, &owned, f.slack) else {
            continue;
        };
        found += 1;
        let audio = match decode::decode(Path::new(&o.path)) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("  can't read {}: {e}", o.path);
                continue;
            }
        };
        let duration = audio.duration();
        // Where the copies differ in length, the difference is most likely
        // at the start: search around both.
        let centre = if t.duration > 0.0 {
            (duration - t.duration) / 2.0
        } else {
            0.0
        };
        let search = f.search + (duration - t.duration).abs() / 2.0;
        let copy = f
            .copies
            .as_deref()
            .and_then(|d| copy_of(d, &t.id))
            .and_then(|p| decode::decode(&p).ok());
        let (fit, how) = match &copy {
            Some(c) => (
                align::align_to_copy(&audio, c, &t.beats, centre, search),
                "copy",
            ),
            None => (align::align(&audio, &t.beats, centre, search), "beats"),
        };
        let Some(fit) = fit else {
            continue;
        };
        let (beats_ok, bars_ok) = (fit.beats_trusted(), fit.bars_trusted());
        let _ = writeln!(
            tsv,
            "{}\t{}\t{}\t{how}\t{:.3}\t{}\t{:.2}\t{:.2}\t{beats_ok}\t{bars_ok}",
            t.id,
            t.title,
            o.path,
            fit.offset,
            fit.copy_match.map_or(String::new(), |m| format!("{m:.2}")),
            fit.on_beat,
            fit.whole_beat
        );
        eprintln!(
            "{} {}  offset {:+.3} s from {how}{}, on beat {:.2}, whole beat {:.2}",
            match (beats_ok, bars_ok) {
                (true, true) => "beats+bars",
                (true, false) => "beats     ",
                _ => "unsure    ",
            },
            t.title,
            fit.offset,
            fit.copy_match
                .map_or(String::new(), |m| format!(" (waveforms {m:.2} alike)")),
            fit.on_beat,
            fit.whole_beat
        );
        if !beats_ok && !f.all {
            continue;
        }
        // Positions only when the bars are sure: without them beat-bench
        // scores tempo and beats and leaves bars out.
        let beats: Vec<(f64, Option<u32>)> = t
            .beats
            .iter()
            .zip(&t.positions)
            .map(|(b, &p)| (b.seconds + fit.offset, bars_ok.then_some(p)))
            .filter(|(s, _)| (0.0..duration).contains(s))
            .collect();
        let stem = file_stem(&format!(
            "{}{} ({})",
            if beats_ok { "" } else { "unsure-" },
            t.title,
            t.id
        ));
        write_case(out, &stem, Path::new(&o.path), &beats)?;
        kept += beats_ok as usize;
        with_bars += bars_ok as usize;
    }
    eprintln!(
        "{found} annotated tracks found in the library; {kept} with sure beats, {with_bars} of them with sure bars; written to {}",
        out.display()
    );
    Ok(())
}

/// The beats of `grid` within the track, with each one's place in its bar
/// (bars four beats long from beat 0, as the app counts them).
fn grid_beats(grid: &BeatGrid, duration: f64) -> Vec<(f64, u32)> {
    if grid.is_empty() {
        return Vec::new();
    }
    let from = grid.beat_at(0.0).ceil() as i64;
    let to = grid.beat_at(duration).floor() as i64;
    (from..=to)
        .map(|b| (grid.seconds_at(b as f64), b.rem_euclid(4) as u32 + 1))
        .filter(|(t, _)| (0.0..duration).contains(t))
        .collect()
}

fn run_gold(args: &[String]) -> Result<(), String> {
    let f = flags(args)?;
    let [out] = f.positional.as_slice() else {
        return Err(USAGE.into());
    };
    let out = Path::new(out);
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let db = library(f.library.as_deref())?;
    let mut q = db
        .prepare(
            "SELECT t.path, t.artist, t.title, t.duration, t.grid, t.grid_source, t.grid_locked
             FROM playlists p JOIN playlist_tracks pt ON pt.playlist_id = p.id
             JOIN tracks t ON t.id = pt.track_id
             WHERE p.name = ?1 AND p.kind = 0 ORDER BY pt.position",
        )
        .map_err(|e| e.to_string())?;
    type Row = (
        String,
        String,
        String,
        f64,
        Option<String>,
        Option<String>,
        bool,
    );
    let rows: Vec<Row> = q
        .query_map([&f.list], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    if rows.is_empty() {
        return Err(format!("no list named \"{}\", or it is empty", f.list));
    }
    let (mut written, mut unchecked) = (0, Vec::new());
    for (path, artist, title, duration, grid, source, locked) in rows {
        let name = format!("{artist} - {title}");
        let grid = grid.map(|g| BeatGrid::from_text(&g)).unwrap_or_default();
        // Edited by hand, or the analysed grid locked as right. A grid
        // imported from another app is locked on import, so that alone
        // doesn't count.
        let checked = match source.as_deref() {
            Some("user") => true,
            Some("analysis") => locked,
            _ => false,
        };
        if grid.is_empty() || !checked || !Path::new(&path).exists() {
            unchecked.push(name);
            continue;
        }
        let duration = if duration > 0.0 {
            duration
        } else {
            decode::decode(Path::new(&path))
                .map(|a| a.duration())
                .unwrap_or(0.0)
        };
        let beats: Vec<(f64, Option<u32>)> = grid_beats(&grid, duration)
            .into_iter()
            .map(|(t, p)| (t, Some(p)))
            .collect();
        write_case(out, &file_stem(&name), Path::new(&path), &beats)?;
        println!(
            "{name}: {} beats, {:.2} BPM{}",
            beats.len(),
            grid.main_bpm(duration),
            if grid.is_dynamic() {
                ", tempo changes"
            } else {
                ""
            }
        );
        written += 1;
    }
    println!("{written} hand-checked grids written to {}", out.display());
    if !unchecked.is_empty() {
        println!("\nNot checked yet (fix the grid in grid edit mode, or lock it if it's right):");
        for n in unchecked {
            println!("  {n}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_beats_count_bars_from_beat_zero() {
        // 120 BPM from 0.5 s: beat -1 at 0.0 s is the bar's fourth beat.
        let g = BeatGrid::constant(120.0, 0.5);
        let b = grid_beats(&g, 3.0);
        let pos: Vec<u32> = b.iter().map(|x| x.1).collect();
        assert_eq!(pos, [4, 1, 2, 3, 4, 1]);
        assert!((b[1].0 - 0.5).abs() < 1e-9);
    }

    #[test]
    fn file_names_lose_slashes() {
        assert_eq!(file_stem("AC/DC - T.N.T: Live"), "AC_DC - T.N.T_ Live");
    }
}

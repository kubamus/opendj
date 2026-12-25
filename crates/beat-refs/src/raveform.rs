//! Reads Raveform's annotated tracks and finds them among the DJ's own.
//!
//! Raveform (Kim et al., TISMIR) annotated beats, downbeats and sections
//! of 1,423 EDM tracks played in DJ mixes, on audio from YouTube. It ships
//! the annotations, not the audio: `tracks.jsonl` names each track (`id`
//! is its YouTube video, `title` reads "Artist - Title [Label - Cat]",
//! `duration` in seconds) and `structures/beats/<n>.<id>.beat.csv` (`n` a
//! running number) holds the beats of the 1,423 annotated ones as
//! `time,downbeat,section` (downbeat is the beat's place in its bar, 1 for
//! a downbeat).

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::align::Beat;

/// One annotated track.
pub struct Annotated {
    pub id: String,
    pub title: String,
    pub duration: f64,
    pub beats: Vec<Beat>,
    /// Each beat's place in its bar, 1 for a downbeat.
    pub positions: Vec<u32>,
}

/// The annotated tracks under `dir` (the unzipped dataset).
pub fn load(dir: &Path) -> Result<Vec<Annotated>, String> {
    let list = dir.join("tracks.jsonl");
    let text = fs::read_to_string(&list).map_err(|e| format!("{}: {e}", list.display()))?;
    let beats_dir = dir.join("structures").join("beats");
    // The annotated files by track id: `0002.kfJQCu-Jbec.beat.csv`.
    let files: HashMap<String, std::path::PathBuf> = fs::read_dir(&beats_dir)
        .map_err(|e| format!("{}: {e}", beats_dir.display()))?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let stem = name.strip_suffix(".beat.csv")?;
            let id = stem.split_once('.').map_or(stem, |(_, id)| id);
            Some((id.to_string(), e.path()))
        })
        .collect();
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let v: serde_json::Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        let (Some(id), Some(title)) = (v["id"].as_str(), v["title"].as_str()) else {
            continue;
        };
        let Some(Ok(csv)) = files.get(id).map(fs::read_to_string) else {
            continue;
        };
        let (beats, positions) = parse_beats(&csv);
        if beats.is_empty() {
            continue;
        }
        out.push(Annotated {
            id: id.to_string(),
            title: title.to_string(),
            duration: v["duration"].as_f64().unwrap_or(0.0),
            beats,
            positions,
        });
    }
    Ok(out)
}

/// Reads a `time,downbeat,section` file.
pub fn parse_beats(csv: &str) -> (Vec<Beat>, Vec<u32>) {
    let (mut beats, mut positions) = (Vec::new(), Vec::new());
    let mut section_before: Option<String> = None;
    for line in csv.lines().skip(1) {
        let mut cols = line.split(',');
        let (Some(t), Some(p)) = (cols.next(), cols.next()) else {
            continue;
        };
        let (Ok(t), Ok(p)) = (t.trim().parse::<f64>(), p.trim().parse::<f64>()) else {
            continue;
        };
        let section = cols.next().unwrap_or("").trim().to_string();
        let section_start = section_before.as_ref().is_some_and(|s| *s != section);
        section_before = Some(section);
        beats.push(Beat {
            seconds: t,
            section_start,
        });
        positions.push(p.max(1.0) as u32);
    }
    (beats, positions)
}

/// Words of a name for matching: lower case, the label in square brackets
/// and "original mix" left out, joining words and punctuation gone.
pub fn words(name: &str) -> Vec<String> {
    let mut s = String::new();
    let mut depth = 0;
    for c in name.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => s.push(c),
            _ => {}
        }
    }
    let s = s.to_lowercase();
    // Only the joining words go ("feat.", "and", "&", "vs", "x"): the
    // artists they join are usually named in the other copy too, in its
    // artist or its title.
    let mut out: Vec<String> = s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| {
            !w.is_empty() && !matches!(*w, "feat" | "ft" | "featuring" | "and" | "vs" | "x")
        })
        .map(str::to_string)
        .collect();
    // "Original Mix" says nothing; a remixer's name does.
    if let Some(i) = out
        .windows(2)
        .position(|p| p[0] == "original" && p[1] == "mix")
    {
        out.drain(i..i + 2);
    }
    out
}

/// A track of the DJ's library.
pub struct Owned {
    pub path: String,
    pub artist: String,
    pub title: String,
    pub duration: f64,
}

/// How alike two names are: shared words over all words (Jaccard).
fn likeness(a: &[String], b: &[String]) -> f64 {
    let mut count: HashMap<&str, i32> = HashMap::new();
    for w in a {
        *count.entry(w).or_default() += 1;
    }
    let mut shared = 0;
    for w in b {
        if let Some(c) = count.get_mut(w.as_str()) {
            if *c > 0 {
                *c -= 1;
                shared += 1;
            }
        }
    }
    let all = a.len() + b.len() - shared;
    if all == 0 {
        0.0
    } else {
        shared as f64 / all as f64
    }
}

/// The owned track that is `t`, if one is: names alike (0.8 and up) and
/// lengths within `slack` seconds, the closest name winning.
pub fn find<'a>(t: &Annotated, owned: &'a [(Owned, Vec<String>)], slack: f64) -> Option<&'a Owned> {
    let want = words(&t.title);
    owned
        .iter()
        .filter(|(o, _)| t.duration <= 0.0 || (o.duration - t.duration).abs() <= slack)
        .map(|(o, w)| (o, likeness(&want, w)))
        .filter(|(_, l)| *l >= 0.8)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(o, _)| o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_without_label_and_original_mix() {
        let a = words("Secret Cinema & Egbert - Maximaal [Drumcode - DC159]");
        let b = words("Secret Cinema, Egbert - Maximaal (Original Mix)");
        assert_eq!(a, b);
        let c = words("Secret Cinema & Egbert - Maximaal (Egbert Remix)");
        assert!(likeness(&a, &c) < 0.8);
    }

    #[test]
    fn loads_numbered_beat_files_by_id() {
        let dir = std::env::temp_dir().join(format!("beat-refs-{}", std::process::id()));
        let beats = dir.join("structures").join("beats");
        fs::create_dir_all(&beats).unwrap();
        fs::write(
            dir.join("tracks.jsonl"),
            "{\"id\":\"kfJQCu-Jbec\",\"title\":\"A - B [L]\",\"duration\":430.0}\n\
             {\"id\":\"notAnnotated\",\"title\":\"C - D\",\"duration\":300.0}\n",
        )
        .unwrap();
        fs::write(
            beats.join("0002.kfJQCu-Jbec.beat.csv"),
            "time,downbeat,section\n0.11,1,intro\n0.59,2,intro\n",
        )
        .unwrap();
        let got = load(&dir).unwrap();
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].id.as_str(), got[0].beats.len()), ("kfJQCu-Jbec", 2));
    }

    #[test]
    fn beats_mark_where_sections_start() {
        let (beats, pos) = parse_beats(
            "time,downbeat,section\n0.18,1,intro\n0.65,2,intro\n1.12,3,drop\n1.59,4,drop\n",
        );
        assert_eq!(pos, [1, 2, 3, 4]);
        let starts: Vec<bool> = beats.iter().map(|b| b.section_start).collect();
        assert_eq!(starts, [false, false, true, false]);
    }

    #[test]
    fn finds_the_owned_copy_of_the_same_length() {
        let owned = |artist: &str, title: &str, duration: f64| {
            let o = Owned {
                path: format!("/m/{title}.flac"),
                artist: artist.into(),
                title: title.into(),
                duration,
            };
            let w = words(&format!("{} - {}", o.artist, o.title));
            (o, w)
        };
        let lib = [
            owned("Secret Cinema & Egbert", "Maximaal", 312.0),
            owned("Secret Cinema & Egbert", "Maximaal", 524.0),
            owned("Egbert", "Ultra", 525.0),
        ];
        let t = Annotated {
            id: "x".into(),
            title: "Secret Cinema & Egbert - Maximaal [Drumcode - DC159]".into(),
            duration: 525.3,
            beats: Vec::new(),
            positions: Vec::new(),
        };
        let found = find(&t, &lib, 8.0).expect("a match");
        assert_eq!(found.duration, 524.0);
    }
}

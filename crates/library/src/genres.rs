//! The genre table shipped with the app: known genres, each with its
//! parent genre and the other ways it is written (`genres.txt`), and what
//! Library Health's Tags page works out from it. Nothing here touches the
//! library: it takes names and track counts and says what it found.

use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("genres.txt");

/// A genre the table knows.
#[derive(Debug, PartialEq, Eq)]
pub struct Genre {
    /// As DJs and stores write it: "Drum & Bass".
    pub name: &'static str,
    /// Its top-level genre ("House" for "Deep House"); itself at the top.
    pub parent: &'static str,
}

struct Table {
    genres: Vec<Genre>,
    /// Key of a name or of another spelling, to its place in `genres`.
    by_key: HashMap<String, usize>,
}

/// A table line: how deep it is, its name and its other spellings.
fn parse_line(line: &str) -> Option<(usize, &str, impl Iterator<Item = &str>)> {
    let depth = line.chars().take_while(|c| *c == '\t').count();
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut parts = line.split('|').map(str::trim);
    let name = parts.next()?;
    Some((depth, name, parts))
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let mut genres = Vec::new();
        let mut by_key = HashMap::new();
        let mut top = "";
        for (depth, name, others) in TABLE.lines().filter_map(parse_line) {
            if depth == 0 {
                top = name;
            }
            let at = genres.len();
            genres.push(Genre { name, parent: top });
            by_key.entry(key(name)).or_insert(at);
            for other in others {
                by_key.entry(key(other)).or_insert(at);
            }
        }
        Table { genres, by_key }
    })
}

/// A letter without its accent, for the ones genre names use.
fn plain(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        c => c,
    }
}

/// What a genre name comes down to when case, spaces, punctuation, accents
/// and the ways of writing "and" are set aside: "Drum & Bass",
/// "drum and bass" and "Drum'n'Bass" all give "drumandbass". A trailing
/// "music" is dropped ("House Music", and "Bass" for "Bass Music").
pub fn key(name: &str) -> String {
    let lower: String = name
        .chars()
        .flat_map(char::to_lowercase)
        .map(plain)
        .collect();
    let spaced = lower.replace("'n'", " and ").replace(['&', '+'], " and ");
    let mut k = String::new();
    for word in spaced.split_whitespace() {
        if word == "n" {
            k.push_str("and");
        } else {
            k.extend(word.chars().filter(|c| c.is_alphanumeric()));
        }
    }
    match k.strip_suffix("music") {
        Some(rest) if !rest.is_empty() => rest.to_string(),
        _ => k,
    }
}

/// The genre the table has for a name, however it is written.
pub fn known(name: &str) -> Option<&'static Genre> {
    let t = table();
    t.by_key.get(&key(name)).map(|i| &t.genres[*i])
}

/// The key two names share when they mean the same genre: the table
/// genre's when the table knows the name, else the name's own.
pub fn twin_key(name: &str) -> String {
    match known(name) {
        Some(g) => key(g.name),
        None => key(name),
    }
}

/// Genres that mean the same, from each name with its tracks: the
/// spelling kept (the most used; between equals, one with capitals), then
/// the others. Sorted by the spelling kept.
pub fn twins(names: &[(String, usize)]) -> Vec<(String, Vec<String>)> {
    twins_by(names, twin_key)
}

/// Names that share a key, as [`twins`] gives them.
pub fn twins_by(
    names: &[(String, usize)],
    key: impl Fn(&str) -> String,
) -> Vec<(String, Vec<String>)> {
    let mut by_key: HashMap<String, Vec<&(String, usize)>> = HashMap::new();
    for n in names {
        by_key.entry(key(&n.0)).or_default().push(n);
    }
    let mut twins: Vec<(String, Vec<String>)> = by_key
        .into_values()
        .filter(|v| v.len() > 1)
        .map(|v| {
            let keep = v
                .iter()
                .max_by_key(|n| {
                    (
                        n.1,
                        n.0.chars().any(char::is_uppercase),
                        std::cmp::Reverse(&n.0),
                    )
                })
                .map(|n| n.0.clone())
                .unwrap_or_default();
            let others = v
                .iter()
                .map(|n| n.0.clone())
                .filter(|n| *n != keep)
                .collect();
            (keep, others)
        })
        .collect();
    twins.sort_by_key(|t| t.0.to_lowercase());
    twins
}

/// Whether a name stands in for no genre at all: "Other", "Unknown",
/// "Misc", "-".
pub fn placeholder(name: &str) -> bool {
    crate::health::says_nothing(name)
        || [
            "misc",
            "miscellaneous",
            "various",
            "genre",
            "default",
            "general",
            "unclassifiable",
            "undefined",
            "unsorted",
            "music",
        ]
        .contains(&name.trim().to_lowercase().as_str())
}

/// How many letters must change to turn one key into the other: a letter
/// wrong, missing or extra, or two neighbours swapped, each count one.
/// Gives up past `most`.
fn edits(a: &[char], b: &[char], most: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > most {
        return None;
    }
    let mut before = vec![0usize; b.len() + 1];
    let mut last: Vec<usize> = (0..=b.len()).collect();
    let mut this = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        this[0] = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut d = (last[j - 1] + cost).min(last[j] + 1).min(this[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(before[j - 2] + 1);
            }
            this[j] = d;
        }
        std::mem::swap(&mut before, &mut last);
        std::mem::swap(&mut last, &mut this);
    }
    Some(last[b.len()]).filter(|d| *d <= most)
}

/// The known genre an unknown name is most likely a slip for: one letter
/// off, or two in a long name. None for a known genre, a placeholder, a
/// short name ("Trap" is not "Rap") or when two genres are as close.
pub fn suggest(name: &str) -> Option<&'static Genre> {
    let k: Vec<char> = key(name).chars().collect();
    if k.len() < 5 || placeholder(name) || known(name).is_some() {
        return None;
    }
    let most = if k.len() >= 10 { 2 } else { 1 };
    let t = table();
    let mut best: Option<(usize, usize)> = None;
    let mut tied = false;
    for (other, at) in &t.by_key {
        let other: Vec<char> = other.chars().collect();
        let Some(d) = edits(&k, &other, most) else {
            continue;
        };
        match best {
            Some((b, g)) if d == b && g != *at => tied = true,
            Some((b, _)) if d >= b => {}
            _ => {
                best = Some((d, *at));
                tied = false;
            }
        }
    }
    best.filter(|_| !tied).map(|(_, at)| &t.genres[at])
}

/// A genre the table doesn't know, with its tracks and the spelling to
/// give it when a known genre is close.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unknown {
    pub name: String,
    pub tracks: usize,
    pub suggestion: Option<String>,
}

/// The spelling of a known genre the library uses most, else the table's.
pub fn spelling_in_use(names: &[(String, usize)], genre: &Genre) -> String {
    let k = key(genre.name);
    names
        .iter()
        .filter(|n| twin_key(&n.0) == k)
        .max_by_key(|n| (n.1, std::cmp::Reverse(&n.0)))
        .map_or_else(|| genre.name.to_string(), |n| n.0.clone())
}

/// The names the table doesn't know, in the order given. Combined genres
/// are not among them: see [`split`].
pub fn unknown(names: &[(String, usize)]) -> Vec<Unknown> {
    names
        .iter()
        .filter(|n| known(&n.0).is_none() && parts(&n.0).is_none())
        .map(|(name, tracks)| Unknown {
            name: name.clone(),
            tracks: *tracks,
            suggestion: suggest(name).map(|g| spelling_in_use(names, g)),
        })
        .collect()
}

/// The genres a combined name holds, as written and in order: "House /
/// Techno" gives House and Techno. None for a name the table knows whole
/// ("Drum & Bass"), a name with no separator, or one where no part is a
/// known genre. Parts split at `/`, `,`, `;` and `|`; at `&`, `+` and
/// "and" only when every part is then a known genre ("House & Techno",
/// but not "Rhythm & Sound").
pub fn parts(name: &str) -> Option<Vec<String>> {
    if known(name).is_some() {
        return None;
    }
    let split = |seps: &[&str]| -> Vec<String> {
        let mut parts = vec![name.to_string()];
        for sep in seps {
            parts = parts
                .iter()
                .flat_map(|p| p.split(sep))
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect();
        }
        parts
    };
    let hard = split(&["/", ",", ";", "|"]);
    if hard.len() > 1 {
        return hard.iter().any(|p| known(p).is_some()).then_some(hard);
    }
    let soft = split(&["&", "+", " and ", " And ", " AND "]);
    (soft.len() > 1 && soft.iter().all(|p| known(p).is_some())).then_some(soft)
}

/// What Split makes of a combined genre: the genre kept and the others,
/// each in the spelling the library uses most when the table knows it,
/// else as written. A genre named twice is kept once.
pub fn split(names: &[(String, usize)], name: &str) -> Option<(String, Vec<String>)> {
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for part in parts(name)? {
        let k = twin_key(&part);
        if seen.contains(&k) {
            continue;
        }
        seen.push(k);
        out.push(match known(&part) {
            Some(g) => spelling_in_use(names, g),
            None => part,
        });
    }
    let first = out.remove(0);
    Some((first, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_set_aside_how_and_is_written() {
        for name in [
            "Drum & Bass",
            "drum and bass",
            "Drum'n'Bass",
            "Drum n Bass",
            "DRUM+BASS",
            "Drum-and-Bass",
        ] {
            assert_eq!(key(name), "drumandbass", "{name}");
        }
        assert_eq!(key("Reggaetón"), "reggaeton");
        assert_eq!(key("House Music"), "house");
        assert_eq!(key("Video Game Music"), "videogame");
        assert_eq!(key("Music"), "music");
        // A lone letter n inside a word is left alone.
        assert_eq!(key("Northern Soul"), "northernsoul");
    }

    #[test]
    fn knows_genres_however_written() {
        for (written, name, parent) in [
            ("deep house", "Deep House", "House"),
            ("Deep-House", "Deep House", "House"),
            ("DnB", "Drum & Bass", "Drum & Bass"),
            ("d&b", "Drum & Bass", "Drum & Bass"),
            ("Liquid Funk", "Liquid Drum & Bass", "Drum & Bass"),
            ("Psy-Trance", "Psytrance", "Trance"),
            ("hip-hop", "Hip Hop", "Hip Hop"),
            ("RnB", "R&B", "R&B"),
            ("Melodic House & Techno", "Melodic House & Techno", "House"),
            ("Techno", "Techno", "Techno"),
        ] {
            let g = known(written).unwrap_or_else(|| panic!("{written} not known"));
            assert_eq!((g.name, g.parent), (name, parent), "{written}");
        }
        for unknown in ["Deep Huose", "Other", "Sunrise Set", "House / Techno", ""] {
            assert_eq!(known(unknown), None, "{unknown}");
        }
    }

    /// A name that is a genre of its own never stands for another genre.
    #[test]
    fn genres_of_their_own_stay_apart() {
        for (a, b) in [
            ("Garage", "UK Garage"),
            ("Hardcore", "Hardcore Punk"),
            ("Electronic", "EDM"),
            ("Minimal", "Minimal Techno"),
            ("Electro", "Electro House"),
            ("Dub", "Dubstep"),
            ("Funk", "Baile Funk"),
            ("Trap", "Rap"),
        ] {
            assert_ne!(twin_key(a), twin_key(b), "{a} / {b}");
        }
    }

    #[test]
    fn table_is_well_formed() {
        let mut keys: HashMap<String, &str> = HashMap::new();
        let mut last_depth = 0;
        let mut lines = 0;
        for (depth, name, others) in TABLE.lines().filter_map(parse_line) {
            lines += 1;
            assert!(depth <= last_depth + 1, "{name} is indented too far");
            last_depth = depth;
            for n in std::iter::once(name).chain(others) {
                assert!(!n.is_empty(), "an empty name beside {name}");
                let k = key(n);
                assert!(!k.is_empty(), "{n} has no letters");
                if let Some(first) = keys.insert(k, name) {
                    panic!("{n} (under {name}) is also {first}");
                }
            }
        }
        assert!(lines > 800, "{lines} genres");
        assert_eq!(table().genres.len(), lines);
        // Every parent is a top-level genre of the table.
        for g in &table().genres {
            assert_eq!(known(g.parent).map(|p| p.parent), Some(g.parent));
        }
    }

    fn names(list: &[(&str, usize)]) -> Vec<(String, usize)> {
        list.iter().map(|(n, c)| (n.to_string(), *c)).collect()
    }

    #[test]
    fn twins_by_meaning_keep_the_most_used_spelling() {
        let t = twins(&names(&[
            ("Drum & Bass", 40),
            ("Drum and Bass", 6),
            ("DnB", 2),
            ("Deep House", 2),
            ("deep house", 1),
            ("Techno", 9),
            ("Garage", 3),
            ("UK Garage", 3),
        ]));
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].0, "Deep House");
        assert_eq!(t[0].1, ["deep house"]);
        assert_eq!(t[1].0, "Drum & Bass");
        let mut others = t[1].1.clone();
        others.sort();
        assert_eq!(others, ["DnB", "Drum and Bass"]);
    }

    #[test]
    fn unknown_names_twin_by_their_own_key() {
        let t = twins(&names(&[("synth", 1), ("Synth", 1), ("Sunrise Set", 4)]));
        assert_eq!(t, [("Synth".to_string(), vec!["synth".to_string()])]);
    }
    #[test]
    fn suggests_the_genre_a_slip_was_meant_to_be() {
        for (written, meant) in [
            ("Deep Huose", Some("Deep House")),
            ("Tehcno", Some("Techno")),
            ("Tech Hous", Some("Tech House")),
            ("Progresive Huose", Some("Progressive House")),
            ("Drum & Bas", Some("Drum & Bass")),
            // Known, placeholders, short names and the DJ's own genres.
            ("Deep House", None),
            ("Other", None),
            ("Misc", None),
            ("Unknown Genre", None),
            ("Trap", None),
            ("Rapp", None),
            ("Sunrise Set", None),
            ("House / Techno", None),
        ] {
            assert_eq!(suggest(written).map(|g| g.name), meant, "{written}");
        }
    }

    #[test]
    fn no_known_genre_is_one_slip_from_being_told_it_is_another() {
        // Suggestions are only for unknown names, whatever sits near them.
        for g in &table().genres {
            assert_eq!(suggest(g.name), None, "{}", g.name);
        }
    }

    #[test]
    fn unknown_names_get_the_spelling_the_library_uses() {
        let u = unknown(&names(&[
            ("deep house", 30),
            ("Deep House", 4),
            ("Deep Huose", 1),
            ("Other", 7),
            ("Sunrise Set", 2),
            ("Tehcno", 1),
        ]));
        let got: Vec<(&str, Option<&str>)> = u
            .iter()
            .map(|u| (u.name.as_str(), u.suggestion.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                ("Deep Huose", Some("deep house")),
                ("Other", None),
                ("Sunrise Set", None),
                ("Tehcno", Some("Techno")),
            ]
        );
        assert_eq!(u[0].tracks, 1);
    }
    #[test]
    fn combined_genres_come_apart_in_order() {
        let p = |n: &str| parts(n).map(|v| v.join("|"));
        assert_eq!(p("House / Techno"), Some("House|Techno".into()));
        assert_eq!(p("Disco, Funk;Soul"), Some("Disco|Funk|Soul".into()));
        assert_eq!(p("R&B/Soul"), Some("R&B|Soul".into()));
        assert_eq!(p("House & Techno"), Some("House|Techno".into()));
        assert_eq!(p("Funk and Soul"), Some("Funk|Soul".into()));
        // An unknown part is kept as written.
        assert_eq!(p("House / Sunrise Set"), Some("House|Sunrise Set".into()));
        // Known whole, no separator, or nothing known in it.
        for whole in [
            "Drum & Bass",
            "Melodic House & Techno",
            "Hip-Hop/Rap",
            "Deep House",
            "Rhythm & Sound",
            "Sunrise / Sunset",
            "House /",
            "",
        ] {
            assert_eq!(parts(whole), None, "{whole}");
        }
    }
    #[test]
    fn split_keeps_the_first_genre_in_the_spelling_in_use() {
        let lib = names(&[
            ("deep house", 9),
            ("House / Techno", 3),
            ("Deep-House, Techno, deep house", 1),
            ("Other / Stuff", 1),
        ]);
        assert_eq!(
            split(&lib, "House / Techno"),
            Some(("House".into(), vec!["Techno".into()]))
        );
        assert_eq!(
            split(&lib, "Deep-House, Techno, deep house"),
            Some(("deep house".into(), vec!["Techno".into()]))
        );
        assert_eq!(split(&lib, "deep house"), None);
        // Combined genres are not listed as unknown; the rest are.
        let u: Vec<String> = unknown(&lib).into_iter().map(|u| u.name).collect();
        assert_eq!(u, ["Other / Stuff"]);
    }
}

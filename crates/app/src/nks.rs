//! Presets made for Native Kontrol Standard keyboards (`.nksf` files),
//! which many plugin makers ship: listed with their tags, read only, for
//! the plugins openDJ can load them into.
//!
//! Where they are comes from the keyboard software's own browser database
//! (the newest one that lists any), plus the user's own folder; what each one is
//! comes from the file itself. A file is a RIFF form `NIKS` of four
//! chunks, each starting with a version (1): `NISI` (its name, maker,
//! bank, types and characters, in MessagePack), `NICA` (knob pages),
//! `PLID` (the plugin it is for) and `PCHK` (the plugin's state, in the
//! plugin's own format).
//!
//! Only presets whose state a plugin is known to take are listed: a whole
//! `.vstpreset` inside (for a VST3), or an Audio Unit whose state field
//! for it is known ([`AU_FIELDS`]). Arturia's are left out: its own
//! library lists them (`crate::arturia`).

use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

/// One preset file, with what it says about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub name: String,
    pub path: PathBuf,
    /// Its maker ("Applied Acoustics Systems").
    pub vendor: String,
    /// The product and bank it is in ("Lounge Lizard EP-4", "Classic
    /// Tracks EPs").
    pub product: String,
    pub bank: String,
    pub uuid: String,
    /// Its sound types and sub-type, as `crate::presets` names them.
    pub types: Vec<String>,
    pub subtype: String,
    pub styles: Vec<String>,
    pub characters: Vec<String>,
    /// The plugin it is for: its VST2 id (an Audio Unit's sub-type, for
    /// most), its VST3 class id when given, and its name when given.
    pub magic: u32,
    pub vst3_uid: Option<[u32; 4]>,
    pub plugin_name: String,
    /// Its state is a whole `.vstpreset` file.
    pub vstpreset: bool,
}

/// Audio Units whose state takes a preset's in one field of their saved
/// state, by maker code, and that field.
const AU_FIELDS: [(&str, &str); 1] = [("AAS ", "AAS _lua_state")];

/// The keyboard software's browser databases, newest first.
pub fn databases() -> Vec<PathBuf> {
    let base = if cfg!(target_os = "macos") {
        opendj_engine::paths::home_dir().map(|h| {
            h.join("Library")
                .join("Application Support")
                .join("Native Instruments")
        })
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Native Instruments"))
    } else {
        None
    };
    let Some(base) = base else {
        return Vec::new();
    };
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = [
        "Maschine 3",
        "Komplete Kontrol/Browser Data",
        "Komplete Kontrol",
        "Maschine 2",
    ]
    .iter()
    .map(|d| base.join(d).join("komplete.db3"))
    .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
    .collect();
    found.sort_by_key(|a| std::cmp::Reverse(a.0));
    found.into_iter().map(|(_, p)| p).collect()
}

/// The user's own folder of presets.
fn user_folder() -> Option<PathBuf> {
    let docs = opendj_engine::paths::home_dir()?.join("Documents");
    Some(docs.join("Native Instruments").join("User Content"))
}

/// When what lists the presets last changed, to read them again only then.
pub fn changed() -> Option<std::time::SystemTime> {
    databases()
        .into_iter()
        .chain(user_folder())
        .filter_map(|p| std::fs::metadata(p).ok()?.modified().ok())
        .max()
}

/// Every instrument preset file database `db` lists, except
/// Arturia's.
fn listed_files(db: &Path) -> Result<Vec<PathBuf>, String> {
    let db = Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("can't open it ({e})"))?;
    let rows = |sql: &str| -> Result<Vec<(String, String)>, rusqlite::Error> {
        let mut q = db.prepare(sql)?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.flatten().collect())
    };
    let found = rows(
        "SELECT s.file_name, IFNULL(b.bcvendor, '') FROM k_sound_info s
         LEFT JOIN k_bank_chain b ON b.id = s.bank_chain_id
         WHERE (s.device_type_flags & 1) != 0 AND lower(IFNULL(s.file_ext, '')) = 'nksf'",
    )
    // A database laid out otherwise still names its files.
    .or_else(|_| rows("SELECT file_name, '' FROM k_sound_info"))
    .map_err(|e| e.to_string())?;
    Ok(found
        .into_iter()
        .filter(|(_, vendor)| !vendor.eq_ignore_ascii_case("Arturia"))
        .map(|(file, _)| PathBuf::from(file))
        .collect())
}

/// The `.nksf` files under `dir`, a few folders deep.
fn files_under(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let path = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            if depth > 0 {
                files_under(&path, depth - 1, out);
            }
        } else if is_nksf(&path) {
            out.push(path);
        }
    }
}

fn is_nksf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("nksf"))
}

/// Every instrument preset found, but Arturia's, once each (a product
/// can ship the same files in two folders).
pub fn read() -> Vec<Found> {
    // The newest database that lists anything: one can be newer and empty.
    let mut files = Vec::new();
    for db in databases() {
        match listed_files(&db) {
            Ok(f) if !f.is_empty() => {
                files = f;
                break;
            }
            Ok(_) => {}
            Err(e) => eprintln!("NKS presets: {}: {e}", db.display()),
        }
    }
    if let Some(dir) = user_folder() {
        files_under(&dir, 6, &mut files);
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for path in files {
        if !is_nksf(&path) || path.components().any(|c| c.as_os_str() == "Arturia") {
            continue;
        }
        let Ok(found) = read_file(&path) else {
            continue;
        };
        if found.vendor.eq_ignore_ascii_case("Arturia") {
            continue;
        }
        let id = if found.uuid.is_empty() {
            format!("{}\n{}\n{}", found.product, found.bank, found.name)
        } else {
            found.uuid.clone()
        };
        if seen.insert(id) {
            out.push(found);
        }
    }
    out
}

/// How long a tag chunk may be: past this a file is taken as damaged.
const MAX_CHUNK: u32 = 4 << 20;

/// What preset file `path` says about itself.
pub fn read_file(path: &Path) -> Result<Found, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut head = [0u8; 12];
    f.read_exact(&mut head).map_err(|e| e.to_string())?;
    if &head[..4] != b"RIFF" || &head[8..] != b"NIKS" {
        return Err("it isn't a preset file".into());
    }
    let mut out = Found {
        path: path.to_path_buf(),
        ..Found::default()
    };
    let mut tagged = false;
    loop {
        let mut chunk = [0u8; 8];
        if f.read_exact(&mut chunk).is_err() {
            break;
        }
        let size = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        if &chunk[..4] == b"PCHK" {
            let mut start = [0u8; 8];
            let n = f.read(&mut start).map_err(|e| e.to_string())?;
            out.vstpreset = n == 8 && &start[4..] == b"VST3";
            break;
        }
        let wanted = matches!(&chunk[..4], b"NISI" | b"PLID");
        if !wanted {
            let skip = i64::from(size) + i64::from(size & 1);
            f.seek(SeekFrom::Current(skip)).map_err(|e| e.to_string())?;
            continue;
        }
        if !(4..=MAX_CHUNK).contains(&size) {
            return Err("it is damaged".into());
        }
        let mut data = vec![0u8; size as usize + (size & 1) as usize];
        f.read_exact(&mut data).map_err(|e| e.to_string())?;
        let value = crate::msgpack::read(&data[4..size as usize])?;
        if &chunk[..4] == b"NISI" {
            tag(&mut out, &value);
            tagged = true;
        } else {
            plugin_id(&mut out, &value);
        }
    }
    if !tagged || out.name.is_empty() {
        return Err("it says nothing about itself".into());
    }
    Ok(out)
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().trim().to_string()
}

/// Its `NISI` chunk: name, maker, bank, types and characters.
fn tag(out: &mut Found, v: &Value) {
    out.name = text(&v["name"]);
    out.vendor = text(&v["vendor"]);
    let chain: Vec<String> = v["bankchain"]
        .as_array()
        .map(|a| a.iter().map(text).collect())
        .unwrap_or_default();
    out.product = chain.first().cloned().unwrap_or_default();
    out.bank = chain.get(1).cloned().unwrap_or_default();
    out.uuid = [&v["uuid"], &v["UUID"]]
        .into_iter()
        .map(text)
        .find(|u| !u.is_empty())
        .unwrap_or_default();
    for pair in v["types"].as_array().into_iter().flatten() {
        let kind = text(&pair[0]);
        let sub = text(&pair[1]);
        let Some((t, s)) = sound_type(&kind, &sub) else {
            continue;
        };
        if !out.types.iter().any(|x| x == t) {
            out.types.push(t.to_string());
        }
        if let (Some(s), true) = (s, out.subtype.is_empty()) {
            out.subtype = s.to_string();
        }
    }
    let modes = [&v["modes"], &v["characters"]];
    for m in modes.into_iter().filter_map(Value::as_array).flatten() {
        character(out, &text(m));
    }
}

/// Its `PLID` chunk: the plugin it is for.
fn plugin_id(out: &mut Found, v: &Value) {
    out.magic = v["VST.magic"].as_u64().unwrap_or(0) as u32;
    out.vst3_uid = v["VST3.uid"].as_array().and_then(|a| {
        let ints: Vec<u32> = a
            .iter()
            .filter_map(|x| x.as_u64())
            .map(|x| x as u32)
            .collect();
        <[u32; 4]>::try_from(ints).ok()
    });
    out.plugin_name = text(&v["pluginName"]);
}

/// A name as compared: lower case, with "Piano/Keys" and "Piano / Keys"
/// alike.
fn plain(s: &str) -> String {
    s.split('/')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" / ")
        .to_lowercase()
}

/// openDJ's sound type, and sub-type when one fits, for a preset file's
/// type and sub-type. Effect types and mixed ones have none.
fn sound_type(kind: &str, sub: &str) -> Option<(&'static str, Option<&'static str>)> {
    let sub = plain(sub);
    let has = |w: &str| sub.contains(w);
    let pick = |t: &'static str, rules: &[(&str, &'static str)]| {
        let s = rules.iter().find(|(w, _)| has(w)).map(|(_, s)| *s);
        Some((t, s))
    };
    match plain(kind).as_str() {
        "bass" => pick("Bass", &[("line", "Bass Line"), ("sub", "Sub Bass")]),
        "synth lead" => pick(
            "Lead",
            &[
                ("classic mono", "Solo Lead"),
                ("classic poly", "Poly Lead"),
                ("sync", "Synced Lead"),
                ("soft", "Soft Lead"),
            ],
        ),
        "synth pad" => pick("Pad", &[("basic", "Classic Synth Pad")]),
        "synth misc" => {
            if has("sequence") {
                Some((
                    "Sequence",
                    Some(if has("melodic") {
                        "Melodic Sequence"
                    } else {
                        "Rhythmic Sequence"
                    }),
                ))
            } else if has("sweep") || has("fx") {
                Some((
                    "Sound Effects",
                    Some(if has("sweep") {
                        "Sweeps"
                    } else {
                        "Creative SFX"
                    }),
                ))
            } else {
                pick(
                    "Keys",
                    &[
                        ("percussive", "Percussive Keys"),
                        ("classic", "Classic Synth Keys"),
                    ],
                )
            }
        }
        "piano / keys" => {
            if has("grand") {
                Some(("Piano", Some("Grand Piano")))
            } else if has("upright") {
                Some(("Piano", Some("Acoustic Upright")))
            } else if has("electric") {
                Some(("Electric Piano", Some("Classic EP")))
            } else if has("clavinet") {
                Some(("Electric Piano", Some("Clavinet")))
            } else if has("digital") {
                Some(("Electric Piano", Some("Digital Piano")))
            } else {
                Some(("Keys", None))
            }
        }
        "organ" => pick(
            "Organ",
            &[
                ("electric", "Tonewheel Organ"),
                ("pipe", "Pipe Organ"),
                ("synth", "Synth Organ"),
            ],
        ),
        "bowed strings" => Some((
            "Strings",
            Some(if has("ensemble") {
                "String Ensemble"
            } else {
                "Bowed Strings"
            }),
        )),
        "plucked strings" => Some(("Strings", Some("Plucked Strings"))),
        "guitar" => Some(("Strings", Some("Guitar"))),
        "brass" => Some((
            "Brass & Winds",
            Some(if has("synth") {
                "Brass Synth"
            } else {
                "Brass Acoustic"
            }),
        )),
        "flute" | "reed instruments" => Some((
            "Brass & Winds",
            Some(if has("synth") {
                "Winds Synth"
            } else {
                "Woodwind"
            }),
        )),
        "drums" => pick(
            "Drums",
            &[
                ("kick", "Kick"),
                ("snare", "Snare"),
                ("clap", "Clap"),
                ("tom", "Tom"),
                ("hi-hat", "High Hat"),
                ("cymbal", "Cymbal"),
                ("kit", "Drum Kit"),
                ("pattern", "Drum Loop"),
                ("loop", "Drum Loop"),
            ],
        ),
        "percussion" => Some((
            "Drums",
            Some(if has("cowbell") {
                "Cowbell"
            } else if has("loop") {
                "Drum Loop"
            } else {
                "Percussion"
            }),
        )),
        "mallet instruments" => Some((
            "Keys",
            Some(if has("bell") || has("chime") {
                "Bells"
            } else {
                "Mallets"
            }),
        )),
        "vocal" => pick(
            "Vocal",
            &[
                ("synth choir", "Synth Choir"),
                ("choir", "Real Choir"),
                ("computer", "Vocoder"),
            ],
        ),
        "sound effects" => pick(
            "Sound Effects",
            &[
                ("nature", "Nature Sounds"),
                ("water", "Nature Sounds"),
                ("machine", "Machines"),
                ("noise", "Noise"),
                ("shot", "Hit"),
                ("big", "Hit"),
            ],
        ),
        "soundscapes" => Some(("Sound Effects", Some("Ambient SFX"))),
        _ => None,
    }
}

/// Characters that only repeat what kind of sound it is: its type says so.
const TYPE_WORDS: [&str; 12] = [
    "bass",
    "drums",
    "guitar",
    "keys",
    "lead",
    "pads",
    "piano",
    "plucks",
    "strings",
    "synth",
    "vocal",
    "synthetic",
];

/// A character a preset file gives, kept as a style or a character as
/// `crate::presets` names them, else as written.
fn character(out: &mut Found, m: &str) {
    let p = plain(m);
    if p.is_empty() || TYPE_WORDS.contains(&p.as_str()) {
        return;
    }
    let renamed = match p.as_str() {
        "sequence / loop" | "sequenced / looped" => "sequence / loop",
        "glide / pitch mod" => "glide",
        "stabs & hits" => "stab",
        "long release" => "long",
        other => other,
    };
    let find = |list: &[&'static str]| list.iter().find(|x| plain(x) == renamed).copied();
    let (list, value) = if let Some(s) = find(&crate::presets::STYLES) {
        (&mut out.styles, s.to_string())
    } else if let Some(c) = find(&crate::presets::CHARACTERS) {
        (&mut out.characters, c.to_string())
    } else {
        (&mut out.characters, m.trim().to_string())
    };
    if !list.contains(&value) {
        list.push(value);
    }
}

/// An Audio Unit id ("aumu:LLZ4:AAS ") in parts.
fn au_parts(id: &str) -> Option<(&str, &str, &str)> {
    let mut p = id.splitn(3, ':');
    Some((p.next()?, p.next()?, p.next()?))
}

fn fourcc(s: &str) -> Option<u32> {
    let b: [u8; 4] = s.as_bytes().try_into().ok()?;
    Some(u32::from_be_bytes(b))
}

/// A VST3 class id as the plugin host writes it (32 hex digits), from the
/// four numbers a preset file gives, in either byte order a plugin can
/// have used.
fn vst3_ids(uid: [u32; 4]) -> [String; 2] {
    let plain: String = uid.iter().map(|u| format!("{u:08X}")).collect();
    let b = |u: u32| u.to_be_bytes();
    let (a, c) = (b(uid[0]), b(uid[1]));
    let com: String = [a[3], a[2], a[1], a[0], c[1], c[0], c[3], c[2]]
        .iter()
        .map(|x| format!("{x:02X}"))
        .chain(uid[2..].iter().map(|u| format!("{u:08X}")))
        .collect();
    [plain, com]
}

/// Whether `f` is for the plugin with `key`, named `name` (as it names
/// itself): by its VST3 class id, its Audio Unit sub-type, else by name.
pub fn is_for(f: &Found, key: &str, name: &str) -> bool {
    if let (Some(uid), Some(rest)) = (f.vst3_uid, key.strip_prefix("vst3:")) {
        let id = rest.rsplit_once('#').map_or("", |(_, id)| id);
        if vst3_ids(uid).iter().any(|x| x.eq_ignore_ascii_case(id)) {
            return true;
        }
    }
    if let Some((_, sub, _)) = key.strip_prefix("au:").and_then(au_parts) {
        if f.magic != 0 && fourcc(sub) == Some(f.magic) {
            return true;
        }
    }
    let name = plain(name);
    !name.is_empty() && (name == plain(&f.product) || name == plain(&f.plugin_name))
}

/// Whether the plugin with `key` is known to take `f`'s state.
pub fn loads(f: &Found, key: &str) -> bool {
    if key.starts_with("vst3:") {
        return f.vstpreset;
    }
    au_field(key).is_some()
}

/// The field of Audio Unit `key`'s state a preset's state goes in.
fn au_field(key: &str) -> Option<&'static str> {
    let (_, _, maker) = key.strip_prefix("au:").and_then(au_parts)?;
    AU_FIELDS.iter().find(|(m, _)| *m == maker).map(|(_, f)| *f)
}

/// Whether `bytes` are a preset file.
pub fn is_preset(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"NIKS"
}

/// The plugin's state a preset file holds, without its version.
fn state_chunk(bytes: &[u8]) -> Result<&[u8], String> {
    let mut at = 12usize;
    while at + 8 <= bytes.len() {
        let size = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]])
            as usize;
        let data = bytes
            .get(at + 8..at + 8 + size)
            .ok_or("the preset file is damaged")?;
        if &bytes[at..at + 4] == b"PCHK" {
            return data
                .get(4..)
                .ok_or_else(|| "the preset file is damaged".into());
        }
        at += 8 + size + (size & 1);
    }
    Err("the preset file holds no sound".into())
}

/// The sound preset file `bytes` makes for plugin `key`, as the plugin
/// host takes it: a VST3's from the `.vstpreset` inside; an Audio Unit's
/// as its class info, with the state in its field.
pub fn plugin_state(key: &str, bytes: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let state = state_chunk(bytes)?;
    if key.starts_with("vst3:") {
        return opendj_engine::plugins::plugin_presets::vst3_state(state);
    }
    let field = au_field(key).ok_or("this plugin can't load it")?;
    let id = key.strip_prefix("au:").unwrap_or_default();
    crate::arturia::au_class_info(id, field, state, name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MessagePack for a map of text to text or lists of text.
    fn pack(v: &Value) -> Vec<u8> {
        let mut out = Vec::new();
        fn put(v: &Value, out: &mut Vec<u8>) {
            match v {
                Value::String(s) => {
                    out.push(0xd9);
                    out.push(s.len() as u8);
                    out.extend(s.as_bytes());
                }
                Value::Number(n) => {
                    out.push(0xce);
                    out.extend((n.as_u64().unwrap() as u32).to_be_bytes());
                }
                Value::Array(a) => {
                    out.push(0x90 | a.len() as u8);
                    a.iter().for_each(|x| put(x, out));
                }
                Value::Object(m) => {
                    out.push(0x80 | m.len() as u8);
                    for (k, x) in m {
                        put(&Value::String(k.clone()), out);
                        put(x, out);
                    }
                }
                _ => out.push(0xc0),
            }
        }
        put(v, &mut out);
        out
    }

    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut data = 1u32.to_le_bytes().to_vec();
        data.extend(body);
        let mut out = id.to_vec();
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(&data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    }

    /// A preset file as the keyboard software's makers write one.
    fn file(nisi: Value, plid: Value, state: &[u8]) -> Vec<u8> {
        let mut body = b"NIKS".to_vec();
        body.extend(chunk(b"NISI", &pack(&nisi)));
        body.extend(chunk(b"NICA", &pack(&serde_json::json!({"ni8": []}))));
        body.extend(chunk(b"PLID", &pack(&plid)));
        body.extend(chunk(b"PCHK", state));
        let mut out = b"RIFF".to_vec();
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }

    fn temp(name: &str, bytes: &[u8]) -> PathBuf {
        let d = std::env::temp_dir().join(format!("opendj-nks-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn lady() -> Vec<u8> {
        file(
            serde_json::json!({
                "name": "Lady",
                "bankchain": ["Lounge Lizard EP-4", "Classic Tracks EPs"],
                "types": [["Piano/Keys", "Electric Piano"]],
                "modes": ["Physical Model", "Warm", "Long Release", "Keys"],
                "vendor": "Applied Acoustics Systems",
                "deviceType": "INST"
            }),
            serde_json::json!({"VST.magic": 0x4C4C5A34u32}),
            b"{\n\tindex = 1,\n}",
        )
    }

    #[test]
    fn reads_a_preset_file_and_its_tags() {
        let p = temp("lady.nksf", &lady());
        let f = read_file(&p).unwrap();
        assert_eq!(f.name, "Lady");
        assert_eq!(f.vendor, "Applied Acoustics Systems");
        assert_eq!(
            (f.product.as_str(), f.bank.as_str()),
            ("Lounge Lizard EP-4", "Classic Tracks EPs")
        );
        assert_eq!(f.types, ["Electric Piano"]);
        assert_eq!(f.subtype, "Classic EP");
        assert_eq!(f.styles, ["Warm"]);
        assert_eq!(f.characters, ["Physical Model", "Long"]);
        assert_eq!(f.magic, 0x4C4C5A34);
        assert!(!f.vstpreset);
    }

    #[test]
    fn finds_its_plugin_by_au_subtype_vst3_id_or_name() {
        let f = read_file(&temp("lady2.nksf", &lady())).unwrap();
        assert!(is_for(&f, "au:aumu:LLZ4:AAS ", "Some Other Name"));
        assert!(!is_for(&f, "au:aumu:MIN4:Artu", "Mini V4"));
        // DRC's id doesn't match its Audio Unit: its name does.
        let drc = Found {
            product: "DRC".into(),
            magic: 0x0044_5243,
            ..Found::default()
        };
        assert!(is_for(&drc, "au:aumu:0001:IMAG", "DRC"));
        let cozy = Found {
            vst3_uid: Some([2882400001, 2441280235, 1430929741, 1112359759]),
            ..Found::default()
        };
        assert!(is_for(
            &cozy,
            "vst3:/x/BM-COZY.vst3#ABCDEF019182FAEB554A414D424D434F",
            "Beatmaker"
        ));
    }

    #[test]
    fn lists_only_what_a_plugin_is_known_to_take() {
        let lady = read_file(&temp("lady3.nksf", &lady())).unwrap();
        assert!(loads(&lady, "au:aumu:LLZ4:AAS "));
        assert!(
            !loads(&lady, "vst3:/x/LL.vst3#00"),
            "its state isn't a .vstpreset"
        );
        let massive = Found::default();
        assert!(!loads(&massive, "au:aumu:Ni$H:-NI-"));
        let cozy = Found {
            vstpreset: true,
            ..Found::default()
        };
        assert!(loads(&cozy, "vst3:/x/BM-COZY.vst3#AB"));
    }

    #[test]
    fn an_au_gets_the_state_in_its_field() {
        let state = plugin_state("au:aumu:LLZ4:AAS ", &lady(), "Lady").unwrap();
        let v = plist::Value::from_reader(std::io::Cursor::new(state)).unwrap();
        let d = v.as_dictionary().unwrap();
        assert_eq!(
            d["AAS _lua_state"].as_data(),
            Some(&b"{\n\tindex = 1,\n}"[..])
        );
        assert_eq!(
            d["subtype"].as_signed_integer(),
            Some(i64::from(u32::from_be_bytes(*b"LLZ4")))
        );
        assert!(plugin_state("au:aumu:Ni$H:-NI-", &lady(), "Lady").is_err());
    }

    #[test]
    fn a_vst3_gets_the_vstpreset_inside() {
        let bytes = file(
            serde_json::json!({"name": "Assembler", "bankchain": ["BM-COZY"], "vendor": "UJAM"}),
            serde_json::json!({"VST.magic": 0}),
            b"VST3 not a whole preset",
        );
        assert!(read_file(&temp("cozy.nksf", &bytes)).unwrap().vstpreset);
        assert!(is_preset(&bytes));
        // The state chunk reaches the VST3 reader, which checks it.
        let err = plugin_state("vst3:/x/BM-COZY.vst3#AB", &bytes, "Assembler").unwrap_err();
        assert!(err.contains("damaged"), "{err}");
    }

    #[test]
    fn maps_types_and_sub_types() {
        assert_eq!(
            sound_type("Synth Lead", "Classic Poly"),
            Some(("Lead", Some("Poly Lead")))
        );
        assert_eq!(
            sound_type("Piano / Keys", "Grand Piano"),
            Some(("Piano", Some("Grand Piano")))
        );
        assert_eq!(
            sound_type("Drums", "Hi-Hat Closed"),
            Some(("Drums", Some("High Hat")))
        );
        assert_eq!(
            sound_type("Synth Misc", "Melodic Sequences"),
            Some(("Sequence", Some("Melodic Sequence")))
        );
        assert_eq!(sound_type("Reverb", "Hall"), None);
        for (t, s) in [
            sound_type("Bass", "Line"),
            sound_type("Soundscapes", ""),
            sound_type("Mallet Instruments", "Bell"),
        ]
        .into_iter()
        .flatten()
        {
            assert!(crate::presets::TYPES.contains(&t));
            if let Some(s) = s {
                assert!(crate::presets::subtypes().any(|x| x == s), "{s}");
            }
        }
    }

    #[test]
    fn a_damaged_file_is_skipped() {
        let mut bytes = lady();
        bytes.truncate(40);
        assert!(read_file(&temp("short.nksf", &bytes)).is_err());
        assert!(read_file(&temp("plain.nksf", b"RIFF....WAVE")).is_err());
    }
}

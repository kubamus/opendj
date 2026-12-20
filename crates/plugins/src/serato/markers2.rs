//! The `Serato Markers2` tag: a version (`01 01`), then base64 text of a
//! second version and a run of named entries, each a zero-terminated type,
//! a big-endian u32 length and its body:
//!
//! | Entry | Body |
//! |---|---|
//! | `CUE` | `00`, index, position (ms, u32), `00`, RGB, `00 00`, UTF-8 name, `00` |
//! | `LOOP` | `00`, index, start and end (ms, u32), `FF FF FF FF`, `00`, RGB, `00`, locked, UTF-8 name, `00` |
//! | `COLOR` | `00`, RGB (the track colour) |
//! | `BPMLOCK` | 1 byte, the grid lock |
//!
//! An entry that doesn't fit its layout, and any other type (`FLIP`, and
//! whatever newer Serato versions add), is skipped by its length rather
//! than failing the rest.

use opendj_engine::Hotcue;

use super::colours;
use super::LOOP_PADS_FROM;

/// Serato's 8 cue pads; it ignores entries past them.
const PADS: u8 = 8;

/// One hot cue in Serato.
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    /// From 0.
    pub index: u8,
    pub ms: u32,
    /// As stored: [`colours::hot_cue`] gives what Serato shows.
    pub rgb: u32,
    pub name: String,
}

/// One saved loop in Serato.
#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    /// From 0, apart from the cues' numbers.
    pub index: u8,
    pub start_ms: u32,
    pub end_ms: u32,
    pub rgb: u32,
    pub locked: bool,
    pub name: String,
}

/// What a `Serato Markers2` tag holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Markers2 {
    pub cues: Vec<Cue>,
    pub loops: Vec<Loop>,
    /// The track colour as Serato's library shows it.
    pub color: Option<u32>,
    pub bpm_lock: bool,
}

impl Markers2 {
    /// From the tag's payload as an ID3 GEOB frame holds it: `01 01` and
    /// the base64 text, with padding after it. Also takes the decoded
    /// entries (`01 01` and the first entry's type), as an Ogg file's
    /// comment holds them.
    pub fn parse(payload: &[u8]) -> Option<Markers2> {
        let rest = payload.strip_prefix(&[1, 1])?;
        // Decoded entries start with a type name and its zero, which
        // base64 text can't hold.
        let decoded = ["COLOR", "CUE", "LOOP", "BPMLOCK", "FLIP"]
            .iter()
            .any(|k| rest.starts_with(k.as_bytes()) && rest.get(k.len()) == Some(&0));
        let inner = if decoded {
            payload.to_vec()
        } else {
            super::base64(rest)?
        };
        Some(entries(inner.strip_prefix(&[1, 1])?))
    }

    /// Serato's cues on pads 1 to 8 and its loops on 9 to 16, leaving out
    /// the empty entries some Serato versions wrote (a black cue at 0, a
    /// loop with no length).
    pub fn hotcues(&self) -> Vec<Hotcue> {
        let mut out: Vec<Hotcue> = Vec::new();
        for c in &self.cues {
            if c.index >= PADS || (c.ms == 0 && c.rgb == 0) {
                continue;
            }
            out.push(Hotcue {
                number: usize::from(c.index),
                seconds: f64::from(c.ms) / 1000.0,
                name: c.name.clone(),
                end: None,
                color: colours::hot_cue(c.rgb),
            });
        }
        for l in &self.loops {
            if l.index >= PADS || l.end_ms <= l.start_ms {
                continue;
            }
            out.push(Hotcue {
                number: LOOP_PADS_FROM + usize::from(l.index),
                seconds: f64::from(l.start_ms) / 1000.0,
                name: l.name.clone(),
                end: Some(f64::from(l.end_ms) / 1000.0),
                color: colours::stored(l.rgb),
            });
        }
        out.sort_by_key(|c| c.number);
        out.dedup_by_key(|c| c.number);
        out
    }
}

/// The entries after the inner `01 01`.
fn entries(mut data: &[u8]) -> Markers2 {
    let mut out = Markers2::default();
    while let Some(end) = data.iter().position(|&b| b == 0) {
        let kind = &data[..end];
        if kind.is_empty() {
            break;
        }
        let Some(len) = data
            .get(end + 1..end + 5)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
        else {
            break;
        };
        let Some(body) = data.get(end + 5..end + 5 + len) else {
            break;
        };
        match kind {
            b"CUE" => out.cues.extend(cue(body)),
            b"LOOP" => out.loops.extend(saved_loop(body)),
            b"COLOR" => {
                if let [0, r, g, b] = *body {
                    out.color = colours::track(rgb(r, g, b));
                }
            }
            b"BPMLOCK" => out.bpm_lock = body.first().is_some_and(|&b| b != 0),
            _ => {}
        }
        data = &data[end + 5 + len..];
    }
    out
}

fn rgb(r: u8, g: u8, b: u8) -> u32 {
    u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The zero-terminated UTF-8 name that ends an entry.
fn name(b: &[u8]) -> Option<String> {
    let end = b.iter().position(|&c| c == 0)?;
    Some(String::from_utf8_lossy(&b[..end]).trim().to_string())
}

fn cue(b: &[u8]) -> Option<Cue> {
    if b.len() < 13 || b[0] != 0 || b[6] != 0 {
        return None;
    }
    Some(Cue {
        index: b[1],
        ms: u32_at(b, 2),
        rgb: rgb(b[7], b[8], b[9]),
        name: name(&b[12..])?,
    })
}

fn saved_loop(b: &[u8]) -> Option<Loop> {
    if b.len() < 21 || b[0] != 0 {
        return None;
    }
    Some(Loop {
        index: b[1],
        start_ms: u32_at(b, 2),
        end_ms: u32_at(b, 6),
        rgb: rgb(b[15], b[16], b[17]),
        locked: b[19] != 0,
        name: name(&b[20..])?,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A `Serato Markers2` payload as an ID3 GEOB frame holds it, from
    /// `entries` (type and body), written as Serato writes it: base64 in
    /// lines of 72 characters, the last character of a padded block cut
    /// off, and zeros up to 470 bytes.
    pub fn geob(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut inner = vec![1u8, 1];
        for (kind, body) in entries {
            inner.extend_from_slice(kind.as_bytes());
            inner.push(0);
            inner.extend_from_slice(&(body.len() as u32).to_be_bytes());
            inner.extend_from_slice(body);
        }
        inner.push(0);
        let mut out = vec![1u8, 1];
        for (i, block) in inner.chunks(54).enumerate() {
            if i > 0 {
                out.push(b'\n');
            }
            let mut text = encode(block);
            while text.ends_with('=') {
                text.pop();
            }
            if block.len() % 3 != 0 {
                text.pop();
            }
            out.extend_from_slice(text.as_bytes());
        }
        out.resize(out.len().max(470), 0);
        out
    }

    pub fn encode(b: &[u8]) -> String {
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        for c in b.chunks(3) {
            let n = c
                .iter()
                .enumerate()
                .fold(0u32, |n, (i, &v)| n | u32::from(v) << (16 - 8 * i));
            for i in 0..4 {
                if i <= c.len() {
                    s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
                } else {
                    s.push('=');
                }
            }
        }
        s
    }

    pub fn cue_body(index: u8, ms: u32, rgb: [u8; 3], name: &str) -> Vec<u8> {
        let mut b = vec![0, index];
        b.extend_from_slice(&ms.to_be_bytes());
        b.push(0);
        b.extend_from_slice(&rgb);
        b.extend_from_slice(&[0, 0]);
        b.extend_from_slice(name.as_bytes());
        b.push(0);
        b
    }

    pub fn loop_body(index: u8, start: u32, end: u32, locked: bool, name: &str) -> Vec<u8> {
        let mut b = vec![0, index];
        b.extend_from_slice(&start.to_be_bytes());
        b.extend_from_slice(&end.to_be_bytes());
        b.extend_from_slice(&[
            0xff,
            0xff,
            0xff,
            0xff,
            0,
            0x27,
            0xaa,
            0xe1,
            0,
            u8::from(locked),
        ]);
        b.extend_from_slice(name.as_bytes());
        b.push(0);
        b
    }

    #[test]
    fn reads_cues_loops_colour_and_lock() {
        let tag = geob(&[
            ("COLOR", vec![0, 0xff, 0x99, 0xff]),
            ("CUE", cue_body(0, 1234, [0xcc, 0, 0], "Drop")),
            ("CUE", cue_body(3, 60_000, [0, 0xcc, 0xcc], "")),
            ("LOOP", loop_body(0, 30_000, 37_500, true, "8 bars")),
            ("FLIP", vec![0, 1, 2, 3, 4, 5]),
            ("BPMLOCK", vec![1]),
        ]);
        let m = Markers2::parse(&tag).unwrap();
        assert_eq!(m.color, Some(0x993399));
        assert!(m.bpm_lock);
        assert_eq!(
            m.cues,
            [
                Cue {
                    index: 0,
                    ms: 1234,
                    rgb: 0xcc0000,
                    name: "Drop".into()
                },
                Cue {
                    index: 3,
                    ms: 60_000,
                    rgb: 0x00cccc,
                    name: String::new()
                },
            ]
        );
        assert_eq!(
            m.loops,
            [Loop {
                index: 0,
                start_ms: 30_000,
                end_ms: 37_500,
                rgb: 0x27aae1,
                locked: true,
                name: "8 bars".into()
            }]
        );
        assert_eq!(
            m.hotcues(),
            [
                Hotcue {
                    number: 0,
                    seconds: 1.234,
                    name: "Drop".into(),
                    end: None,
                    color: Some(0xc02626),
                },
                Hotcue {
                    number: 3,
                    seconds: 60.0,
                    name: String::new(),
                    end: None,
                    color: Some(0x1dbebd),
                },
                Hotcue {
                    number: 8,
                    seconds: 30.0,
                    name: "8 bars".into(),
                    end: Some(37.5),
                    color: Some(0x27aae1),
                },
            ]
        );
    }

    #[test]
    fn skips_what_serato_ignores() {
        let tag = geob(&[
            // Past Serato's 8 pads.
            ("CUE", cue_body(9, 5_000, [0xcc, 0, 0], "")),
            // A black cue at 0, which old Serato versions left behind.
            ("CUE", cue_body(1, 0, [0, 0, 0], "")),
            // A loop with no length.
            ("LOOP", loop_body(2, 4_000, 4_000, false, "")),
            // Too short to be a cue.
            ("CUE", vec![0, 1, 2]),
            ("CUE", cue_body(2, 0, [0xcc, 0x88, 0], "Start")),
        ]);
        let cues = Markers2::parse(&tag).unwrap().hotcues();
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].number, 2);
        assert_eq!(cues[0].name, "Start");
        assert_eq!(cues[0].color, Some(0xf8821a));
    }

    #[test]
    fn reads_decoded_entries_and_rejects_other_versions() {
        let mut inner = vec![1u8, 1];
        inner.extend_from_slice(b"BPMLOCK\0");
        inner.extend_from_slice(&1u32.to_be_bytes());
        inner.extend_from_slice(&[1, 0]);
        assert!(Markers2::parse(&inner).unwrap().bpm_lock);
        assert_eq!(Markers2::parse(&[2, 1, b'A', b'Q']), None);
        assert_eq!(Markers2::parse(&[]), None);
        // A tag Serato only made room for.
        let empty = geob(&[]);
        assert_eq!(Markers2::parse(&empty).unwrap(), Markers2::default());
    }
}

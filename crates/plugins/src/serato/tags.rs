//! Where each file format keeps Serato's tags, read with lofty:
//!
//! | Format | Where | Payload |
//! |---|---|---|
//! | MP3, AIFF, WAV | ID3v2 `GEOB` frames named `Serato Markers2`, `Serato BeatGrid`, `Serato Autotags` | as is |
//! | M4A | freeform atoms `----:com.serato.dj:markersv2`, `beatgrid`, `autgain` | base64 of a GEOB-like header (`application/octet-stream`, `00 00`, the name, `00`) and the payload |
//! | FLAC | Vorbis comments `SERATO_MARKERS_V2`, `SERATO_BEATGRID`, `SERATO_AUTOGAIN` | as M4A |
//! | Ogg Vorbis | Vorbis comments `SERATO_MARKERS2`, `SERATO_BEATGRID` | base64 of the payload, with or without the header |
//!
//! The payloads come out as an ID3 GEOB frame holds them, so one parser
//! reads each tag whatever the format.

use std::borrow::Cow;
use std::fs::File;
use std::path::Path;

use lofty::config::ParseOptions;
use lofty::file::{AudioFile, FileType};
use lofty::id3::v2::{Frame, FrameId, GeneralEncapsulatedObject, Id3v2Tag};
use lofty::mp4::{AtomData, AtomIdent, Ilst};
use lofty::ogg::tag::VorbisComments;

/// The Serato tags' payloads in one file, each as an ID3 GEOB frame holds
/// it; None for a tag the file doesn't have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Payloads {
    pub markers2: Option<Vec<u8>>,
    pub beatgrid: Option<Vec<u8>>,
    pub autotags: Option<Vec<u8>>,
}

impl Payloads {
    fn is_empty(&self) -> bool {
        self.markers2.is_none() && self.beatgrid.is_none() && self.autotags.is_none()
    }
}

/// The Serato payloads in the file at `path`. None when it can't be read
/// or has none.
pub fn read(path: &Path) -> Option<Payloads> {
    let options = ParseOptions::new().read_properties(false);
    let mut file = File::open(path).ok()?;
    let kind = lofty::probe::Probe::new(std::io::BufReader::new(&mut file))
        .guess_file_type()
        .ok()?
        .file_type()?;
    let mut file = File::open(path).ok()?;
    let payloads = match kind {
        FileType::Mpeg => from_id3(
            lofty::mpeg::MpegFile::read_from(&mut file, options)
                .ok()?
                .id3v2()?,
        ),
        FileType::Aiff => from_id3(
            lofty::iff::aiff::AiffFile::read_from(&mut file, options)
                .ok()?
                .id3v2()?,
        ),
        FileType::Wav => from_id3(
            lofty::iff::wav::WavFile::read_from(&mut file, options)
                .ok()?
                .id3v2()?,
        ),
        FileType::Mp4 => from_ilst(
            lofty::mp4::Mp4File::read_from(&mut file, options)
                .ok()?
                .ilst()?,
        ),
        FileType::Flac => from_vorbis(
            lofty::flac::FlacFile::read_from(&mut file, options)
                .ok()?
                .vorbis_comments()?,
            "SERATO_MARKERS_V2",
        ),
        FileType::Vorbis => from_vorbis(
            lofty::ogg::VorbisFile::read_from(&mut file, options)
                .ok()?
                .vorbis_comments(),
            "SERATO_MARKERS2",
        ),
        _ => return None,
    };
    (!payloads.is_empty()).then_some(payloads)
}

/// From an ID3v2 tag's GEOB frames.
pub fn from_id3(tag: &Id3v2Tag) -> Payloads {
    let geob = FrameId::Valid(Cow::Borrowed("GEOB"));
    let mut out = Payloads::default();
    for frame in tag {
        if frame.id() != &geob {
            continue;
        }
        let Frame::Binary(b) = frame else {
            continue;
        };
        let Ok(obj) = GeneralEncapsulatedObject::parse(&b.data, frame.flags()) else {
            continue;
        };
        let slot = match obj.descriptor.as_deref() {
            Some("Serato Markers2") => &mut out.markers2,
            Some("Serato BeatGrid") => &mut out.beatgrid,
            Some("Serato Autotags") => &mut out.autotags,
            _ => continue,
        };
        *slot = Some(obj.data);
    }
    out
}

/// From an M4A's freeform atoms.
pub fn from_ilst(ilst: &Ilst) -> Payloads {
    let text = |name: &'static str| -> Option<Vec<u8>> {
        let ident = AtomIdent::Freeform {
            mean: Cow::Borrowed("com.serato.dj"),
            name: Cow::Borrowed(name),
        };
        ilst.get(&ident)?.data().find_map(|d| match d {
            AtomData::UTF8(s) | AtomData::UTF16(s) => Some(s.as_bytes().to_vec()),
            AtomData::Unknown { data, .. } => Some(data.clone()),
            _ => None,
        })
    };
    Payloads {
        markers2: text("markersv2").and_then(|t| unwrap_text(&t)),
        beatgrid: text("beatgrid").and_then(|t| unwrap_text(&t)),
        autotags: text("autgain").and_then(|t| unwrap_text(&t)),
    }
}

/// From FLAC or Ogg Vorbis comments, `markers2` naming the one that holds
/// the markers.
pub fn from_vorbis(comments: &VorbisComments, markers2: &str) -> Payloads {
    let get = |key: &str| comments.get(key).and_then(|t| unwrap_text(t.as_bytes()));
    Payloads {
        markers2: get(markers2),
        beatgrid: get("SERATO_BEATGRID"),
        autotags: get("SERATO_AUTOGAIN"),
    }
}

/// A payload from the base64 text M4A and Vorbis comments hold, without
/// the GEOB-like header in front of it when there is one.
pub fn unwrap_text(text: &[u8]) -> Option<Vec<u8>> {
    let raw = super::base64(text)?;
    const MIME: &[u8] = b"application/octet-stream\0";
    let Some(rest) = raw.strip_prefix(MIME) else {
        return Some(raw);
    };
    // A file name (empty) and the tag's name, each zero-terminated.
    let mut zeros = rest
        .iter()
        .enumerate()
        .filter(|(_, &b)| b == 0)
        .map(|(i, _)| i);
    let _file_name = zeros.next()?;
    let name_end = zeros.next()?;
    Some(rest[name_end + 1..].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serato::markers2::tests::{cue_body, encode, geob};
    use crate::serato::SeratoTags;

    fn wrapped(name: &str, payload: &[u8]) -> String {
        let mut b = b"application/octet-stream\0\0".to_vec();
        b.extend_from_slice(name.as_bytes());
        b.push(0);
        b.extend_from_slice(payload);
        encode(&b)
    }

    #[test]
    fn unwraps_m4a_and_flac_text() {
        let grid = crate::serato::beatgrid::tests::tag(&[], (0.5, 128.0));
        let text = wrapped("Serato BeatGrid", &grid);
        assert_eq!(unwrap_text(text.as_bytes()).unwrap(), grid);
        // With line breaks, as Serato writes long ones.
        let broken: String = text
            .as_bytes()
            .chunks(72)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(unwrap_text(broken.as_bytes()).unwrap(), grid);
        // Ogg's markers: base64 of the decoded entries alone.
        let ogg = encode(b"\x01\x01BPMLOCK\0\0\0\0\x01\x01\0");
        assert_eq!(
            unwrap_text(ogg.as_bytes()).unwrap()[..9],
            *b"\x01\x01BPMLOCK"
        );
    }

    #[test]
    fn reads_the_tags_of_each_format() {
        let markers = geob(&[("CUE", cue_body(1, 2_000, [0xcc, 0xcc, 0], "Vocal"))]);
        let grid = crate::serato::beatgrid::tests::tag(&[], (0.5, 128.0));

        // MP3, AIFF and WAV: GEOB frames.
        let mut id3 = Id3v2Tag::new();
        for (name, data) in [("Serato Markers2", &markers), ("Serato BeatGrid", &grid)] {
            let obj = GeneralEncapsulatedObject::new(
                lofty::TextEncoding::Latin1,
                Some("application/octet-stream".into()),
                None,
                Some(name.into()),
                data.clone(),
            );
            id3.insert(Frame::Binary(lofty::id3::v2::BinaryFrame::new(
                FrameId::Valid(Cow::Borrowed("GEOB")),
                obj.as_bytes(lofty::config::WriteOptions::default())
                    .unwrap(),
            )));
        }
        let from_id3 = from_id3(&id3);
        assert_eq!(from_id3.markers2.as_ref(), Some(&markers));
        assert_eq!(from_id3.beatgrid.as_ref(), Some(&grid));

        // M4A: freeform atoms.
        let mut ilst = Ilst::default();
        for (name, tag, data) in [
            ("markersv2", "Serato Markers2", &markers),
            ("beatgrid", "Serato BeatGrid", &grid),
        ] {
            ilst.insert(lofty::mp4::Atom::new(
                AtomIdent::Freeform {
                    mean: "com.serato.dj".into(),
                    name: name.into(),
                },
                AtomData::UTF8(wrapped(tag, data)),
            ));
        }
        assert_eq!(from_ilst(&ilst), from_id3);

        // FLAC: Vorbis comments.
        let mut vc = VorbisComments::default();
        vc.push(
            "SERATO_MARKERS_V2".into(),
            wrapped("Serato Markers2", &markers),
        );
        vc.push("SERATO_BEATGRID".into(), wrapped("Serato BeatGrid", &grid));
        assert_eq!(from_vorbis(&vc, "SERATO_MARKERS_V2"), from_id3);

        let tags = SeratoTags::from_payloads(&from_id3);
        assert_eq!(tags.hotcues.len(), 1);
        assert_eq!(tags.hotcues[0].number, 1);
        assert_eq!(tags.hotcues[0].seconds, 2.0);
        assert_eq!(tags.hotcues[0].color, Some(0xfac313));
        assert_eq!(tags.grid.unwrap().markers()[0].bpm, 128.0);
    }
}

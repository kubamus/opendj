//! Reading and writing the tags the track info panel edits, the front
//! cover, and what the file itself is (format, bitrate, sample rate).
//!
//! Tags are written through lofty into the file's main tag (ID3v2 for MP3,
//! Vorbis comments for FLAC and Ogg, iTunes atoms for M4A), creating one if
//! the file has none. The rating goes in as a popularimeter, MusicBee's
//! scale, which rekordbox, VirtualDJ and Mixxx read too.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use lofty::config::WriteOptions;
use lofty::file::TaggedFile;
use lofty::picture::{Picture, PictureType};
use lofty::prelude::*;
use lofty::tag::items::popularimeter::{Popularimeter, StarRating};
use lofty::tag::Tag;

/// The tags the info panel shows and edits.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TagFields {
    pub title: String,
    pub artist: String,
    /// The remixer or mix name, e.g. "Club Mix".
    pub remix: String,
    pub album: String,
    /// A year, or a full date as the file has it.
    pub year: String,
    pub genre: String,
    /// 0 for none.
    pub track_number: u32,
    pub grouping: String,
    /// 0 for none.
    pub bpm: f64,
    pub key: String,
    /// Stars, 0 for none.
    pub rating: u8,
    pub comment: String,
    /// Fields the Info tab shows folded under More: None leaves what the
    /// file has alone, so a change elsewhere never takes them out.
    pub label: Option<String>,
    pub composer: Option<String>,
    pub isrc: Option<String>,
    /// 0 for none.
    pub disc_number: Option<u32>,
}

/// What the file is, for the info panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileInfo {
    /// The container or codec, e.g. "MP3", "FLAC".
    pub format: String,
    /// Kilobits per second of audio, when known.
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    /// Bytes on disk.
    pub size: u64,
}

fn text(tag: &Tag, key: ItemKey) -> String {
    tag.get_string(key).unwrap_or_default().trim().to_string()
}

/// The first number in "3/12" or "03".
fn leading_number(s: &str) -> u32 {
    s.trim()
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// Reads the tags the info panel edits from `tag`.
pub fn fields_of(tag: &Tag) -> TagFields {
    let bpm = tag
        .get_string(ItemKey::Bpm)
        .or_else(|| tag.get_string(ItemKey::IntegerBpm))
        .and_then(|b| b.trim().replace(',', ".").parse::<f64>().ok())
        .filter(|b| (20.0..=400.0).contains(b))
        .unwrap_or(0.0);
    let year = [ItemKey::Year, ItemKey::RecordingDate, ItemKey::ReleaseDate]
        .into_iter()
        .map(|k| text(tag, k))
        .find(|y| !y.is_empty())
        .unwrap_or_default();
    let comment = [ItemKey::Comment, ItemKey::Description]
        .into_iter()
        .map(|k| text(tag, k))
        .find(|c| !c.is_empty())
        .unwrap_or_default();
    TagFields {
        title: text(tag, ItemKey::TrackTitle),
        artist: text(tag, ItemKey::TrackArtist),
        remix: text(tag, ItemKey::Remixer),
        album: text(tag, ItemKey::AlbumTitle),
        year,
        genre: text(tag, ItemKey::Genre),
        track_number: leading_number(&text(tag, ItemKey::TrackNumber)),
        grouping: text(tag, ItemKey::ContentGroup),
        bpm,
        key: text(tag, ItemKey::InitialKey),
        rating: tag.ratings().next().map_or(0, |r| r.rating as u8),
        comment,
        // ID3v2 keeps the label as the publisher (TPUB).
        label: Some(
            Some(text(tag, ItemKey::Label))
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| text(tag, ItemKey::Publisher)),
        ),
        composer: Some(text(tag, ItemKey::Composer)),
        isrc: Some(text(tag, ItemKey::Isrc)),
        disc_number: Some(leading_number(&text(tag, ItemKey::DiscNumber))),
    }
}

/// The tags of the file at `path`, or None when it can't be read.
pub fn read(path: &Path) -> Option<TagFields> {
    let file = lofty::read_from_path(path).ok()?;
    Some(
        file.primary_tag()
            .or_else(|| file.first_tag())
            .map(fields_of)
            .unwrap_or_default(),
    )
}

fn set(tag: &mut Tag, key: ItemKey, value: &str) {
    tag.remove_key(key);
    let value = value.trim();
    if !value.is_empty() {
        tag.insert_text(key, value.to_string());
    }
}

fn star(rating: u8) -> Option<StarRating> {
    Some(match rating {
        1 => StarRating::One,
        2 => StarRating::Two,
        3 => StarRating::Three,
        4 => StarRating::Four,
        5 => StarRating::Five,
        _ => return None,
    })
}

/// Opens `path` and hands `change` its main tag, made if it has none, then
/// saves the file.
fn edit(path: &Path, change: impl FnOnce(&mut Tag)) -> Result<(), String> {
    edit_if(path, |_| true, change).map(|_| ())
}

/// Like [`edit`], but leaves the file alone unless `wanted` of what was just
/// read from it. Returns whether it was saved.
fn edit_if(
    path: &Path,
    wanted: impl FnOnce(&TaggedFile) -> bool,
    change: impl FnOnce(&mut Tag),
) -> Result<bool, String> {
    let mut file = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    if !wanted(&file) {
        return Ok(false);
    }
    let tag_type = file.primary_tag_type();
    if file.tag(tag_type).is_none() {
        file.insert_tag(Tag::new(tag_type));
    }
    let tag = file.tag_mut(tag_type).ok_or("the file can't hold tags")?;
    change(tag);
    let cached = crate::cache::before_retag(path);
    let saved = file
        .save_to_path(path, WriteOptions::default())
        .map_err(|e| e.to_string());
    crate::cache::tags_rewritten(path, cached);
    saved.map(|()| true)
}

/// Writes `fields` into the file at `path`, replacing what its tags had
/// for each of them. Empty fields are taken out.
pub fn write(path: &Path, fields: &TagFields) -> Result<(), String> {
    edit(path, |tag| {
        set(tag, ItemKey::TrackTitle, &fields.title);
        set(tag, ItemKey::TrackArtist, &fields.artist);
        set(tag, ItemKey::Remixer, &fields.remix);
        set(tag, ItemKey::AlbumTitle, &fields.album);
        tag.remove_key(ItemKey::Year);
        set(tag, ItemKey::RecordingDate, &fields.year);
        set(tag, ItemKey::Genre, &fields.genre);
        let number = if fields.track_number > 0 {
            fields.track_number.to_string()
        } else {
            String::new()
        };
        set(tag, ItemKey::TrackNumber, &number);
        set(tag, ItemKey::ContentGroup, &fields.grouping);
        tag.remove_key(ItemKey::IntegerBpm);
        tag.remove_key(ItemKey::Bpm);
        if fields.bpm > 0.0 {
            // Whole tempos as integers, as most apps write them.
            let exact = if fields.bpm.fract() == 0.0 {
                format!("{}", fields.bpm as u32)
            } else {
                format!("{:.2}", fields.bpm)
            };
            let whole = format!("{}", fields.bpm.round() as u32);
            // ID3v2's TBPM is text, so it keeps the decimals; MP4's tmpo is
            // a whole number, with the exact tempo in a BPM atom beside it.
            if tag.tag_type() == lofty::tag::TagType::Id3v2 {
                tag.insert_text(ItemKey::IntegerBpm, exact);
            } else {
                tag.insert_text(ItemKey::IntegerBpm, whole);
                tag.insert_text(ItemKey::Bpm, exact);
            }
        }
        set(tag, ItemKey::InitialKey, &fields.key);
        tag.remove_key(ItemKey::Popularimeter);
        if let Some(stars) = star(fields.rating) {
            tag.insert_text(
                ItemKey::Popularimeter,
                Popularimeter::musicbee(stars, 0).to_string(),
            );
        }
        tag.remove_key(ItemKey::Description);
        set(tag, ItemKey::Comment, &fields.comment);
        if let Some(label) = &fields.label {
            tag.remove_key(ItemKey::Publisher);
            set(tag, ItemKey::Label, label);
            // A tag with no place for a label (ID3v2) keeps it as the
            // publisher.
            if tag.get_string(ItemKey::Label).is_none() {
                set(tag, ItemKey::Publisher, label);
            }
        }
        if let Some(composer) = &fields.composer {
            set(tag, ItemKey::Composer, composer);
        }
        if let Some(isrc) = &fields.isrc {
            set(tag, ItemKey::Isrc, isrc);
        }
        if let Some(disc) = fields.disc_number {
            let disc = if disc > 0 {
                disc.to_string()
            } else {
                String::new()
            };
            set(tag, ItemKey::DiscNumber, &disc);
        }
    })
}

/// The full-size picture embedded in the file's tags: the front cover if
/// there are several.
pub fn embedded_cover(path: &Path) -> Option<Vec<u8>> {
    let file = lofty::read_from_path(path).ok()?;
    let pictures: Vec<_> = file.tags().iter().flat_map(|t| t.pictures()).collect();
    pictures
        .iter()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or(pictures.first())
        .map(|p| p.data().to_vec())
}

/// Embeds `image` (JPEG or PNG data) as the file's front cover, replacing
/// the one it had.
pub fn write_cover(path: &Path, image: &[u8]) -> Result<(), String> {
    let mut picture = Picture::from_reader(&mut &image[..]).map_err(|e| e.to_string())?;
    picture.set_pic_type(PictureType::CoverFront);
    edit(path, |tag| {
        tag.remove_picture_type(PictureType::CoverFront);
        // A lone picture of another type was the cover too.
        if tag.picture_count() == 1 && tag.pictures()[0].pic_type() == PictureType::Other {
            tag.remove_picture(0);
        }
        tag.push_picture(picture);
    })
}

/// Whether the file at `path` seems to have a picture that lofty leaves out
/// without a word: WebP in an M4A, a damaged FLAC picture, those of APE tags.
/// Other files than FLAC are searched whole for what pictures are kept under.
pub fn hides_picture(path: &Path) -> std::io::Result<bool> {
    let mut file = std::io::BufReader::new(std::fs::File::open(path)?);
    if let Some(found) = flac_has_picture(&mut file)? {
        return Ok(found);
    }
    file.rewind()?;
    let mut held = Vec::new();
    loop {
        // The end of what was searched stays, for a name across the edge.
        held.drain(..held.len().saturating_sub(PICTURE_START - 1));
        if file.by_ref().take(1 << 20).read_to_end(&mut held)? == 0 {
            return Ok(false);
        }
        if held.windows(PICTURE_START).any(starts_picture) {
            return Ok(true);
        }
    }
}

/// How many bytes [`starts_picture`] looks at.
const PICTURE_START: usize = 23;

/// Whether a picture's entry in a tag starts at `b`. The short names are
/// looked at with what follows them, as sound is full of any four bytes.
fn starts_picture(b: &[u8]) -> bool {
    let named = |name: &[u8]| b[..name.len()].eq_ignore_ascii_case(name);
    match b[0] {
        // An ID3v2 frame: its size (under 16 MB), flags and text encoding.
        b'A' => b.starts_with(b"APIC") && b[4] == 0 && b[10] <= 3,
        // An MP4 atom, with the picture in a data atom.
        b'c' if b.starts_with(b"covr") => &b[8..12] == b"data",
        b'C' | b'c' => named(b"cover art (") || named(b"coverart="),
        b'M' | b'm' => named(b"metadata_block_picture="),
        _ => false,
    }
}

/// Whether the FLAC in `file` has a picture block, whatever is in it; `None`
/// if it isn't a FLAC.
fn flac_has_picture(file: &mut (impl Read + Seek)) -> std::io::Result<Option<bool>> {
    let mut head = [0; 10];
    if file.read_exact(&mut head).is_err() {
        return Ok(None);
    }
    // Some have an ID3v2 tag in front.
    let start = if head.starts_with(b"ID3") {
        10 + head[6..]
            .iter()
            .fold(0, |n, &b| n << 7 | u64::from(b & 0x7f))
    } else {
        0
    };
    file.seek(SeekFrom::Start(start))?;
    let mut head = [0; 4];
    if file.read_exact(&mut head).is_err() || &head != b"fLaC" {
        return Ok(None);
    }
    while file.read_exact(&mut head).is_ok() {
        let [kind, a, b, c] = head;
        if kind & 0x7f == 6 {
            return Ok(Some(true));
        }
        if kind & 0x80 != 0 {
            break;
        }
        file.seek_relative(i64::from(u32::from_be_bytes([0, a, b, c])))?;
    }
    Ok(Some(false))
}

/// Embeds `image` as the front cover of a file without any picture, for a
/// cover the DJ didn't pick. Returns false, with the file left alone, when it
/// has one: [`crate::cover::has_cover`] also says no of a file that couldn't
/// be read just then, and another app may have added one since. Pictures lofty
/// can't make out don't count here: see [`hides_picture`].
pub fn add_cover(path: &Path, image: &[u8]) -> Result<bool, String> {
    let mut picture = Picture::from_reader(&mut &image[..]).map_err(|e| e.to_string())?;
    picture.set_pic_type(PictureType::CoverFront);
    edit_if(
        path,
        |file| file.tags().iter().all(|t| t.picture_count() == 0),
        |tag| tag.push_picture(picture),
    )
}

/// The format, bitrate and size of the file at `path`.
pub fn file_info(path: &Path) -> FileInfo {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let format = path
        .extension()
        .map(|e| e.to_string_lossy().to_uppercase())
        .unwrap_or_default();
    let Ok(file) = lofty::read_from_path(path) else {
        return FileInfo {
            format,
            size,
            ..Default::default()
        };
    };
    let p = file.properties();
    FileInfo {
        format,
        bitrate: bitrate(p.audio_bitrate(), p.overall_bitrate()),
        sample_rate: p.sample_rate(),
        bit_depth: p.bit_depth(),
        channels: p.channels(),
        size,
    }
}

/// The audio bitrate in kbps, or the whole file's when the audio one is
/// off. A fragmented MP4 (as yt-dlp saves YouTube's M4A) has its audio in
/// many `mdat` boxes and lofty counts only the first, so its audio bitrate
/// comes out far too low ("5 kbps"); the file's size over its length is
/// then nearer the truth.
fn bitrate(audio: Option<u32>, overall: Option<u32>) -> Option<u32> {
    match (audio.filter(|&b| b > 0), overall.filter(|&b| b > 0)) {
        (Some(a), Some(o)) if a < o / 2 => Some(o),
        (a, o) => a.or(o),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitrate_falls_back_to_the_whole_file() {
        assert_eq!(bitrate(Some(320), Some(325)), Some(320));
        // A fragmented M4A: only the first fragment counted.
        assert_eq!(bitrate(Some(5), Some(129)), Some(129));
        assert_eq!(bitrate(None, Some(128)), Some(128));
        assert_eq!(bitrate(Some(0), None), None);
    }

    #[test]
    fn writes_and_reads_back_every_field() {
        let dir = std::env::temp_dir().join(format!("opendj-tags-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("song.wav");
        crate::decode::tests::write_wav(&path, 44_100, 2, &vec![0; 4_410]);
        let fields = TagFields {
            title: "Home".into(),
            artist: "Maribou State".into(),
            remix: "Club Mix".into(),
            album: "Portraits".into(),
            year: "2015".into(),
            genre: "Electronic".into(),
            track_number: 3,
            grouping: "11 YOGA".into(),
            bpm: 100.0,
            key: "10B".into(),
            rating: 4,
            comment: "warm-up".into(),
            label: Some("Ninja Tune".into()),
            composer: Some("Chris Davids".into()),
            isrc: Some("GBCFB1500123".into()),
            disc_number: Some(2),
        };
        write(&path, &fields).unwrap();
        assert_eq!(read(&path).unwrap(), fields);

        // Fields left as None stay as the file has them.
        write(
            &path,
            &TagFields {
                label: None,
                composer: None,
                isrc: None,
                disc_number: None,
                ..fields.clone()
            },
        )
        .unwrap();
        assert_eq!(read(&path).unwrap(), fields);

        // Clearing a field takes it out.
        let cleared = TagFields {
            remix: String::new(),
            rating: 0,
            ..fields
        };
        write(&path, &cleared).unwrap();
        assert_eq!(read(&path).unwrap(), cleared);

        let info = file_info(&path);
        assert_eq!(info.format, "WAV");
        assert_eq!(info.sample_rate, Some(44_100));
        assert_eq!(info.channels, Some(2));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn embeds_a_cover() {
        let dir = std::env::temp_dir().join(format!("opendj-tagcover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("song.wav");
        crate::decode::tests::write_wav(&path, 44_100, 2, &vec![0; 4_410]);
        assert!(embedded_cover(&path).is_none());
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 150, 255, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        write_cover(&path, &png).unwrap();
        assert_eq!(embedded_cover(&path).unwrap(), png);
        // Saving again replaces it rather than adding another.
        write_cover(&path, &png).unwrap();
        let file = lofty::read_from_path(&path).unwrap();
        let count: usize = file.tags().iter().map(|t| t.pictures().len()).sum();
        assert_eq!(count, 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_cover_not_picked_never_replaces_one() {
        let dir = std::env::temp_dir().join(format!("opendj-addcover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("song.wav");
        crate::decode::tests::write_wav(&path, 44_100, 2, &vec![0; 4_410]);
        let png = |shade| {
            let mut png = std::io::Cursor::new(Vec::new());
            image::RgbaImage::from_pixel(8, 8, image::Rgba([shade, 0, 0, 255]))
                .write_to(&mut png, image::ImageFormat::Png)
                .unwrap();
            png.into_inner()
        };
        let (own, found) = (png(10), png(200));
        assert_eq!(add_cover(&path, &own), Ok(true));
        assert_eq!(embedded_cover(&path).unwrap(), own);
        // It has one now: the file is left as it is.
        let before = std::fs::read(&path).unwrap();
        assert_eq!(add_cover(&path, &found), Ok(false));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        // A picture of another kind may be the cover too.
        edit(&path, |tag| {
            tag.remove_picture_type(PictureType::CoverFront);
            let mut other = Picture::from_reader(&mut &own[..]).unwrap();
            other.set_pic_type(PictureType::Other);
            tag.push_picture(other);
        })
        .unwrap();
        assert_eq!(add_cover(&path, &found), Ok(false));
        assert_eq!(embedded_cover(&path).unwrap(), own);
        // A file that can't be read is an error, not one without a cover.
        assert!(add_cover(&dir.join("gone.wav"), &found).is_err());
        // One the DJ picked still replaces it.
        write_cover(&path, &found).unwrap();
        assert_eq!(embedded_cover(&path).unwrap(), found);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn finds_covers_lofty_leaves_out() {
        let dir = std::env::temp_dir().join(format!("opendj-oddcover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A FLAC whose picture block is damaged.
        let mut flac = b"fLaC\0\0\0\x22".to_vec();
        flac.extend([0x10, 0, 0x10, 0, 0, 0, 0, 0, 0, 0]);
        flac.extend([0x0a, 0xc4, 0x42, 0xf0, 0, 0, 0, 0]);
        flac.extend([0; 16]);
        flac.extend([0x86, 0, 0, 8, 0, 0, 0, 3, 0xff, 0xff, 0xff, 0xff]);
        // An MP3 with its cover in an APE tag, and one with only a gain there.
        let mp3 = |key: &str| {
            let mut out = Vec::new();
            for _ in 0..8 {
                out.extend([0xff, 0xfb, 0x90, 0x64]);
                out.extend([0; 413]);
            }
            let mut item = 4u32.to_le_bytes().to_vec();
            item.extend(0u32.to_le_bytes());
            item.extend(key.as_bytes());
            item.extend(b"\0abcd");
            let mark = |flags: u32| {
                let mut m = b"APETAGEX".to_vec();
                for v in [2000, item.len() as u32 + 32, 1, flags, 0, 0] {
                    m.extend(v.to_le_bytes());
                }
                m
            };
            out.extend(mark(0xa000_0000));
            out.extend(&item);
            out.extend(mark(0x8000_0000));
            out
        };
        // The name across the edge of what is read at a time.
        let mut far = vec![0; (1 << 20) - 5];
        far.extend(b"METADATA_BLOCK_PICTURE=AAAA");
        // The same FLAC behind an ID3v2 tag, 200 bytes long.
        let mut behind = b"ID3\x04\0\0\0\0\x01\x48".to_vec();
        behind.extend([0; 200]);
        behind.extend(&flac);
        let path = dir.join("song");
        let hides = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            assert!(embedded_cover(&path).is_none());
            hides_picture(&path).unwrap()
        };
        let atom = |inside: &[u8]| [b"\0\0\0\x20covr", inside, &[0; 20]].concat();
        let frame = |rest: &[u8]| [b"APIC", rest, &[0; 20]].concat();
        assert!(hides(&flac));
        assert!(hides(&behind));
        assert!(hides(&mp3("Cover Art (Front)")));
        assert!(hides(&far));
        assert!(hides(&atom(b"\0\0\0\x18data")));
        assert!(hides(&frame(&[0, 0, 9, 9, 0, 0, 3])));
        // Those without: another block or tag, an atom with nothing in it,
        // and sound that has the same four bytes.
        flac[42] = 0x81;
        assert!(!hides(&flac));
        assert!(!hides(&mp3("REPLAYGAIN_TRACK_GAIN")));
        assert!(!hides(&atom(&[])));
        assert!(!hides(&frame(&[0x52, 0x1c, 9, 9, 0, 0, 3])));
        assert!(!hides(b"") && !hides(b"APIC"));
        assert!(hides_picture(&dir.join("gone")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_track_numbers() {
        assert_eq!(leading_number("3/12"), 3);
        assert_eq!(leading_number("07"), 7);
        assert_eq!(leading_number(""), 0);
    }
}

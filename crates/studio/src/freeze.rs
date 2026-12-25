//! Freeze and unfreeze from the Arrangement's track headers: the track is
//! rendered on its own (with its plug-ins in the render's own helpers) to
//! a WAV file, then played from that file in its place so its plug-ins
//! stop; unfreezing puts the track back as it was. One at a time.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use opendj_studio_engine::arrangement::Timeline;
use opendj_studio_engine::clip::Track;
use opendj_studio_engine::{als, freeze};

use crate::export;

/// The track being frozen now, by name (the status line follows it).
static FREEZING: Mutex<Option<String>> = Mutex::new(None);

/// A freeze or unfreeze that finished, for the window to swap in.
pub struct Done {
    pub track: usize,
    /// The track's name when it started, to check it is still there.
    pub name: String,
    /// It was frozen: this unfreezes it.
    pub was_frozen: bool,
    pub result: Result<Track, String>,
}

static FINISHED: Mutex<Vec<Done>> = Mutex::new(Vec::new());

/// Leaves `done` for the window's thread (see [`finished`]).
pub fn finish(done: Done) {
    if let Ok(mut f) = FINISHED.lock() {
        f.push(done);
    }
}

/// What finished since last asked.
pub fn finished() -> Vec<Done> {
    FINISHED
        .lock()
        .map(|mut f| std::mem::take(&mut *f))
        .unwrap_or_default()
}

/// Whether a track is being frozen now.
pub fn busy() -> bool {
    FREEZING.lock().is_ok_and(|f| f.is_some())
}

/// The name of the track being frozen, if one is.
pub fn freezing() -> Option<String> {
    FREEZING.lock().ok().and_then(|f| f.clone())
}

/// Where renders go: a "Frozen" folder beside the set file, or openDJ
/// Studio's own when the set isn't saved yet.
pub fn folder(set_path: Option<&Path>) -> PathBuf {
    match set_path.and_then(Path::parent) {
        Some(dir) => dir.join("Frozen"),
        None => opendj_engine::paths::home_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("Music")
            .join("openDJ")
            .join("Studio")
            .join("Frozen"),
    }
}

/// A file name for `track`'s render that isn't taken yet.
fn file_for(folder: &Path, track: &str) -> PathBuf {
    let safe: String = track
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let safe = safe.trim();
    let safe = if safe.is_empty() { "Track" } else { safe };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    folder.join(format!("{safe} {stamp}.wav"))
}

/// Renders `track` (with its plug-ins' sounds as they are now) and returns
/// the frozen track, its render loaded. `progress` gets 0..1.
pub fn render(
    track: Track,
    timeline: &Timeline,
    tempo: f64,
    folder: &Path,
    progress: &dyn Fn(f64),
) -> Result<Track, String> {
    if !freeze::can_freeze(&track) {
        return Err("nothing on its Arrangement to freeze".into());
    }
    let solo = freeze::to_render(&track);
    let end = export::song_end(std::slice::from_ref(&solo));
    if end <= 0.0 {
        return Err("nothing on its Arrangement to freeze".into());
    }
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let path = file_for(folder, &track.name);
    let job = export::Job {
        tracks: vec![solo],
        // No locators: a freeze writes no chapters beside its render.
        timeline: Timeline {
            locators: Vec::new(),
            ..timeline.clone()
        },
        tempo,
        main_volume: opendj_studio_engine::control::UNITY,
        loudness: None,
    };
    export::render(job, &path, progress)?;
    let bpm = timeline.tempo_at(end).unwrap_or(tempo).max(1.0);
    let beats = end + export::TAIL_SECONDS * bpm / 60.0;
    let mut frozen = freeze::frozen(track, path, beats, timeline, tempo);
    let missing = als::decode_audio(std::slice::from_mut(&mut frozen));
    if let Some(m) = missing.first() {
        return Err(format!("can't read the render {m}"));
    }
    Ok(frozen)
}

/// Starts freezing `track` on its own thread; `done` gets the frozen track
/// or why not. Refused (false) while another track is freezing.
pub fn start(
    track: Track,
    timeline: Timeline,
    tempo: f64,
    folder: PathBuf,
    done: impl FnOnce(Result<Track, String>) + Send + 'static,
) -> bool {
    {
        let Ok(mut f) = FREEZING.lock() else {
            return false;
        };
        if f.is_some() {
            return false;
        }
        *f = Some(track.name.clone());
    }
    std::thread::spawn(move || {
        let name = track.name.clone();
        let result = render(track, &timeline, tempo, &folder, &|f| {
            export::say(format!("Freezing {name}: {:.0}%", f * 100.0));
        });
        export::say(String::new());
        if let Ok(mut f) = FREEZING.lock() {
            *f = None;
        }
        done(result);
    });
    true
}

/// The track as it was before freezing, its samples, kits and recordings
/// loaded again (they aren't when the set was opened frozen). Slow: off
/// the window's thread.
pub fn thaw(track: &Track, rate: f64) -> Option<Track> {
    let mut t = freeze::thaw(track)?;
    let one = std::slice::from_mut(&mut t);
    let needs_audio = one.iter().any(|t| {
        t.arrangement
            .iter()
            .map(|p| &p.clip)
            .chain(t.slots.iter().flatten())
            .any(|c| {
                c.audio
                    .as_ref()
                    .is_some_and(|a| a.data.is_none() && a.stream.is_none())
            })
    });
    if needs_audio {
        als::decode_audio(one);
    }
    als::load_kits(one, rate);
    als::load_irs(one, rate);
    als::load_simplers(one, rate);
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_synth_track_freezes_to_its_sound_and_back() {
        use opendj_studio_engine::arrangement::Placed;
        use opendj_studio_engine::clip::{Clip, Note, Sound};
        let dir = std::env::temp_dir().join(format!("studio-freeze-{}", std::process::id()));
        let mut t = Track::new("Lead", Sound::Lead, vec![None; 8]);
        t.volume = Some(0.3);
        t.arrangement = vec![Placed::new(
            0.0,
            4.0,
            Clip::new("Riff", 4.0, vec![Note::new(0.0, 2.0, 60, 1.0)]),
        )];
        let f = render(t.clone(), &Timeline::default(), 120.0, &dir, &|_| {}).expect("freezes");
        assert_eq!(f.sound, Sound::Audio);
        let p = &f.arrangement[0];
        // The clip plus the tail, at 120 BPM.
        assert!((p.length - (4.0 + export::TAIL_SECONDS * 2.0)).abs() < 1e-6);
        let a = p.clip.audio.as_ref().expect("audio");
        assert!(a.data.is_some(), "the render is loaded");
        let wav = std::fs::read(&a.path).expect("the render");
        // Something sounds in the first second (at unity, not the fader's 0.3).
        let loud = wav[44..44 + 48_000 * 6]
            .chunks(3)
            .map(|b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(loud > 100_000, "the synth plays ({loud})");
        assert_eq!(f.volume, Some(0.3));
        let back = thaw(&f, 48_000.0).expect("thaws");
        assert_eq!(back.sound, Sound::Lead);
        assert_eq!(back.arrangement[0].clip.notes.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn renders_go_beside_the_set() {
        let f = folder(Some(Path::new("/sets/My set.odset")));
        assert_eq!(f, Path::new("/sets/Frozen"));
        let name = file_for(&f, "Keys: Lead/1");
        let n = name.file_name().unwrap().to_string_lossy().to_string();
        assert!(n.starts_with("Keys_ Lead_1 "), "{n}");
        assert!(n.ends_with(".wav"));
    }
}

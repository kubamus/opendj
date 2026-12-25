//! Freezing a track: its Arrangement rendered with its devices and
//! plug-ins to a file, then played in its place so the plug-ins can stop.
//! The frozen track keeps the original inside it ([`Track::frozen`]) and
//! [`thaw`] brings it back. The render itself is the app's (it runs the
//! track's plug-ins in their own helpers); this is what goes in and what
//! comes out.

use std::path::PathBuf;

use crate::arrangement::{Lane, Placed, Target, Timeline};
use crate::clip::{AudioClip, Clip, Io, Sound, Track};
use crate::control::UNITY;

/// Whether `t`'s lanes stay live on the frozen track rather than going
/// into the render: the mixer's.
fn stays_live(l: &Lane) -> bool {
    matches!(l.target, Target::Volume | Target::Pan)
}

/// What to render: `track` on its own, at unity and centred, no sends,
/// with only the lanes that go into the render. Volume, pan, sends and
/// mute stay live on the frozen track.
pub fn to_render(track: &Track) -> Track {
    let mut t = track.clone();
    t.frozen = None;
    t.volume = Some(UNITY);
    t.pan = 0.5;
    t.sends = [0.0; 2];
    t.muted = false;
    t.solo = false;
    t.automation.retain(|l| !stays_live(l));
    t
}

/// Whether `track` has anything to freeze: Arrangement clips, and devices
/// or a sound making them.
pub fn can_freeze(track: &Track) -> bool {
    track.frozen.is_none() && !track.arrangement.is_empty()
}

/// The frozen track: `original` as it was, playing `file` (rendered from
/// beat 0 for `beats` beats) as one audio clip warped to the song's tempo,
/// with its mixer and mixer lanes kept.
pub fn frozen(
    original: Track,
    file: PathBuf,
    beats: f64,
    timeline: &Timeline,
    tempo: f64,
) -> Track {
    let mut t = Track::new(
        &original.name,
        Sound::Audio,
        vec![None; original.slots.len()],
    );
    t.color = original.color;
    t.volume = original.volume;
    t.pan = original.pan;
    t.sends = original.sends;
    t.muted = original.muted;
    t.solo = original.solo;
    t.io = Io {
        audio_to: original.io.audio_to,
        ..Io::new(true)
    };
    // Nothing listens to the input: it plays its render.
    t.io.audio_in = None;
    t.automation = original
        .automation
        .iter()
        .filter(|l| stays_live(l))
        .cloned()
        .collect();
    let mut clip = Clip::new(&format!("{} (frozen)", original.name), beats, Vec::new());
    clip.audio = Some(AudioClip {
        path: file,
        data: None,
        stream: None,
        warp: warp_markers(beats, timeline, tempo),
        start: 0.0,
        gain: 1.0,
        vinyl: false,
        pitch: 0.0,
        begin: None,
        once: false,
    });
    t.arrangement = vec![Placed::new(0.0, beats, clip)];
    t.frozen = Some(Box::new(original));
    t
}

/// A warp marker every bar of the render, at the second the song reached
/// it as rendered, so the render stays in time if the tempo lane bends.
fn warp_markers(beats: f64, timeline: &Timeline, tempo: f64) -> Vec<(f64, f64)> {
    let mut w = Vec::new();
    let mut b = 0.0;
    while b < beats {
        w.push((b, timeline.seconds_at(b, tempo)));
        b += 4.0;
    }
    w.push((beats, timeline.seconds_at(beats, tempo)));
    if w.len() < 2 {
        w.push((1.0, timeline.seconds_at(1.0, tempo)));
    }
    w
}

/// The track as it was before freezing, with the mixer it has now: its
/// fader, pan, sends, mute, solo, name, colour, output and mixer lanes
/// as moved while it was frozen. None when `track` isn't frozen.
pub fn thaw(track: &Track) -> Option<Track> {
    let mut t = (**track.frozen.as_ref()?).clone();
    t.name = track.name.clone();
    t.color = track.color;
    t.volume = track.volume;
    t.pan = track.pan;
    t.sends = track.sends;
    t.muted = track.muted;
    t.solo = track.solo;
    t.io.audio_to = track.io.audio_to;
    t.automation.retain(|l| !stays_live(l));
    t.automation
        .extend(track.automation.iter().filter(|l| stays_live(l)).cloned());
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrangement::Point;
    use crate::clip::Note;

    fn synth() -> Track {
        let mut t = Track::new("Synth", Sound::Lead, vec![None; 8]);
        t.volume = Some(0.5);
        t.pan = 0.2;
        t.sends = [0.3, 0.0];
        t.arrangement = vec![Placed::new(
            0.0,
            8.0,
            Clip::new("Riff", 4.0, vec![Note::new(0.0, 1.0, 60, 1.0)]),
        )];
        t.automation = vec![
            Lane {
                target: Target::Volume,
                points: vec![Point::new(0.0, 0.5)],
            },
            Lane {
                target: Target::Param(2),
                points: vec![Point::new(0.0, 0.1), Point::new(8.0, 0.9)],
            },
        ];
        t
    }

    #[test]
    fn the_render_is_the_track_alone_at_unity() {
        let r = to_render(&synth());
        assert_eq!(r.volume, Some(UNITY));
        assert_eq!(r.pan, 0.5);
        assert_eq!(r.sends, [0.0; 2]);
        // The knob lane is rendered; the fader's stays live.
        assert_eq!(r.automation.len(), 1);
        assert_eq!(r.automation[0].target, Target::Param(2));
    }

    #[test]
    fn frozen_plays_the_render_and_thaws_back() {
        let original = synth();
        let timeline = Timeline::default();
        let mut f = frozen(
            original.clone(),
            "/tmp/synth.wav".into(),
            10.0,
            &timeline,
            120.0,
        );
        assert_eq!(f.sound, Sound::Audio);
        assert!(f.devices.is_empty());
        assert_eq!(f.arrangement.len(), 1);
        let a = f.arrangement[0].clip.audio.as_ref().expect("audio");
        // A bar every two seconds at 120 BPM, and the end.
        assert_eq!(a.warp.first(), Some(&(0.0, 0.0)));
        assert_eq!(a.warp.last(), Some(&(10.0, 5.0)));
        assert_eq!(f.automation.len(), 1);
        assert_eq!(f.automation[0].target, Target::Volume);
        // Moved while frozen: kept on thawing.
        f.volume = Some(0.7);
        f.name = "Lead".into();
        let t = thaw(&f).expect("frozen");
        assert_eq!(t.sound, Sound::Lead);
        assert_eq!(t.volume, Some(0.7));
        assert_eq!(t.name, "Lead");
        assert_eq!(t.arrangement.len(), 1);
        assert_eq!(t.arrangement[0].clip.notes.len(), 1);
        assert_eq!(t.automation.len(), 2);
        assert!(t.frozen.is_none());
        assert!(thaw(&t).is_none());
    }

    #[test]
    fn a_frozen_track_saves_and_opens_frozen() {
        let f = frozen(
            synth(),
            "/tmp/synth.wav".into(),
            8.0,
            &Timeline::default(),
            120.0,
        );
        let set = crate::set_file::SetFile::new(vec![f], 120.0);
        let text = serde_json::to_string(&set).expect("saves");
        let back = crate::set_file::from_str(&text).expect("opens");
        let t = &back.tracks[0];
        assert!(t.frozen.is_some());
        assert_eq!(thaw(t).map(|t| t.sound), Some(Sound::Lead));
    }
}

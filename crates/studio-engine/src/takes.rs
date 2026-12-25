//! Take lanes: other versions of a track's Arrangement kept under it (a
//! pass recorded again, or a rebuilt set's as-played version), and comping
//! from them. The track's own clips are the comp, what plays; picking a
//! stretch of a take puts that take's clips there in place of the comp's,
//! with short fades where the parts meet so the joins don't click.

use serde::{Deserialize, Serialize};

use crate::arrangement::Placed;

/// The fades at a join, in beats: about 30 ms at 120 BPM.
pub const JOIN_FADE: f64 = 1.0 / 16.0;

/// The most takes a track keeps; the oldest goes past it.
pub const MAX_TAKES: usize = 8;

/// One version of a track's Arrangement.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Take {
    pub name: String,
    /// Sorted by start, not overlapping.
    pub clips: Vec<Placed>,
}

impl Take {
    pub fn new(name: &str, mut clips: Vec<Placed>) -> Take {
        crate::arrangement::tidy(&mut clips);
        Take {
            name: name.into(),
            clips,
        }
    }

    /// Where its last clip ends, in beats.
    pub fn end(&self) -> f64 {
        self.clips.iter().map(Placed::end).fold(0.0, f64::max)
    }
}

/// The parts of `clips` between song beats `a` and `b`, cut at both.
pub fn cut(clips: &[Placed], a: f64, b: f64) -> Vec<Placed> {
    let mut out = Vec::new();
    for p in clips {
        if p.end() <= a + 1e-9 || p.start >= b - 1e-9 {
            continue;
        }
        let mut p = p.clone();
        if p.start < a {
            match p.split(a) {
                Some(after) => p = after,
                None => continue,
            }
        }
        if p.end() > b {
            let _ = p.split(b);
        }
        out.push(p);
    }
    out
}

/// Takes `a..b` out of `clips`, cutting the clips across its edges.
fn clear(clips: &mut Vec<Placed>, a: f64, b: f64) {
    let mut kept = Vec::with_capacity(clips.len() + 1);
    for mut p in clips.drain(..) {
        if p.end() <= a + 1e-9 || p.start >= b - 1e-9 {
            kept.push(p);
            continue;
        }
        // The part before `a`, and the part after `b`.
        let after_b = {
            let mut q = p.clone();
            if q.start < b && q.end() > b {
                q.split(b)
            } else {
                None
            }
        };
        if p.start < a {
            let _ = p.split(a);
            kept.push(p);
        }
        kept.extend(after_b);
    }
    *clips = kept;
}

/// Puts `take`'s clips from song beat `a` to `b` in place of what the comp
/// (`clips`) has there. Audio parts get short fades where they meet the
/// comp, so nothing clicks; notes need none.
pub fn pick(clips: &mut Vec<Placed>, take: &Take, a: f64, b: f64) {
    if b <= a + 1e-9 {
        return;
    }
    clear(clips, a, b);
    let mut parts = cut(&take.clips, a, b);
    for p in &mut parts {
        if p.clip.audio.is_none() {
            continue;
        }
        let fade_in = if (p.start - a).abs() < 1e-6 {
            JOIN_FADE
        } else {
            p.fade_in
        };
        let fade_out = if (p.end() - b).abs() < 1e-6 {
            JOIN_FADE
        } else {
            p.fade_out
        };
        p.set_fades(fade_in.max(p.fade_in), fade_out.max(p.fade_out));
    }
    // The comp's audio around the join fades too.
    for p in clips.iter_mut().filter(|p| p.clip.audio.is_some()) {
        if (p.end() - a).abs() < 1e-6 {
            let fi = p.fade_in;
            p.set_fades(fi, p.fade_out.max(JOIN_FADE));
        }
        if (p.start - b).abs() < 1e-6 {
            let fo = p.fade_out;
            p.set_fades(p.fade_in.max(JOIN_FADE), fo);
        }
    }
    clips.extend(parts);
    crate::arrangement::tidy(clips);
}

/// Keeps `take` on `takes`, the oldest going past [`MAX_TAKES`]. A take
/// with no clips isn't kept.
pub fn keep(takes: &mut Vec<Take>, take: Take) {
    if take.clips.is_empty() {
        return;
    }
    takes.push(take);
    while takes.len() > MAX_TAKES {
        takes.remove(0);
    }
}

/// The name for a track's next take.
pub fn next_name(takes: &[Take]) -> String {
    let n = (1..)
        .find(|n| !takes.iter().any(|t| t.name == format!("Take {n}")))
        .unwrap_or(1);
    format!("Take {n}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{AudioClip, Clip, Note};

    fn audio(start: f64, length: f64, name: &str) -> Placed {
        let mut c = Clip::new(name, length, Vec::new());
        c.audio = Some(AudioClip {
            path: format!("/{name}.wav").into(),
            data: None,
            stream: None,
            warp: Vec::new(),
            start: 0.0,
            gain: 1.0,
            vinyl: false,
            pitch: 0.0,
            begin: None,
            once: false,
        });
        Placed::new(start, length, c)
    }

    #[test]
    fn cut_keeps_what_plays_inside() {
        let parts = cut(&[audio(0.0, 16.0, "a")], 4.0, 8.0);
        assert_eq!(parts.len(), 1);
        assert_eq!((parts[0].start, parts[0].length), (4.0, 4.0));
        // Its content from beat 4 on, as it played there.
        assert_eq!(parts[0].offset, 4.0);
    }

    #[test]
    fn picking_the_middle_of_a_take() {
        let mut comp = vec![audio(0.0, 16.0, "take1")];
        let take2 = Take::new("Take 2", vec![audio(0.0, 16.0, "take2")]);
        pick(&mut comp, &take2, 4.0, 8.0);
        let names: Vec<_> = comp
            .iter()
            .map(|p| (p.clip.name.as_str(), p.start, p.length))
            .collect();
        assert_eq!(
            names,
            [
                ("take1", 0.0, 4.0),
                ("take2", 4.0, 4.0),
                ("take1", 8.0, 8.0)
            ]
        );
        // The part after keeps playing take 1 from where it was.
        assert_eq!(comp[2].offset, 8.0);
        // Short fades at both joins, on both sides.
        assert_eq!(comp[0].fade_out, JOIN_FADE);
        assert_eq!(comp[1].fade_in, JOIN_FADE);
        assert_eq!(comp[1].fade_out, JOIN_FADE);
        assert_eq!(comp[2].fade_in, JOIN_FADE);
        // The comp's own ends keep no fades.
        assert_eq!(comp[0].fade_in, 0.0);
        assert_eq!(comp[2].fade_out, 0.0);
    }

    #[test]
    fn picking_where_the_comp_is_empty_and_notes() {
        let mut comp = Vec::new();
        let notes = Placed::new(
            0.0,
            8.0,
            Clip::new("riff", 8.0, vec![Note::new(5.0, 1.0, 60, 1.0)]),
        );
        let take = Take::new("Take 1", vec![notes]);
        pick(&mut comp, &take, 4.0, 8.0);
        assert_eq!(comp.len(), 1);
        assert_eq!((comp[0].start, comp[0].offset), (4.0, 4.0));
        assert_eq!(comp[0].fade_in, 0.0);
    }

    #[test]
    fn takes_stay_few_and_named() {
        let mut takes = Vec::new();
        for _ in 0..MAX_TAKES + 2 {
            let name = next_name(&takes);
            keep(&mut takes, Take::new(&name, vec![audio(0.0, 4.0, "x")]));
        }
        assert_eq!(takes.len(), MAX_TAKES);
        assert_eq!(takes[0].name, "Take 3");
        keep(&mut takes, Take::new("Empty", Vec::new()));
        assert_eq!(takes.len(), MAX_TAKES);
    }
}

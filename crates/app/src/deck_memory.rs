//! The memory cues and saved loops each deck's waveforms draw. The browser
//! keeps the decks' cues (they live in the library, not the engine) and
//! sets them here when they change; the waveforms read them every frame.

use std::sync::{Arc, Mutex};

use opendj_engine::{Hotcue, NUM_DECKS};
use opendj_waveform::{MemoryMark, MAX_MEMORY};

/// A deck's track id and the marks it shows.
type Shown = Option<(usize, Arc<[MemoryMark]>)>;

/// What each deck shows.
static MARKS: Mutex<[Shown; NUM_DECKS]> = Mutex::new([const { None }; NUM_DECKS]);

/// The marks `cues` give: their memory cues and saved loops, earliest
/// first, at most [`MAX_MEMORY`], each in `color(cue)`.
pub(crate) fn marks(cues: &[Hotcue], color: impl Fn(&Hotcue) -> u32) -> Vec<MemoryMark> {
    let mut marks: Vec<MemoryMark> = cues
        .iter()
        .filter(|c| c.is_memory())
        .map(|c| MemoryMark {
            seconds: c.seconds,
            end: c.end.filter(|&e| e > c.seconds),
            color: color(c),
        })
        .collect();
    marks.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    marks.truncate(MAX_MEMORY);
    marks
}

/// Sets what deck `deck` shows for track `id`; `None` clears it.
pub(crate) fn set(deck: usize, shown: Option<(usize, Vec<MemoryMark>)>) {
    if let (Ok(mut all), true) = (MARKS.lock(), deck < NUM_DECKS) {
        let same = match (&all[deck], &shown) {
            (Some((a, x)), Some((b, y))) => a == b && **x == y[..],
            (None, None) => true,
            _ => false,
        };
        if !same {
            all[deck] = shown.map(|(id, m)| (id, Arc::from(m)));
        }
    }
}

/// The marks deck `deck` shows, while it holds track `id`.
pub(crate) fn get(deck: usize, id: usize) -> Vec<MemoryMark> {
    MARKS
        .lock()
        .ok()
        .and_then(|all| all.get(deck).cloned().flatten())
        .filter(|(shown, _)| *shown == id)
        .map(|(_, m)| m.to_vec())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(number: usize, seconds: f64, end: Option<f64>) -> Hotcue {
        Hotcue {
            number,
            seconds,
            name: String::new(),
            end,
            color: None,
        }
    }

    #[test]
    fn marks_are_memory_cues_and_loops_in_time_order() {
        let m = opendj_engine::MEMORY_CUE;
        let cues = [
            cue(0, 1.0, None),
            cue(m + 1, 30.0, Some(38.0)),
            cue(m, 10.0, None),
            cue(m + 2, 50.0, Some(49.0)),
        ];
        let got = marks(&cues, |_| 0xB69CFF);
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].seconds, 10.0);
        assert_eq!(got[1].end, Some(38.0));
        // An end before the start is no loop.
        assert_eq!(got[2].end, None);
    }

    #[test]
    fn marks_follow_the_track() {
        let deck = NUM_DECKS - 1;
        let mark = MemoryMark {
            seconds: 4.0,
            end: None,
            color: 1,
        };
        set(deck, Some((7, vec![mark])));
        assert_eq!(get(deck, 7), vec![mark]);
        assert!(get(deck, 8).is_empty());
        set(deck, None);
        assert!(get(deck, 7).is_empty());
    }
}

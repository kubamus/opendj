//! Lyrics along the bottom of each deck's big waveform: the timed lyrics
//! of the track on the deck, read when it loads (see
//! [`opendj_engine::lyrics::find_with`]). Every stretch someone sings
//! shows as a cyan bar, and the words near the play line show over it,
//! each at its own width and pushed along when the one before needs the
//! room. The lane itself is drawn in Slint (`LyricsLane`), scrolling with
//! the waveform; only the twenty or so words near the play line are given
//! to it, so it draws as few items as it shows.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};

use opendj_engine::lyrics::{self, Line, Lyrics};
use opendj_engine::{Source, NUM_DECKS};
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use super::super::Browser;
use super::store;
use crate::{AppWindow, DeckLines, WaveLyrics, WaveSpan, WaveWord};

/// Whether the lyrics lane shows: Vocals › Lyrics in the waveforms
/// button's drop-down (see `wave_look`, which keeps the choice).
static SHOWN_NOW: AtomicBool = AtomicBool::new(true);

pub fn shown() -> bool {
    SHOWN_NOW.load(Ordering::Relaxed)
}

/// Vocals was picked: the lyrics lane shows with Lyrics only.
pub fn set_shown(on: bool) {
    SHOWN_NOW.store(on, Ordering::Relaxed);
}

/// Each deck's lane's pixels a second (an `f32`'s bits), as the lane says
/// when it is made or zoomed. Kept apart from the browser, as the lane
/// says it while Slint lays the window out.
static SCALES: [AtomicU32; NUM_DECKS] = [const { AtomicU32::new(0) }; NUM_DECKS];

/// The words' size in the lane, in pixels, and the room around each.
const FONT: f32 = 12.0;
const PAD: f32 = 8.0;
/// The least room between words of a line, and between lines, in pixels.
const WORD_GAP: f32 = 3.0;
const LINE_GAP: f32 = 12.0;
/// The words shown run from this long before the play line to this long
/// after it, in seconds: the lane fades them in and out at the ends.
const BEFORE: f32 = 2.0;
const AFTER: f32 = 6.0;

/// A word of a deck's lyrics, with its width in the lane.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Word {
    pub start: f32,
    pub end: f32,
    pub text: String,
    /// The text's width in pixels, room around it included: the least the
    /// word's box takes.
    pub w: f32,
    /// The first word of its line.
    pub first: bool,
}

#[derive(Default)]
struct Deck {
    /// The track whose lyrics the lane has or is reading.
    id: Option<usize>,
    job: Option<Receiver<Option<Lyrics>>>,
    words: Vec<Word>,
    /// Where each word is drawn, in seconds into the track, and how wide
    /// its box is in pixels, at `scale`.
    at: Vec<(f32, f32)>,
    scale: f32,
    spans: Option<ModelRc<WaveSpan>>,
    /// The words given to the lane.
    shown: Option<(usize, usize)>,
}

#[derive(Default)]
pub(in crate::browser) struct WaveState {
    decks: Vec<Deck>,
    hooked: bool,
}

impl WaveState {
    /// Reads every deck's lyrics again, as after new ones were saved.
    pub(super) fn reload(&mut self) {
        for d in &mut self.decks {
            d.id = None;
            d.job = None;
        }
    }
}

/// The longest a line's last word is shown held, past what singing it
/// takes: a line timed to run on to a long gap shouldn't stretch across it.
const HOLD: f64 = 1.5;

/// The words of the timed lyrics that are sung, each with when it starts
/// and ends (spread over the line by length when only the line is timed),
/// and how wide it is drawn by `width`.
pub(super) fn wave_words(lines: &[Line], width: impl Fn(&str) -> f32) -> Vec<Word> {
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let Some(start) = l.start.filter(|_| !l.text.trim().is_empty()) else {
            continue;
        };
        let until = lines.get(i + 1).and_then(|n| n.start);
        let mut times = l.word_times(until);
        if let Some(last) = times.last_mut() {
            let sung = lyrics::word_length(last.2.trim().chars().count());
            last.1 = last.1.min(last.0 + sung + HOLD);
        }
        let mut first = true;
        for (s, e, text) in times {
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let s = s.max(start);
            out.push(Word {
                start: s as f32,
                end: e.max(s + 0.05) as f32,
                text: text.into(),
                w: (width(text) + PAD).ceil(),
                first,
            });
            first = false;
        }
    }
    out
}

/// The stretches someone sings: each line from its first word to its
/// last, lines less than a second apart joined (most lines end well
/// before the next starts, and a bar broken at every line reads as noise).
pub(super) fn spans(words: &[Word]) -> Vec<WaveSpan> {
    let mut out: Vec<WaveSpan> = Vec::new();
    for w in words {
        match out.last_mut() {
            Some(last) if !w.first || w.start - last.end < 1.0 => {
                last.end = last.end.max(w.end);
            }
            _ => out.push(WaveSpan {
                start: w.start,
                end: w.end,
            }),
        }
    }
    out
}

/// Where each word is drawn, in seconds into the track, at `per_second`
/// pixels a second, and how wide its box is in pixels. Each box runs for
/// as long as the word is sung, so a held word shows long, but never
/// narrower than its text. A word starts at its own time, or just after the
/// text before when that one would overlap it; never earlier.
pub(super) fn pack(words: &[Word], per_second: f32) -> Vec<(f32, f32)> {
    let per_second = per_second.max(0.01);
    // Where each word starts: only the text needs room.
    let mut free = f32::MIN;
    let at: Vec<f32> = words
        .iter()
        .map(|w| {
            let gap = if w.first { LINE_GAP } else { WORD_GAP };
            let at = w.start.max(free + gap / per_second);
            free = at + w.w / per_second;
            at
        })
        .collect();
    // Each box then runs on while the word is sung, up to just before the
    // next word's box.
    at.iter()
        .enumerate()
        .map(|(i, &a)| {
            let w = &words[i];
            let sung = (w.end - a) * per_second;
            let room = at
                .get(i + 1)
                .map_or(f32::MAX, |n| (n - a) * per_second - 2.0);
            (a, w.w.max(sung.min(room).round()))
        })
        .collect()
}

/// The words shown with the play line at `now`: those drawn from
/// [`BEFORE`] seconds before it to [`AFTER`] after.
pub(super) fn near(at: &[(f32, f32)], now: f32) -> (usize, usize) {
    let lo = at.partition_point(|a| a.0 < now - BEFORE);
    let hi = at.partition_point(|a| a.0 <= now + AFTER);
    (lo, hi.max(lo))
}

fn width(text: &str) -> f32 {
    // Measured in the regular weight; the lane's semi-bold is a little wider.
    crate::ui_font::text_width(text, FONT) * 1.08
}

impl Browser {
    /// Keeps each deck's lyrics lane up to date; called every frame.
    pub(in crate::browser) fn poll_wave_lyrics(&mut self, app: &AppWindow) {
        let ui = app.global::<WaveLyrics>();
        if !self.lyrics.wave.hooked {
            self.lyrics.wave.hooked = true;
            ui.on_scale(|d, per_second| {
                if let Some(s) = SCALES.get(d.max(0) as usize) {
                    s.store(per_second.to_bits(), Ordering::Relaxed);
                }
            });
        }
        let on = shown();
        if ui.get_shown() != on {
            ui.set_shown(on);
        }
        let model = ui.get_decks();
        if model.row_count() != NUM_DECKS {
            ui.set_decks(ModelRc::new(VecModel::from(vec![
                DeckLines::default();
                NUM_DECKS
            ])));
        }
        let model = ui.get_decks();
        if self.lyrics.wave.decks.len() != NUM_DECKS {
            self.lyrics.wave.decks = (0..NUM_DECKS).map(|_| Deck::default()).collect();
        }
        for d in 0..NUM_DECKS {
            let id = if on { self.loaded[d] } else { None };
            if id != self.lyrics.wave.decks[d].id {
                let path = self.deck_track(d).filter(|_| id.is_some()).and_then(|i| {
                    match &self.library[i].source {
                        Source::File(p) => Some(p.clone()),
                        _ => None,
                    }
                });
                let deck = &mut self.lyrics.wave.decks[d];
                *deck = Deck {
                    id,
                    job: path.map(|path| {
                        let (tx, rx) = mpsc::channel();
                        let store = store();
                        std::thread::spawn(move || {
                            let _ = tx.send(lyrics::find_with(&path, store.as_deref()));
                        });
                        rx
                    }),
                    ..Deck::default()
                };
                model.set_row_data(d, DeckLines::default());
            }
            let deck = &mut self.lyrics.wave.decks[d];
            if let Some(found) = deck.job.as_ref().and_then(|rx| rx.try_recv().ok()) {
                deck.job = None;
                deck.words = found
                    .map(|l| wave_words(&l.lines, width))
                    .unwrap_or_default();
                deck.spans = Some(ModelRc::new(VecModel::from(spans(&deck.words))));
                deck.scale = 0.0;
                deck.shown = None;
            }
            let Some(spans) = deck.spans.clone().filter(|_| !deck.words.is_empty()) else {
                continue;
            };
            let scale = f32::from_bits(SCALES[d].load(Ordering::Relaxed));
            if scale <= 0.0 {
                // No lane yet: the bar first, the words once it says its scale.
                if deck.shown.is_none() {
                    deck.shown = Some((0, 0));
                    model.set_row_data(
                        d,
                        DeckLines {
                            spans,
                            words: ModelRc::default(),
                        },
                    );
                }
                continue;
            }
            if scale != deck.scale {
                deck.scale = scale;
                deck.at = pack(&deck.words, scale);
                deck.shown = None;
            }
            let range = near(&deck.at, ui.invoke_now(d as i32));
            if deck.shown != Some(range) {
                deck.shown = Some(range);
                let words: Vec<WaveWord> = (range.0..range.1)
                    .map(|i| {
                        let w = &deck.words[i];
                        WaveWord {
                            start: w.start,
                            end: w.end,
                            text: w.text.as_str().into(),
                            x: (deck.at[i].0 * scale).round(),
                            w: deck.at[i].1,
                        }
                    })
                    .collect();
                model.set_row_data(
                    d,
                    DeckLines {
                        spans,
                        words: ModelRc::new(VecModel::from(words)),
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(text: &str) -> f32 {
        text.chars().count() as f32 * 6.0
    }

    #[test]
    fn words_run_until_sung() {
        let lines = lyrics::parse("[00:10.00]Hi there\n[00:11.00]\n[00:20.00]Next").unwrap();
        let w = wave_words(&lines, chars);
        assert_eq!(w.len(), 3, "breaks have no words");
        assert_eq!(
            (w[0].text.as_str(), w[0].start, w[0].first),
            ("Hi", 10.0, true)
        );
        assert!(!w[1].first && w[1].start > 10.0 && w[1].start < w[1].end);
        assert!(w[1].end <= 11.0, "ends by the next line's start");
        assert!(w[2].first);
        assert_eq!(w[0].w, 12.0 + PAD);
        assert!(lyrics::parse("Plain")
            .map(|l| wave_words(&l, chars))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn words_sit_at_their_own_times() {
        let text = "[00:10.00]<00:10.00>Too <00:10.40>many <00:11.20>fathers<00:30.00>";
        let w = wave_words(&lyrics::parse(text).unwrap(), chars);
        let starts: Vec<f32> = w.iter().map(|w| w.start).collect();
        assert_eq!(starts, vec![10.0, 10.4, 11.2]);
        assert_eq!(w[0].end, 10.4);
        // The last word isn't held across the long gap the line ends on.
        assert!(w[2].end < 14.0, "{}", w[2].end);
    }

    #[test]
    fn sung_stretches_join_lines_close_together() {
        let text = "[00:10.00]One two\n[00:12.00]three\n[00:30.00]four";
        let w = wave_words(&lyrics::parse(text).unwrap(), chars);
        let s = spans(&w);
        assert_eq!(
            s.len(),
            2,
            "{:?}",
            s.iter().map(|s| (s.start, s.end)).collect::<Vec<_>>()
        );
        assert_eq!(s[0].start, 10.0);
        assert!(s[0].end > 12.0 && s[0].end < 30.0);
        assert_eq!(s[1].start, 30.0);
    }

    #[test]
    fn crowded_words_are_pushed_along_never_over() {
        let word = |start: f32, first: bool| Word {
            start,
            end: start + 0.1,
            text: "word".into(),
            w: 40.0,
            first,
        };
        let words = [
            word(10.0, true),
            word(10.1, false),
            word(10.2, false),
            word(20.0, true),
        ];
        // 100 px a second: each word's text needs 0.4 s and a 3 px gap.
        let at = pack(&words, 100.0);
        assert_eq!(at[0], (10.0, 40.0));
        assert!((at[1].0 - 10.43).abs() < 1e-4, "{:?}", at[1]);
        assert!((at[2].0 - 10.86).abs() < 1e-4, "{:?}", at[2]);
        assert_eq!(at[3].0, 20.0, "a word with room keeps its own time");
        // Zoomed in, every word has room.
        let at = pack(&words, 1000.0);
        let starts: Vec<f32> = at[..3].iter().map(|a| a.0).collect();
        assert_eq!(starts, [10.0, 10.1, 10.2]);
    }

    #[test]
    fn held_words_get_long_boxes() {
        let held = Word {
            start: 10.0,
            end: 12.0,
            text: "creep".into(),
            w: 40.0,
            first: true,
        };
        // Two seconds at 100 px a second: 200 px, longer than the text.
        assert_eq!(pack(std::slice::from_ref(&held), 100.0), [(10.0, 200.0)]);
        // Zoomed far out the text is the longer.
        assert_eq!(pack(&[held], 10.0), [(10.0, 40.0)]);
    }

    #[test]
    fn only_words_near_the_play_line_show() {
        let at = [1.0, 5.0, 9.0, 10.0, 15.0, 16.5, 30.0].map(|a| (a, 10.0));
        assert_eq!(near(&at, 10.0), (2, 5));
        assert_eq!(near(&at, 100.0), (7, 7));
        assert_eq!(near(&at, 0.0), (0, 2));
    }
}

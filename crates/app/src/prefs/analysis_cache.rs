//! Settings › Analysis: how much of the analysis is kept on disk.

use super::*;
use opendj_engine::background;
use opendj_i18n::{tr, tr_str};

pub(crate) fn apply_analysis_cache_settings() {
    cache::set_compact_analysis(settings::flag("compact_analysis_cache", false));
}

#[derive(Default)]
pub(super) struct AnalysisCache {
    result: Option<Receiver<String>>,
    note: String,
    armed: bool,
}

impl AnalysisCache {
    pub(super) fn disarm(&mut self) {
        self.armed = false;
    }

    pub(super) fn poll(&mut self) -> bool {
        let Some(result) = &self.result else {
            return false;
        };
        let note = match result.try_recv() {
            Ok(note) => note,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                tr!("The analysis task did not finish.")
            }
        };
        self.result = None;
        self.note = note;
        true
    }

    pub(super) fn items(&self) -> Vec<PrefItem> {
        let compact = cache::compact_analysis_enabled();
        let mut rows =
            vec![PrefItem {
            choices: strings(&[tr!("Fast loading"), tr!("Save space")]),
            chosen: i32::from(compact),
            ..item(
                "compact_analysis_cache",
                SEGMENTED,
                &tr!("Analysis cache"),
                &tr!("Fast loading keeps the detailed waveform on disk. Save space keeps a small \
                     waveform and the musical results (about 85% less disk), and rebuilds the \
                     detail in a second when a track loads."),
            )
        }];
        if compact {
            rows.push(PrefItem {
                action: if self.result.is_some() {
                    ""
                } else if self.armed {
                    tr_str!("Confirm")
                } else {
                    tr_str!("Compact…")
                }
                .into(),
                ..item(
                    "analysis_cache_compact",
                    BUTTON,
                    &tr!("Compact existing"),
                    &tr!(
                        "Shrinks tracks analysed before. Tempos, grids, keys and stems stay; \
                     the detail is rebuilt as each track loads. Stops while a deck plays."
                    ),
                )
            });
        }
        if !self.note.is_empty() {
            rows.push(item("", NOTE, &tr!("Analysis cache result"), &self.note));
        }
        rows
    }
}

impl Prefs {
    pub(super) fn analysis_cache_pressed(&mut self, id: &str) -> bool {
        if id != "analysis_cache_compact" {
            return false;
        }
        let state = &mut self.analysis_cache;
        if state.result.is_some() || !cache::compact_analysis_enabled() {
            return true;
        }
        if !state.armed {
            state.armed = true;
            self.refresh();
            return true;
        }
        state.disarm();
        if background::playing_anywhere() {
            state.note = "Stop playback before running this task.".into();
        } else {
            let (tx, rx) = mpsc::channel();
            state.result = Some(rx);
            state.note = tr_str!("Compacting…").into();
            std::thread::spawn(move || {
                background::lower_priority();
                let _ = tx.send(compact_cache());
            });
        }
        self.refresh();
        true
    }
}

fn compact_cache() -> String {
    match cache::compact_existing_analysis(|| {
        cache::compact_analysis_enabled() && !background::playing_anywhere()
    }) {
        Ok((count, bytes, skipped)) => {
            let mut note = tr!("Compacted {} entries and saved {}.", count, size(bytes));
            if skipped > 0 {
                note.push_str(&format!(
                    " Left {skipped} unreadable or older entries as they were."
                ));
            }
            if background::playing_anywhere() || !cache::compact_analysis_enabled() {
                note.push_str(" Stopped early. Run it again to continue.");
            }
            note
        }
        Err(error) => tr!("Couldn't compact the analysis cache: {}", error),
    }
}

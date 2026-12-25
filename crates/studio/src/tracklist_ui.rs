//! The Tracklist tab and its Collection pane: the rows for the window, and
//! songs dragged in to add, swap or reorder.

use std::sync::Arc;

use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};

use opendj_studio_engine::control::Controls;
use opendj_studio_engine::tracklist::{Edit, MIX_BEATS};

use crate::arrange_ui::{self, View};
use crate::collection::{self, Filter, Song};
use crate::{AppWindow, ColRow, SongDrag, TlRow};

/// Most songs the Collection lists at once; the search narrows the rest.
const SHOWN: usize = 300;

/// What the pane shows, and what it showed last.
#[derive(Default)]
pub struct Panel {
    pub words: String,
    pub bpm_on: bool,
    pub key_on: bool,
    pub genre: Option<String>,
    /// The collection's songs listed now, by their place in it.
    shown: Vec<usize>,
    /// The songs selected, by their place in the collection, and the one
    /// a Shift-click runs from.
    picked: Vec<usize>,
    anchor: Option<usize>,
    drawn: Option<Drawn>,
}

#[derive(Clone, PartialEq)]
struct Drawn {
    controls: u64,
    collection: u64,
    tempo: u64,
    selected: Option<(usize, usize)>,
    filter: (String, bool, bool, Option<String>),
    picked: Vec<usize>,
}

impl Panel {
    fn filter_key(&self) -> (String, bool, bool, Option<String>) {
        (
            self.words.clone(),
            self.bpm_on,
            self.key_on,
            self.genre.clone(),
        )
    }
}

fn bpm_text(bpm: f64) -> String {
    if bpm <= 0.0 {
        String::new()
    } else if (bpm - bpm.round()).abs() < 0.05 {
        format!("{bpm:.0}")
    } else {
        format!("{bpm:.1}")
    }
}

fn cover(s: Option<&Song>) -> (Image, bool) {
    match s.and_then(|s| collection::cover(&s.path, &s.album)) {
        Some(px) => (Image::from_rgba8(px), true),
        None => (Image::default(), false),
    }
}

/// Updates the rows when the set, the collection, the selection or the
/// chips changed.
pub fn refresh(w: &AppWindow, c: &Controls, v: &View, p: &mut Panel, tempo: f64) {
    let songs = collection::songs();
    let drawn = Drawn {
        controls: c.version(),
        collection: collection::version(),
        tempo: tempo.to_bits(),
        selected: v.selected,
        filter: p.filter_key(),
        picked: p.picked.clone(),
    };
    if p.drawn.as_ref() == Some(&drawn) {
        return;
    }
    p.drawn = Some(drawn);
    let timeline = c.timeline();
    let list = c.songs();
    let find = |path: &std::path::Path| songs.as_ref().and_then(|s| s.find(path).cloned());

    // The Tracklist.
    let mut rows = Vec::with_capacity(list.len());
    let mut reference: Option<Song> = None;
    let mut prev_end: Option<f64> = None;
    for (k, (e, placed)) in list.iter().enumerate() {
        // How long it overlaps the songs before, in bars.
        let mix = prev_end.map(|end| ((end - e.start).max(0.0) / 4.0).round() as i32);
        prev_end = Some(prev_end.map_or(e.end, |p| p.max(e.end)));
        let song = placed.clip.audio.as_ref().and_then(|a| find(&a.path));
        let selected = v.selected == Some((e.track, e.index));
        if selected || (v.selected.is_none() && k + 1 == list.len()) {
            reference = song.clone();
        }
        let (title, artist) = match &song {
            Some(s) => (s.title.clone(), s.artist.clone()),
            // Not in the collection: the clip's name, as "Artist – Title".
            None => match placed.clip.name.split_once(" – ") {
                Some((artist, title)) => (title.to_string(), artist.to_string()),
                None => (placed.clip.name.clone(), String::new()),
            },
        };
        let (from, to) = (
            timeline.seconds_at(e.start, tempo),
            timeline.seconds_at(e.end, tempo),
        );
        let (image, has) = cover(song.as_ref());
        rows.push(TlRow {
            number: k as i32 + 1,
            title: title.into(),
            artist: artist.into(),
            cover: image,
            has_cover: has,
            start: arrange_ui::clock(from).into(),
            length: arrange_ui::clock(to - from).into(),
            bpm: song
                .as_ref()
                .map(|s| bpm_text(s.bpm))
                .filter(|b| !b.is_empty())
                .map_or_else(String::new, |b| format!("{b} BPM"))
                .into(),
            key: song.as_ref().map(Song::key_text).unwrap_or_default().into(),
            selected,
            mix: match mix {
                None => String::new(),
                Some(0) => "cut".into(),
                Some(1) => "1 bar".into(),
                Some(b) => format!("{b} bars"),
            }
            .into(),
            mix_bars: mix.unwrap_or(0),
            played: placed.as_played.is_some(),
        });
    }
    let span = match (
        list.first(),
        list.iter().map(|(e, _)| e.end).reduce(f64::max),
    ) {
        (Some((first, _)), Some(end)) => {
            timeline.seconds_at(end, tempo) - timeline.seconds_at(first.start, tempo)
        }
        _ => 0.0,
    };
    w.set_tl_summary(
        match list.len() {
            0 => String::new(),
            1 => format!("1 song · {}", arrange_ui::clock(span)),
            n => format!("{n} songs · {}", arrange_ui::clock(span)),
        }
        .into(),
    );
    w.set_tl_empty(
        if c.can_add_songs() {
            "Drag songs here from the Library below to start a set."
        } else {
            "Songs play on audio tracks, and this set has none: start one with File › New Mixed Set."
        }
        .into(),
    );
    sync(w.get_tl_rows(), rows, |m| w.set_tl_rows(m));

    // The chips: around the selected song, else the last one.
    let r_bpm = reference.as_ref().map(|s| s.bpm).filter(|b| *b > 0.0);
    let r_key = reference.as_ref().and_then(Song::key);
    w.set_col_bpm_chip(
        r_bpm
            .map(|b| {
                format!(
                    "{}–{}",
                    bpm_text((b - collection::BPM_RANGE).round()),
                    bpm_text((b + collection::BPM_RANGE).round())
                )
            })
            .unwrap_or_default()
            .into(),
    );
    w.set_col_key_chip(
        r_key
            .map(|k| format!("{} ±1", k.camelot()))
            .unwrap_or_default()
            .into(),
    );
    w.set_col_bpm_on(p.bpm_on && r_bpm.is_some());
    w.set_col_key_on(p.key_on && r_key.is_some());
    w.set_col_genre_chip(p.genre.clone().unwrap_or_default().into());

    // The Collection.
    let Some(songs) = songs else {
        w.set_col_count("".into());
        w.set_col_note("Reading openDJ's library…".into());
        w.set_col_songs(ModelRc::new(VecModel::<ColRow>::default()));
        p.shown.clear();
        return;
    };
    let genres = songs.genres();
    if w.get_col_genres().row_count() != genres.len() {
        let g: Vec<SharedString> = genres.iter().map(|g| g.as_str().into()).collect();
        w.set_col_genres(ModelRc::new(VecModel::from(g)));
    }
    let filter = Filter {
        words: p.words.clone(),
        bpm: r_bpm.filter(|_| p.bpm_on),
        key: r_key.filter(|_| p.key_on),
        genre: p.genre.clone(),
    };
    let matching: Vec<usize> = songs
        .list
        .iter()
        .enumerate()
        .filter(|(_, s)| filter.matches(s))
        .map(|(i, _)| i)
        .collect();
    w.set_col_count(
        if matching.len() == songs.list.len() {
            format!("{}", songs.list.len())
        } else {
            format!("{} of {}", matching.len(), songs.list.len())
        }
        .into(),
    );
    w.set_col_note(
        if songs.list.is_empty() {
            "No tracks yet: add music in openDJ and it shows up here."
        } else {
            "No tracks match."
        }
        .into(),
    );
    p.shown = matching.into_iter().take(SHOWN).collect();
    let col: Vec<ColRow> = p
        .shown
        .iter()
        .map(|&i| {
            let s = &songs.list[i];
            let (image, has) = cover(Some(s));
            ColRow {
                title: s.title.as_str().into(),
                artist: s.artist.as_str().into(),
                cover: image,
                has_cover: has,
                bpm: bpm_text(s.bpm).into(),
                key: s.key_text().into(),
                length: arrange_ui::clock(s.duration).into(),
                selected: p.picked.contains(&i),
            }
        })
        .collect();
    sync(w.get_col_songs(), col, |m| w.set_col_songs(m));
    w.set_col_picked_count(p.picked.len() as i32);
}

/// A Collection row pressed: Cmd/Ctrl-click adds or takes it out of the
/// selection, Shift-click selects the run from the last one clicked, and a
/// plain press on a row not selected selects only it (on one that is, the
/// selection stays, so it can be dragged).
pub fn press(p: &mut Panel, row: usize, toggle: bool, run: bool) {
    let Some(&i) = p.shown.get(row) else { return };
    if toggle {
        match p.picked.iter().position(|&k| k == i) {
            Some(at) => {
                p.picked.remove(at);
            }
            None => p.picked.push(i),
        }
        p.anchor = Some(i);
    } else if run {
        let from = p
            .anchor
            .and_then(|a| p.shown.iter().position(|&k| k == a))
            .unwrap_or(row);
        let (a, b) = (from.min(row), from.max(row));
        p.picked = p.shown[a..=b].to_vec();
    } else if !p.picked.contains(&i) {
        p.picked = vec![i];
        p.anchor = Some(i);
    }
}

/// A plain click let go without dragging: only that row selected.
pub fn pick(p: &mut Panel, row: usize) {
    if let Some(&i) = p.shown.get(row) {
        p.picked = vec![i];
        p.anchor = Some(i);
    }
}

/// The songs a press on `row` takes along: the selection, in the
/// collection's order, when the row is in it; else just that row.
fn songs_for(p: &Panel, row: usize) -> Vec<Song> {
    let Some(&i) = p.shown.get(row) else {
        return Vec::new();
    };
    let Some(all) = collection::songs() else {
        return Vec::new();
    };
    let mut picked = if p.picked.contains(&i) {
        p.picked.clone()
    } else {
        vec![i]
    };
    picked.sort_unstable();
    picked
        .into_iter()
        .filter_map(|k| all.list.get(k).cloned())
        .collect()
}

/// A Collection row double-clicked: it, or the selection it's in, added to
/// the end of the Tracklist.
pub fn double_clicked(
    w: &AppWindow,
    c: &Arc<Controls>,
    p: &Panel,
    row: usize,
    tempo: f64,
    playing: bool,
) {
    let songs = songs_for(p, row);
    if songs.is_empty() {
        return;
    }
    let at = c.songs().len();
    add(w, c, songs, at, false, tempo, playing);
}

/// Puts `rows` in the model in place, so a press on a row survives.
fn sync<T: Clone + PartialEq + 'static>(model: ModelRc<T>, rows: Vec<T>, set: impl Fn(ModelRc<T>)) {
    if let Some(vm) = model.as_any().downcast_ref::<VecModel<T>>() {
        if vm.row_count() == rows.len() {
            for (i, r) in rows.into_iter().enumerate() {
                if vm.row_data(i).as_ref() != Some(&r) {
                    vm.set_row_data(i, r);
                }
            }
            return;
        }
    }
    set(ModelRc::new(VecModel::from(rows)));
}

/// A Tracklist row clicked: its clip selected, the view left where it is.
pub fn select_row(c: &Controls, v: &mut View, row: usize) {
    let Some((e, _)) = c.songs().into_iter().nth(row) else {
        return;
    };
    v.selected = Some((e.track, e.index));
    v.dirty();
}

/// A Tracklist row double-clicked: the playhead to the song's start, the
/// view left where it is.
pub fn locate_row(c: &Controls, v: &mut View, row: usize) {
    let Some((e, _)) = c.songs().into_iter().nth(row) else {
        return;
    };
    v.selected = Some((e.track, e.index));
    c.locate(e.start);
    // Not followed off screen either: the view moves only when asked.
    v.follow = false;
    v.dirty();
}

/// A song's transition from the one before set from the Tracklist: `bars`
/// long, drawn in style `style` (an index of `Style::ALL`, past them as
/// played; none keeps the moves).
pub fn transition(
    w: &AppWindow,
    c: &Controls,
    row: usize,
    bars: u32,
    style: Option<usize>,
    playing: bool,
) {
    use opendj_studio_engine::tracklist::Style;
    let style = style.map(|k| Style::ALL.get(k).copied().unwrap_or(Style::AsPlayed));
    let edit = Edit::Transition {
        at: row,
        beats: bars.max(1) as f64 * 4.0,
        style,
    };
    if let Some(at) = c.edit_tracklist(edit) {
        after_edit(w, c, at, playing);
    }
}

/// What a drop asks for, before any audio is read.
enum Drop {
    Move {
        from: usize,
        to: usize,
    },
    Add {
        songs: Vec<Song>,
        at: usize,
        swap: bool,
    },
}

/// A song let go over the Tracklist or a clip.
pub fn dropped(w: &AppWindow, c: &Arc<Controls>, p: &Panel, tempo: f64, playing: bool) {
    let d = w.global::<SongDrag>();
    let (mode, place) = (d.get_mode(), d.get_place());
    let list = c.songs();
    let drop = if let Ok(from) = usize::try_from(d.get_from_row()) {
        match (mode, usize::try_from(place)) {
            (1, Ok(to)) => Some(Drop::Move { from, to }),
            _ => None,
        }
    } else {
        let songs = usize::try_from(d.get_song())
            .map(|row| songs_for(p, row))
            .unwrap_or_default();
        let at = match mode {
            1 | 2 => usize::try_from(place).ok(),
            3 => {
                let (t, i) = (d.get_track(), d.get_clip());
                list.iter()
                    .position(|(e, _)| e.track as i32 == t && e.index as i32 == i)
            }
            _ => None,
        };
        at.filter(|_| !songs.is_empty()).map(|at| Drop::Add {
            songs,
            at,
            swap: mode != 1,
        })
    };
    match drop {
        Some(Drop::Move { from, to }) => {
            if let Some(at) = c.edit_tracklist(Edit::Move { from, to }) {
                after_edit(w, c, at, playing);
            }
        }
        Some(Drop::Add { songs, at, swap }) => add(w, c, songs, at, swap, tempo, playing),
        None => {}
    }
}

/// Reads `songs` on a thread, then puts them in the Tracklist at `at` as
/// one undo step: the first in place of the song there when `swap`, the
/// rest after it.
fn add(
    w: &AppWindow,
    c: &Arc<Controls>,
    songs: Vec<Song>,
    at: usize,
    swap: bool,
    tempo: f64,
    playing: bool,
) {
    if !c.can_add_songs() {
        w.set_tl_busy("Songs need audio tracks: File › New Mixed Set".into());
        return;
    }
    let note = match songs.as_slice() {
        [one] => format!("Reading {}…", one.title),
        many => format!("Reading {} songs…", many.len()),
    };
    w.set_tl_busy(note.into());
    let mix = crate::settings::mix_bars() as f64 * 4.0;
    let (c, weak) = (c.clone(), w.as_weak());
    let _ = std::thread::Builder::new()
        .name("studio-add-song".into())
        .spawn(move || {
            let mut placed = Vec::with_capacity(songs.len());
            let mut failed = None;
            for song in &songs {
                let mut p = song.placed(tempo);
                if collection::load(&mut p) {
                    placed.push(p);
                } else {
                    failed.get_or_insert_with(|| song.title.clone());
                }
            }
            let _ = slint::invoke_from_event_loop(move || {
                let Some(w) = weak.upgrade() else { return };
                w.set_tl_busy(
                    failed
                        .map(|t| format!("Couldn't read {t}"))
                        .unwrap_or_default()
                        .into(),
                );
                let edits: Vec<Edit> = placed
                    .into_iter()
                    .enumerate()
                    .map(|(k, placed)| {
                        if swap && k == 0 {
                            Edit::Swap { at, placed }
                        } else {
                            Edit::Insert {
                                at: at + k,
                                placed,
                                mix,
                            }
                        }
                    })
                    .collect();
                if let Some(at) = c.edit_tracklist_all(edits) {
                    w.set_arrangement_shown(true);
                    after_edit(&w, &c, at, playing);
                }
            });
        });
}

/// The song an edit was about, selected; asks the Arrangement to show it.
fn after_edit(w: &AppWindow, c: &Controls, at: usize, playing: bool) {
    // Stopped, every track plays the Arrangement again, so the edit is
    // heard (and its clips aren't greyed).
    if !playing {
        c.back_to_arrangement();
    }
    if let Some((e, _)) = c.songs().into_iter().nth(at) {
        w.invoke_tl_edited(e.track as i32, e.index as i32);
        w.set_arr_view_start((e.start - MIX_BEATS).max(0.0) as f32);
    }
}

//! Matching streamed tracks to the library and copying stream playlists.

use super::*;
use opendj_i18n::{tr, tr_str};

impl Browser {
    /// The collection track (by index into `library`) that each Spotify
    /// track is, if any: the same ISRC first, else the same title and artist.
    pub(super) fn spotify_matches(&self, tracks: &[StreamTrack]) -> Vec<Option<usize>> {
        let none = HashMap::new();
        let manual = self.shown_stream().map_or(&none, |st| &st.state.manual);
        let tracks: Vec<_> = tracks.iter().map(|t| (t, Some(manual))).collect();
        self.match_streamed(&tracks, false)
    }

    /// The collection track (by index into `library`) that each streaming
    /// service's track is, if any: the one the DJ set by hand (in its
    /// `manual` matches), else the same ISRC, else the same title and
    /// artist, with `same_length` at the same length too where both are
    /// known.
    pub(super) fn match_streamed(
        &self,
        tracks: &[(&StreamTrack, Option<&Manual>)],
        same_length: bool,
    ) -> Vec<Option<usize>> {
        // Files only shown in Files don't count as in the collection.
        // Each track's names are made comparable once, and found by title,
        // so matching a long list stays quick while the DJ types.
        let mut artists = vec![String::new(); self.library.len()];
        let mut by_title: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_isrc = HashMap::new();
        for (i, t) in self.library.iter().enumerate() {
            if is_browsed(t) {
                continue;
            }
            let title = spotify::normalize(&t.title);
            if !title.is_empty() {
                artists[i] = spotify::normalize(&t.artist);
                by_title.entry(title).or_default().push(i);
            }
            let isrc = spotify::normalize_isrc(&t.info.isrc);
            if !isrc.is_empty() {
                by_isrc.entry(isrc).or_insert(i);
            }
        }
        let length_fits = |sp: &StreamTrack, i: usize| {
            let d = self.library[i].duration;
            !same_length || sp.duration <= 0.0 || d <= 0.0 || (sp.duration - d).abs() <= 2.0
        };
        // The first collection track (as `spotify::matches` would pick it):
        // the same title by one of its artists, or, with no artist, the
        // artist and title run together in the title.
        let by_names = |sp: &StreamTrack| {
            let want = spotify::normalize(&sp.title);
            if want.is_empty() {
                return None;
            }
            let names: Vec<String> = sp
                .artists
                .iter()
                .map(|a| spotify::normalize(a))
                .filter(|a| !a.is_empty())
                .collect();
            let same = by_title
                .get(&want)
                .into_iter()
                .flatten()
                .copied()
                .filter(|&i| names.iter().any(|a| artists[i].contains(a.as_str())));
            let joined = names.iter().flat_map(|a| {
                by_title
                    .get(&format!("{a}{want}"))
                    .into_iter()
                    .flatten()
                    .copied()
                    .filter(|&i| artists[i].is_empty())
            });
            same.chain(joined).filter(|&i| length_fits(sp, i)).min()
        };
        tracks
            .iter()
            .map(|(sp, manual)| {
                // A match the DJ set by hand wins.
                if let Some(set) = manual.and_then(|m| m.get(&sp.match_key())) {
                    return (*set).and_then(|id| self.index_of.get(&id).copied());
                }
                by_isrc
                    .get(&spotify::normalize_isrc(&sp.isrc))
                    .copied()
                    .or_else(|| by_names(sp))
            })
            .collect()
    }

    /// The page of Spotify playlist `index` in the tree (Liked Songs: the
    /// DJ's liked songs), when Spotify is shown.
    pub fn spotify_playlist_link(&self, index: usize) -> Option<String> {
        if self.tree != SPOTIFY {
            return None;
        }
        match &self.nodes.get(index)?.contents {
            Contents::Stream(k) if k == spotify::LIKED => {
                Some("https://open.spotify.com/collection/tracks".into())
            }
            Contents::Stream(k) => Some(format!("https://open.spotify.com/playlist/{k}")),
            _ => None,
        }
    }

    /// A line under the shown service's playlists, e.g. where downloads went.
    pub fn set_stream_status(&mut self, text: String) {
        if let Some(st) = self.shown_stream_mut() {
            st.status = text;
        }
        self.show_stream();
    }

    /// The Spotify track shown at `row`, if a playlist is shown, or the
    /// streamed track standing in an imported list there.
    pub(super) fn stream_track(&self, row: usize) -> Option<&StreamTrack> {
        if self.placed.entries.is_some() {
            return self.placed_at(row).map(|(_, t)| t);
        }
        let n = (*self.stream_rows.get(row)?)?;
        self.shown_stream()?
            .state
            .tracks
            .get(self.current_playlist()?)?
            .get(n)
    }

    /// Fills the match menu for the track at `row`: its name as the query,
    /// and the collection tracks that fit it.
    pub(super) fn open_match(&mut self, row: usize) {
        let Some(sp) = self.stream_track(row) else {
            return;
        };
        let key = sp.match_key();
        let query = format!("{} {}", sp.artist(), sp.title);
        let manual = match self.placed_at(row) {
            Some((service, _)) => self
                .placed
                .manual
                .get(service)
                .is_some_and(|m| m.contains_key(&key)),
            None => self
                .shown_stream()
                .is_some_and(|st| st.state.manual.contains_key(&key)),
        };
        let fetchable = self.fetchable_row(row);
        if let Some(app) = self.app.upgrade() {
            let ui = app.global::<StreamMatch>();
            ui.set_query(query.clone().into());
            ui.set_manual(manual);
            ui.set_fetchable(fetchable);
        }
        self.search_match(&query);
    }

    /// The collection tracks whose artist and title hold every word typed,
    /// best known first.
    pub(super) fn search_match(&mut self, text: &str) {
        let words: Vec<String> = text
            .split_whitespace()
            .map(spotify::normalize)
            .filter(|w| !w.is_empty())
            .collect();
        let mut found: Vec<usize> = self
            .library
            .iter()
            .enumerate()
            .filter(|(_, t)| !is_browsed(t))
            .filter(|(_, t)| {
                let hay = spotify::normalize(&format!("{} {}", t.artist, t.title));
                !words.is_empty() && words.iter().all(|w| hay.contains(w.as_str()))
            })
            .map(|(i, _)| i)
            .collect();
        found.sort_by_key(|&i| std::cmp::Reverse(self.library[i].info.play_count));
        found.truncate(MATCH_CANDIDATES);
        let lines: Vec<SharedString> = found
            .iter()
            .map(|&i| {
                let t = &self.library[i];
                format!("{} – {}", t.artist, t.title).into()
            })
            .collect();
        self.match_candidates = found;
        if let Some(app) = self.app.upgrade() {
            app.global::<StreamMatch>()
                .set_candidates(ModelRc::new(VecModel::from(lines)));
        }
    }

    /// Saves which collection track (None: none of them) the track at `row`
    /// is, or with `forget` goes back to matching it automatically.
    pub(super) fn set_match(&mut self, row: usize, track: Option<usize>, forget: bool) {
        let Some(key) = self.stream_track(row).map(StreamTrack::match_key) else {
            return;
        };
        let id = track.map(|i| self.library[i].id);
        let placed = self.placed_at(row).map(|(service, _)| service.clone());
        let Some(service) = placed
            .clone()
            .or_else(|| self.shown_stream().map(|st| st.id.to_string()))
        else {
            return;
        };
        if let Some(db) = &self.db {
            if let Err(e) = db.set_stream_match(&service, &key, id, forget) {
                eprintln!("can't save the match: {e}");
                return;
            }
        }
        let manual = match placed {
            Some(service) => self.placed.manual.entry(service).or_default(),
            None => match self.shown_stream_mut() {
                Some(st) => &mut st.state.manual,
                None => return,
            },
        };
        if forget {
            manual.remove(&key);
        } else {
            manual.insert(key, id);
        }
        self.refresh_rows();
    }

    /// Copies the streaming playlist being shown into a new list of the
    /// DJ's own, once: the tracks the collection has go in the list, the
    /// rest on the wanted list.
    pub(super) fn copy_stream_playlist(&mut self) {
        let status = |b: &mut Self, s: &str| {
            if let Some(st) = b.shown_stream_mut() {
                st.status = s.to_string();
            }
            b.show_stream();
        };
        let Some(key) = self.current_playlist().map(str::to_string) else {
            return status(self, tr_str!("Pick a playlist to copy."));
        };
        let Some((service, tracks, playlist)) = self.shown_stream().map(|st| {
            (
                st.name,
                st.state.tracks.get(&key).cloned(),
                st.state
                    .playlists
                    .iter()
                    .find(|p| p.key == key)
                    .map(|p| p.name.clone()),
            )
        }) else {
            return;
        };
        let Some(tracks) = tracks else {
            return status(
                self,
                tr_str!("Wait for the playlist to load, then copy it."),
            );
        };
        if !self.saved() {
            return status(self, tr_str!("There's no library to copy into."));
        }
        let name = playlist.unwrap_or_else(|| format!("{service} playlist"));
        let found = self.spotify_matches(&tracks);
        let mut have: Vec<usize> = Vec::new();
        let mut missing = 0;
        let Some(db) = &self.db else { return };
        let list = match db.create_top_playlist(&name) {
            Ok(id) => id,
            Err(e) => return status(self, &tr!("Couldn't make the list: {}", e)),
        };
        for (sp, f) in tracks.iter().zip(found) {
            match f {
                // The same track twice in a playlist goes in once.
                Some(i) if !have.contains(&i) => have.push(i),
                Some(_) => {}
                None => {
                    missing += 1;
                    let _ = db.add_wanted(service, &sp.artist(), &sp.title, &sp.page);
                }
            }
        }
        self.store.wanted = db.wanted().unwrap_or_default();
        self.add_to_playlist(&have, list);
        // The collection's tree shows the new list when it's next opened.
        self.collection_stale = true;
        status(
            self,
            &match missing {
                0 => tr!("Copied all {} tracks to \"{}\".", have.len(), name),
                n => tr!(
                    "Copied {} to \"{}\". {} not in your library went on the wanted list.",
                    super::health::tracks(have.len()),
                    name,
                    n
                ),
            },
        );
    }
}

//! Streaming sources: tree, shown stream and playlist, cover art and
//! waveforms for rows, and polling the streams.

use super::*;
use opendj_i18n::tr;

impl Browser {
    /// Lists a streaming service's playlists as tree nodes, keeping the
    /// selection.
    pub(super) fn rebuild_stream_tree(&mut self, source: i32) {
        let Some(st) = self.streams.iter().find(|s| s.source == source) else {
            return;
        };
        let nodes: Vec<Node> = st
            .state
            .playlists
            .iter()
            .map(|p| {
                Node::new(
                    p.name.clone(),
                    0,
                    if p.key == spotify::LIKED { 4 } else { 2 },
                    Contents::Stream(p.key.clone()),
                )
            })
            .collect();
        let parked = self.parked.entry(source).or_insert(Parked {
            nodes: Vec::new(),
            current: 0,
            sort: (-1, true),
        });
        let (nodes_ref, current) = if self.tree == source {
            (&mut self.nodes, &mut self.current_node)
        } else {
            (&mut parked.nodes, &mut parked.current)
        };
        let selected = match nodes_ref.get(*current).map(|n| &n.contents) {
            Some(Contents::Stream(k)) => Some(k.clone()),
            _ => None,
        };
        *current = selected
            .and_then(|k| {
                nodes
                    .iter()
                    .position(|n| matches!(&n.contents, Contents::Stream(x) if *x == k))
            })
            .unwrap_or(0);
        *nodes_ref = nodes;
    }

    /// Shows each service's playlists kept from last time, before it has
    /// signed in again.
    pub(super) fn restore_streams(&mut self) {
        for i in 0..self.streams.len() {
            let manual = self
                .db
                .as_ref()
                .and_then(|db| db.stream_matches(self.streams[i].id).ok())
                .unwrap_or_default();
            self.streams[i].restore(manual);
            if self.streams[i].state.connected {
                self.rebuild_stream_tree(self.streams[i].source);
            }
        }
    }

    /// Fetches the shown service's playlists again, and the open playlist's
    /// tracks; other playlists are fetched again when next opened.
    pub(super) fn refresh_stream(&mut self) {
        let Some(st) = self.shown_stream_mut() else {
            return;
        };
        if !st.state.connected {
            return;
        }
        st.state.fresh.clear();
        st.status = tr!("Refreshing playlists…");
        st.service.send(Request::Playlists);
        self.show_stream();
    }

    /// Whether the list shows a catalog search, or an artist's or album's
    /// tracks found by one, rather than a playlist.
    pub(super) fn shows_catalog_search(&self) -> bool {
        !self.stream_search.is_empty() && self.shown_stream().is_some_and(|s| searches(s.id))
    }

    pub(super) fn shown_stream(&self) -> Option<&Stream> {
        self.streams.iter().find(|s| s.source == self.tree)
    }

    pub(super) fn shown_stream_mut(&mut self) -> Option<&mut Stream> {
        let tree = self.tree;
        self.streams.iter_mut().find(|s| s.source == tree)
    }

    /// Shows the shown service's sign-in, name and status in the sidebar.
    pub(super) fn show_stream(&self) {
        let (Some(app), Some(st)) = (self.app.upgrade(), self.shown_stream()) else {
            return;
        };
        app.set_spotify_connected(st.state.connected);
        app.set_spotify_user(st.user.as_str().into());
        app.set_spotify_status(st.status.as_str().into());
        app.set_spotify_client_id(st.service.client_id.as_str().into());
    }

    /// The streaming playlist selected in the tree, if a service is shown.
    pub(super) fn current_playlist(&self) -> Option<&str> {
        let st = self.shown_stream()?;
        if searches(st.id) && !self.stream_search.is_empty() {
            return Some(&self.stream_search);
        }
        match &self.nodes.get(self.current_node)?.contents {
            Contents::Stream(k) => Some(k),
            _ => None,
        }
    }

    pub(super) fn fetch_current_playlist(&mut self) {
        self.list_current_dir();
        let Some(key) = self.current_playlist().map(str::to_string) else {
            return;
        };
        let Some(stream) = self.shown_stream_mut() else {
            return;
        };
        // What copying the last playlist did is for that playlist only.
        stream.status.clear();
        let st = &mut stream.state;
        if !st.fresh.contains(&key) && !st.loading.contains(&key) {
            st.loading.insert(key.clone());
            st.errors.remove(&key);
            stream.service.send(Request::Tracks(key));
        }
        self.show_stream();
    }

    /// Follows the key notation picked by clicking a deck's key, and keeps it
    /// for next time. Called every frame.
    pub fn set_camelot(&mut self, camelot: bool) {
        let notation = opendj_engine::key::notation();
        if camelot != self.camelot || notation != self.notation {
            self.camelot = camelot;
            self.notation = notation;
            crate::settings::set_camelot_keys(camelot);
            self.refresh_rows();
            self.refresh_side();
            if let Some(app) = self.app.upgrade() {
                self.refresh_info(&app);
            }
        }
    }

    /// Takes in what the Spotify worker has done. Called every frame.
    /// Puts newly found album art into the rows showing it.
    pub fn poll_art(&mut self) {
        if self.album_art.poll() {
            self.refresh_album_ui();
            if self.pages_open() {
                self.refresh_page();
            }
        }
        if !self.art.poll() {
            return;
        }
        // In place, so the side panel keeps its selection.
        if let Some(app) = self.app.upgrade() {
            let side = app.get_side_rows();
            for (i, id) in self.side_ids().into_iter().enumerate() {
                let Some(id) = id else { continue };
                let Some(mut row) = side.row_data(i) else {
                    continue;
                };
                if !row.has_cover {
                    if let Some(image) = self.art.get(&self.library[id]) {
                        row.cover = image;
                        row.has_cover = true;
                        side.set_row_data(i, row);
                    }
                }
            }
        }
        for (i, local) in self.rows.iter().enumerate() {
            let Some(id) = *local else { continue };
            let Some(mut row) = self.list.row_data(i) else {
                continue;
            };
            if row.has_cover {
                continue;
            }
            if let Some(image) = self.art.get(&self.library[id]) {
                row.cover = image;
                row.has_cover = true;
                self.list.set_row_data(i, row);
            }
        }
    }

    /// Gives the rows in view (and a screenful either side) their mini
    /// waveforms, and takes them from rows scrolled well away, so only a
    /// few small images are ever kept. Overviews not read yet are asked
    /// for; [`Browser::poll_waves`] fills them in as they arrive.
    pub(super) fn fill_waves(&mut self) {
        let shown = self.columns.layout.has(columns::WAVE);
        let (first, count) = self.shown_rows;
        let count = count.max(1) as usize;
        let from = (first.max(0) as usize).saturating_sub(count);
        let to = (first.max(0) as usize + 2 * count).min(self.rows.len());
        let list = &self.list;
        self.wave_rows.retain(|&i| {
            let keep = shown && (from..to).contains(&i);
            if !keep {
                if let Some(mut row) = list.row_data(i) {
                    row.wave = Default::default();
                    row.has_wave = false;
                    row.cues = Default::default();
                    list.set_row_data(i, row);
                }
            }
            keep
        });
        if !shown {
            return;
        }
        for i in from..to {
            let Some(id) = self.rows[i] else { continue };
            if self.wave_rows.contains(&i) {
                continue;
            }
            let Some(image) = self.waves.get(&self.library[id]) else {
                continue;
            };
            if let Some(mut row) = list.row_data(i) {
                row.wave = image;
                row.has_wave = true;
                row.cues = ModelRc::new(VecModel::from(cues::list_marks(&self.library[id])));
                list.set_row_data(i, row);
                self.wave_rows.push(i);
            }
        }
    }

    /// Follows the list's scrolling and puts newly read mini waveforms
    /// into the rows showing them. Called every frame; does nothing while
    /// the list is still and nothing has arrived.
    pub fn poll_waves(&mut self) {
        let restyled = crate::waves::take_restyled();
        if restyled {
            // Drawn again in the new style.
            for i in std::mem::take(&mut self.wave_rows) {
                if let Some(mut row) = self.list.row_data(i) {
                    row.wave = Default::default();
                    row.has_wave = false;
                    self.list.set_row_data(i, row);
                }
            }
        }
        let arrived = self.waves.poll() || restyled;
        let Some(app) = self.app.upgrade() else {
            return;
        };
        let ui = app.global::<ColumnUi>();
        let shown = (ui.get_first_shown(), ui.get_shown_count());
        if arrived || shown != self.shown_rows {
            self.shown_rows = shown;
            self.fill_waves();
        }
        if restyled || arrived && !app.global::<TrackInfo>().get_has_wave() {
            self.fill_info_wave(&app);
        }
    }

    /// Takes in what the streaming services' workers have done. Called
    /// every frame.
    pub fn poll_streams(&mut self) {
        self.poll_catalog();
        for i in 0..self.streams.len() {
            let source = self.streams[i].source;
            for event in self.streams[i].service.poll() {
                let shown = self.tree == source;
                let st = &mut self.streams[i];
                match event {
                    Event::Status(s) => st.status = s,
                    Event::Connected { user, playlists } => {
                        let old = std::mem::take(&mut st.state);
                        st.state = StreamState {
                            connected: true,
                            manual: self
                                .db
                                .as_ref()
                                .and_then(|db| db.stream_matches(st.id).ok())
                                .unwrap_or_default(),
                            ..StreamState::merged(old, playlists)
                        };
                        st.user = user;
                        st.status.clear();
                        st.keep();
                        self.look_up_placed(i);
                        self.fetch_synced(i);
                        self.rebuild_stream_tree(source);
                        if shown {
                            self.refresh_tree();
                            self.refresh_rows();
                            self.fetch_current_playlist();
                        }
                    }
                    Event::SignInFailed(error) => {
                        st.state.loading.clear();
                        st.status = if st.state.connected {
                            opendj_i18n::tr!("{} Showing your playlists from last time.", error)
                        } else {
                            error
                        };
                    }
                    Event::Tracks { key, tracks } => {
                        st.state.loading.remove(&key);
                        st.state.errors.remove(&key);
                        let version = st
                            .state
                            .playlists
                            .iter()
                            .find(|p| p.key == key)
                            .map(|p| p.version.clone())
                            .unwrap_or_default();
                        st.state.versions.insert(key.clone(), version);
                        st.state.fresh.insert(key.clone());
                        st.state.tracks.insert(key.clone(), tracks);
                        st.keep();
                        let want = st.wanted_later.remove(&key);
                        if shown && self.current_playlist() == Some(key.as_str()) {
                            self.refresh_rows();
                        }
                        if want {
                            self.want_arrived(i, &key);
                        }
                        self.synced_arrived(i, &key);
                    }
                    Event::Searched { words, hits } => {
                        if shown {
                            self.catalog_found(&words, hits);
                        }
                    }
                    Event::TracksFailed { key, error } => {
                        if let Some(words) = key.strip_prefix(spotify::SEARCH) {
                            let words = words.to_string();
                            if shown {
                                self.catalog_failed(&words, &error);
                            }
                            let st = &mut self.streams[i];
                            st.state.loading.remove(&key);
                            st.state.errors.insert(key.clone(), error);
                            if shown && self.current_playlist() == Some(key.as_str()) {
                                self.refresh_rows();
                            }
                            continue;
                        }
                        st.state.loading.remove(&key);
                        if st.state.tracks.contains_key(&key) {
                            // The tracks from last time stay.
                            st.status = tr!("Couldn't refresh this playlist: {}", error);
                        } else {
                            st.state.errors.insert(key.clone(), error);
                        }
                        if shown && self.current_playlist() == Some(key.as_str()) {
                            self.refresh_rows();
                        }
                    }
                    Event::Found(found) => self.found_placed(i, found),
                    Event::Exported {
                        list,
                        url,
                        added,
                        missing,
                    } => self.exported(list, &url, added, &missing),
                    Event::ExportFailed { list, error } => {
                        self.export_status(list, tr!("Couldn't export to Spotify: {}", error))
                    }
                    Event::Disconnected => {
                        st.state = StreamState::default();
                        crate::stream_cache::remove(st.id);
                        st.user.clear();
                        st.status.clear();
                        self.rebuild_stream_tree(source);
                        if shown {
                            self.refresh_tree();
                            self.refresh_rows();
                        }
                    }
                }
                if shown {
                    self.show_stream();
                }
            }
        }
    }
}

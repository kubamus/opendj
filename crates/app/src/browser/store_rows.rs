//! Picking a source, and the stores' tree, search and rows.

use super::*;
use opendj_i18n::{tr, tr_str};

impl Browser {
    /// Shows the tree of the source picked in the rail. Sources without a
    /// tree of their own keep the current one underneath their placeholder.
    pub(super) fn select_source(&mut self, source: i32) {
        let usable = match source {
            COLLECTION | FILES | ALBUMS | MIXED_SETS | INSTRUMENTS => true,
            SPOTIFY | TIDAL | APPLE_MUSIC | SOUNDCLOUD | MIXCLOUD => STREAMING_ENABLED,
            STORES => STORES_ENABLED,
            _ => false,
        };
        if source == COLLECTION && self.tree == COLLECTION && self.health_view {
            return self.show_health(false);
        }
        if !usable || source == self.tree {
            return;
        }
        self.park_view();
        // Health's checks aren't kept: the collection comes back as itself.
        if self.tree == COLLECTION && self.health_view {
            self.health_view = false;
            self.collection_stale = true;
            self.nodes.clear();
            self.current_node = 0;
        }
        let leaving = Parked {
            nodes: std::mem::take(&mut self.nodes),
            current: self.current_node,
            sort: (self.sort_column, self.ascending),
        };
        self.parked.insert(self.tree, leaving);
        // Spotify playlists and store results start in their own order.
        let back = self.parked.remove(&source).unwrap_or(Parked {
            nodes: Vec::new(),
            current: 0,
            sort: (-1, true),
        });
        self.tree = source;
        (self.nodes, self.current_node) = (back.nodes, back.current);
        (self.sort_column, self.ascending) = back.sort;
        match source {
            FILES => self.rebuild_files_tree(),
            ALBUMS | MIXED_SETS => self.rebuild_folder_tree(source),
            SPOTIFY | TIDAL | APPLE_MUSIC | SOUNDCLOUD | MIXCLOUD => {
                self.rebuild_stream_tree(source)
            }
            STORES => self.rebuild_stores_tree(),
            _ => {}
        }
        if let Some(app) = self.app.upgrade() {
            app.set_current_track(-1);
            app.global::<StoreUi>().set_source(source);
        }
        self.show_stream();
        if source == COLLECTION && self.collection_stale {
            self.collection_stale = false;
            self.reload_tree(None);
        }
        self.album_back = None;
        self.refresh_tree();
        self.refresh_rows();
        self.refresh_album_ui();
        self.fetch_current_playlist();
        if is_stores(source) && self.store.query != self.search {
            self.search_stores(StoreQuery::text(&self.search.clone()));
        }
    }

    /// Shows Library Health's checks in the collection's place (`on`),
    /// or the collection again.
    pub(super) fn show_health(&mut self, on: bool) {
        if self.tree != COLLECTION {
            if !on {
                return;
            }
            self.select_source(COLLECTION);
        }
        if self.history_tab {
            self.show_history(false);
        }
        if self.health_view == on {
            return;
        }
        self.park_view();
        self.health_view = on;
        self.nodes.clear();
        self.current_node = 0;
        self.close_cleanup();
        self.health_status.clear();
        self.reload_tree(None);
        if let Some(app) = self.app.upgrade() {
            app.set_current_track(-1);
        }
        self.fetch_current_playlist();
    }

    /// The stores tree: Bandcamp, the other stores (together and each),
    /// then the wanted list.
    pub(super) fn rebuild_stores_tree(&mut self) {
        let stores = &self.store.stores.stores;
        let node = |i: usize| {
            let s = &stores[i];
            let kind = if s.name == "Bandcamp" {
                KIND_BANDCAMP
            } else {
                KIND_LIST
            };
            Node::new(s.name.clone(), 0, kind, Contents::Store(Some(i)))
        };
        let (bandcamp, others): (Vec<usize>, Vec<usize>) =
            (0..stores.len()).partition(|&i| stores[i].name == "Bandcamp");
        let mut nodes: Vec<Node> = bandcamp.into_iter().map(node).collect();
        if !others.is_empty() {
            nodes.push(Node::new("All other stores", 0, 0, Contents::OtherStores));
            nodes.extend(others.into_iter().map(node));
        }
        nodes.push(Node::new("Wanted", 0, KIND_WANTED, Contents::Wanted));
        self.current_node = self.current_node.min(nodes.len() - 1);
        self.nodes = nodes;
        self.store.wanted = self
            .db
            .as_ref()
            .and_then(|db| db.wanted().ok())
            .unwrap_or_default();
    }

    /// Asks the stores, unless they're already answering this.
    pub(super) fn search_stores(&mut self, query: StoreQuery) {
        if query.text == self.store.query && self.store.generation > 0 {
            return;
        }
        self.store.query = query.text.clone();
        self.store.download.clear();
        self.store.answers = vec![None; self.store.stores.stores.len()];
        self.store.generation = self.store.stores.search(query);
    }

    /// "Find in stores" on a track: show the stores, searching for it.
    pub(super) fn find_in_stores(&mut self, row: usize) {
        let Some(&Some(id)) = self.rows.get(row) else {
            return;
        };
        let t = self.library[id].clone();
        let query = StoreQuery::track(&t.artist, &t.title);
        self.search = query.text.clone();
        if let Some(app) = self.app.upgrade() {
            app.global::<StoreUi>()
                .set_search_text(query.text.clone().into());
        }
        self.store.query.clear();
        self.store.generation = 0;
        if is_stores(self.tree) {
            self.search_stores(query);
            self.refresh_rows();
        } else {
            self.search_stores(query);
            self.select_source(STORES);
        }
    }

    /// Whether the list shows store rows: the stores' results, or the
    /// wanted list wherever it is.
    pub(super) fn shows_store_rows(&self) -> bool {
        is_stores(self.tree) || self.shows_wanted() || self.shows_quarantine()
    }

    /// A store row's button: open its page (and remember the track as
    /// wanted), open a store's search page, or download into the inbox.
    pub(super) fn activate_store_row(&mut self, row: usize) {
        let Some(r) = self.store.rows.get(row).cloned() else {
            return;
        };
        match r {
            StoreRow::Item(store, item) => {
                if let Some(url) = &item.page_url {
                    buy::open_page(url);
                    if item.kind == ItemKind::Track {
                        if let Some(db) = &self.db {
                            let _ = db.add_wanted(&item.store, &item.artist, &item.title, url);
                            self.store.wanted = db.wanted().unwrap_or_default();
                        }
                    }
                } else if item.download.is_some() {
                    match &self.inbox.dir {
                        Some(dir) => self.store.stores.download(store, item, dir.clone()),
                        None => {
                            self.store.download = tr!("There's no inbox folder to download into.")
                        }
                    }
                }
            }
            StoreRow::Link(_, url) => {
                open_in_browser(&url);
            }
            StoreRow::Wanted(w) => {
                open_in_browser(&w.page_url);
            }
            StoreRow::Removed(r) => return self.bring_back_removed(&[r.id]),
        }
        self.refresh_rows();
    }

    /// Takes in what the stores and the inbox have done. Called every frame.
    pub fn poll_stores(&mut self, app: &AppWindow) {
        let mut changed = false;
        for event in self.store.stores.poll() {
            match event {
                stores::Event::Results {
                    generation,
                    store,
                    items,
                    error,
                    link,
                } if generation == self.store.generation => {
                    if let Some(a) = self.store.answers.get_mut(store) {
                        *a = Some((items, error, link));
                        changed = true;
                    }
                }
                stores::Event::Results { .. } => {}
                stores::Event::Download(message) => {
                    self.store.download = message;
                    changed = true;
                }
            }
        }
        self.poll_buy();
        for event in self.inbox.poll() {
            match event {
                crate::inbox::Event::Status(s) => {
                    app.global::<StoreUi>().set_inbox_status(s.into())
                }
                crate::inbox::Event::Imported(track) => self.add_imported(*track),
            }
        }
        if changed && self.shows_store_rows() {
            self.refresh_rows();
        }
    }

    /// A track the inbox added to the library joins the list in memory.
    pub fn add_imported(&mut self, track: Track) {
        if self.index_of.contains_key(&track.id) {
            return;
        }
        // A file shown in Files makes way for the collection's copy.
        if let Some(i) = file_path(&track).and_then(|p| self.path_index.get(p).copied()) {
            if is_browsed(&self.library[i]) {
                self.index_of.remove(&self.library[i].id);
                self.index_of.insert(track.id, i);
                self.indexed[i] = Indexed::new(&track);
                self.library[i] = Arc::new(track);
                self.collection_stale = true;
                return;
            }
        }
        // Read its row back so it has everything the library knows.
        self.push_track(track);
        if let Some(db) = &self.db {
            self.store.wanted = db.wanted().unwrap_or_default();
        }
        if self.tree == COLLECTION {
            self.reload_tree(None);
        } else {
            self.collection_stale = true;
            if is_stores(self.tree) {
                self.refresh_rows();
            }
        }
    }

    /// The list while the stores are shown: the selected store's results
    /// (or all of them), with links to each store's own search.
    pub(super) fn refresh_store_rows(&mut self) {
        let ids = self.columns.ids();
        let selected = self
            .nodes
            .get(self.current_node)
            .map(|n| n.contents.clone());
        let mut rows = Vec::new();
        let mut notice = String::new();
        let mut summary = String::new();
        match selected {
            Some(Contents::Wanted) => {
                if let Some(db) = &self.db {
                    self.store.wanted = db.wanted().unwrap_or_default();
                }
                // A streamed track whose file has since come into the
                // collection some other way isn't wanted any more.
                // Under Collection, the search box narrows the list.
                let needle = if self.tree == COLLECTION {
                    query::fold(&self.search)
                } else {
                    String::new()
                };
                let have: HashSet<(String, String)> = self
                    .library
                    .iter()
                    .filter(|t| !is_browsed(t))
                    .map(|t| (spotify::normalize(&t.artist), spotify::normalize(&t.title)))
                    .collect();
                let mut shown: Vec<_> = self
                    .store
                    .wanted
                    .iter()
                    .filter(|w| {
                        let (artist, title) =
                            (spotify::normalize(&w.artist), spotify::normalize(&w.title));
                        // Untagged files named "Artist - Title" count too.
                        !have.contains(&(artist.clone(), title.clone()))
                            && !have.contains(&(String::new(), artist + &title))
                    })
                    .filter(|w| {
                        needle.is_empty()
                            || [&w.artist, &w.title, &w.store]
                                .iter()
                                .any(|t| query::fold(t).contains(&needle))
                    })
                    .cloned()
                    .collect();
                let (column, ascending) = self.wanted_sort;
                wanted::sort(&mut shown, column, ascending);
                rows.extend(shown.into_iter().map(StoreRow::Wanted));
                if rows.is_empty() && !needle.is_empty() {
                    notice = tr!("Nothing on the Wanted list matches.");
                } else if rows.is_empty() {
                    notice = tr!("Tracks you click Buy on, or Add to Wanted on a streaming service, wait here until your library has them.");
                }
            }
            Some(Contents::Quarantine) => {
                let needle = query::fold(&self.search);
                let removed = self
                    .db
                    .as_ref()
                    .and_then(|db| db.removed_tracks().ok())
                    .unwrap_or_default();
                rows.extend(
                    removed
                        .into_iter()
                        .filter(|r| {
                            needle.is_empty()
                                || [&r.artist, &r.title]
                                    .iter()
                                    .any(|t| query::fold(t).contains(&needle))
                        })
                        .map(StoreRow::Removed),
                );
                if rows.is_empty() && !needle.is_empty() {
                    notice = tr!("Nothing in quarantine matches.");
                } else if rows.is_empty() {
                    notice = tr!("Nothing here: tracks you merge, quarantine or remove from your library wait here until you bring them back.");
                }
            }
            Some(which @ (Contents::Store(_) | Contents::OtherStores)) => {
                let bandcamp = self
                    .store
                    .stores
                    .stores
                    .iter()
                    .position(|s| s.name == "Bandcamp");
                let shown = |i: usize| match &which {
                    Contents::Store(w) => w.is_none_or(|w| w == i),
                    _ => Some(i) != bandcamp,
                };
                let mut errors = Vec::new();
                let mut waiting = false;
                for (i, a) in self
                    .store
                    .answers
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| shown(*i))
                {
                    match a {
                        Some((items, error, _)) => {
                            rows.extend(items.iter().cloned().map(|it| StoreRow::Item(i, it)));
                            if let Some(e) = error {
                                errors.push(e.clone());
                            }
                        }
                        None => waiting = true,
                    }
                }
                // Each store's own search page, after the results.
                for (i, a) in self
                    .store
                    .answers
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| shown(*i))
                {
                    if let Some((_, _, Some(link))) = a {
                        rows.push(StoreRow::Link(i, link.clone()));
                    }
                }
                if self.store.query.is_empty() {
                    notice = tr!("Search the stores above, or right-click a track in your library and choose Find in stores.");
                } else if rows.is_empty() && waiting {
                    notice = tr_str!("Searching…").into();
                } else if rows.is_empty() {
                    notice = errors
                        .first()
                        .cloned()
                        .unwrap_or_else(|| tr_str!("Nothing found.").into());
                }
                summary = match (waiting && !rows.is_empty(), errors.first()) {
                    (true, _) => tr_str!("Searching…").into(),
                    (false, Some(e)) if !rows.is_empty() => e.clone(),
                    _ => String::new(),
                };
            }
            _ => {}
        }
        if !self.store.download.is_empty() {
            summary = self.store.download.clone();
        }
        let names: Vec<String> = self
            .store
            .stores
            .stores
            .iter()
            .map(|s| s.name.clone())
            .collect();
        let quarantine = opendj_library::dupes::quarantine_root(&self.folders);
        let list: Vec<TrackRow> = rows
            .iter()
            .map(|r| {
                let (title, artist, detail, duration, action) = match r {
                    StoreRow::Item(i, it) => (
                        it.title.clone(),
                        it.artist.clone(),
                        [names[*i].as_str(), &it.release, &it.price]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · "),
                        it.duration,
                        if it.download.is_some() {
                            tr_str!("Get")
                        } else if it.kind == ItemKind::Track {
                            tr_str!("Buy")
                        } else {
                            tr_str!("Open")
                        },
                    ),
                    StoreRow::Link(i, _) => (
                        tr!("Search {} for “{}”", names[*i], self.store.query),
                        String::new(),
                        names[*i].clone(),
                        0.0,
                        tr_str!("Search"),
                    ),
                    StoreRow::Wanted(w) => (
                        w.title.clone(),
                        w.artist.clone(),
                        self.wanted_detail(w),
                        w.duration,
                        tr_str!("Buy"),
                    ),
                    StoreRow::Removed(r) => (
                        r.title.clone(),
                        r.artist.clone(),
                        health::removed_detail(r, quarantine.as_deref()),
                        r.duration,
                        tr_str!("Bring back"),
                    ),
                };
                let row = TrackRow {
                    title: title.into(),
                    artist: artist.into(),
                    genre: detail.into(),
                    length: if duration > 0.0 {
                        short_time(duration)
                    } else {
                        SharedString::new()
                    },
                    deck: -1,
                    available: false,
                    action: action.into(),
                    ..Default::default()
                };
                // On the Quarantine page: where the file is, and the fix.
                let prep = match r {
                    StoreRow::Removed(_) => columns::PrepFacts {
                        problem: row.genre.to_string(),
                        fix: tr!("Bring back"),
                        ..Default::default()
                    },
                    _ => Default::default(),
                };
                TrackRow {
                    cells: columns::row_cells(&ids, &row, None, None, Default::default(), prep),
                    ..row
                }
            })
            .collect();
        self.store.rows = rows;
        self.rows = vec![None; self.store.rows.len()];
        self.clear_picks();
        if let Some(app) = self.app.upgrade() {
            let current = app.get_current_track();
            app.set_folder_duration(summary.into());
            app.set_list_notice(notice.into());
            self.list.set_vec(list);
            app.set_tracks(ModelRc::from(self.list.clone()));
            if self.shows_wanted() {
                app.set_sort_column(self.wanted_sort.0);
                app.set_sort_ascending(self.wanted_sort.1);
            } else {
                app.set_sort_column(-1);
            }
            if current >= self.rows.len() as i32 {
                app.set_current_track(-1);
            }
        }
    }
}

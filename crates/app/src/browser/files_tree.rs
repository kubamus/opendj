//! The Files source: folder tree, pins, listing a folder, and taking
//! browsed or cached files into the library.

use super::*;
use opendj_i18n::tr;

impl Browser {
    /// Lists the Spotify playlists as tree nodes, keeping the selection.
    /// Builds the Files tree afresh (drives come and go, pins change),
    /// keeping the folders that were open and the one selected. The first
    /// time, it opens the folder used last, or the music folder.
    pub(super) fn rebuild_files_tree(&mut self) {
        let open: HashSet<PathBuf> = self
            .nodes
            .iter()
            .filter(|n| n.expanded && !n.lazy)
            .filter_map(|n| n.path().map(Path::to_path_buf))
            .collect();
        let selected = match self.nodes.get(self.current_node).and_then(Node::path) {
            Some(p) => Some(p.to_path_buf()),
            None if self.nodes.is_empty() => files::last_folder(),
            None => None,
        };
        let mut nodes = files_tree(&open);
        let at = selected
            .and_then(|p| {
                nodes
                    .iter()
                    .position(|n| n.path() == Some(&p))
                    .or_else(|| reveal_dir(&mut nodes, &p))
            })
            .or_else(|| {
                nodes
                    .iter()
                    .position(|n| n.name == "Music" && n.kind == KIND_FOLDER)
            })
            .unwrap_or(0);
        self.nodes = nodes;
        self.current_node = at;
        // Opening the tree down to it shows the folder on screen.
        let mut i = at;
        while let Some(parent) = (0..i)
            .rev()
            .find(|&j| self.nodes[j].depth < self.nodes[i].depth)
        {
            self.nodes[parent].expanded = true;
            i = parent;
        }
    }

    /// The folder at a row of the Files tree.
    pub(super) fn dir_at(&self, row: usize) -> Option<PathBuf> {
        let n = self.nodes.get(*self.visible_nodes.get(row)?)?;
        n.path().map(Path::to_path_buf)
    }

    /// Pins a folder to the top of the Files tree, or unpins it.
    pub(super) fn toggle_pin(&mut self, row: usize) {
        let Some(&n) = self.visible_nodes.get(row) else {
            return;
        };
        let Some(path) = self.nodes[n].path().map(Path::to_path_buf) else {
            return;
        };
        let mut pinned = files::pinned();
        if self.nodes[n].kind == KIND_PINNED {
            pinned.retain(|p| *p != path);
        } else if !pinned.contains(&path) {
            pinned.push(path);
        }
        files::set_pinned(&pinned);
        self.rebuild_files_tree();
        self.refresh_tree();
    }

    pub(super) fn set_files_status(&self, text: String) {
        if let Some(app) = self.app.upgrade() {
            app.global::<FilesUi>().set_status(text.into());
        }
    }

    /// Starts listing the folder selected in Files, unless it's listed.
    pub(super) fn list_current_dir(&mut self) {
        if self.tree != FILES {
            return;
        }
        let Some(dir) = self.nodes.get(self.current_node).and_then(Node::path) else {
            return;
        };
        if self.files.dir.as_deref() == Some(dir) {
            return;
        }
        let dir = dir.to_path_buf();
        files::set_last_folder(&dir);
        self.files.generation = self.files.reader.list(&dir, self.files.recursive);
        self.files.dir = Some(dir);
        self.files.paths.clear();
        self.files.reading = true;
        self.refresh_rows();
    }

    /// Takes in folder listings and tags read for Files, and folders being
    /// added to the collection. Called every frame.
    pub fn poll_files(&mut self) {
        let mut changed = false;
        for found in self.files.reader.poll() {
            match found {
                Found::Listed { generation, paths } => {
                    if generation == self.files.generation {
                        self.files.paths = paths;
                        changed = true;
                    }
                }
                Found::Read {
                    generation,
                    tracks,
                    done,
                } => {
                    for t in tracks {
                        self.add_browsed(t);
                    }
                    if generation == self.files.generation {
                        changed = true;
                        if done {
                            self.files.reading = false;
                        }
                    }
                }
                Found::ToAdd {
                    known,
                    tracks,
                    done,
                } => {
                    let mut adding: Vec<usize> = known
                        .iter()
                        .filter_map(|p| self.path_index.get(p).copied())
                        .collect();
                    adding.extend(tracks.into_iter().filter_map(|t| self.add_browsed(t)));
                    let added = self.adopt(&adding);
                    self.files.added += added;
                    if done {
                        let n = std::mem::take(&mut self.files.added);
                        self.set_files_status(match n {
                            0 => tr!("Everything there is in the library already."),
                            1 => tr!("Added 1 track to the library."),
                            n => tr!("Added {} tracks to the library.", n),
                        });
                    }
                    changed = true;
                }
            }
        }
        if changed && self.tree == FILES {
            self.refresh_rows();
        }
    }

    /// Plays a file in the preview player while a source downloads it, or
    /// stops it.
    pub fn preview_download(&self, action: crate::sources::PreviewAction) {
        match action {
            crate::sources::PreviewAction::Play(path, size) => {
                self.engine.preview_download(path, size)
            }
            crate::sources::PreviewAction::Stop => self.engine.preview(None, false),
        }
    }

    /// Loads a file from a music server's cache onto a deck that isn't
    /// playing (deck A first), without it joining the collection: it stays
    /// a file shown, as in Files, until the DJ adds it.
    /// Whether an add-on plays the streamed track at `link`.
    pub(super) fn plays_link(&self, link: &str) -> bool {
        let host = link
            .split_once("://")
            .and_then(|(_, rest)| rest.split(['/', '?', '#']).next())
            .unwrap_or_default();
        !host.is_empty() && self.play_sites.contains(&host)
    }

    pub fn load_cached(&mut self, path: &Path) {
        let index = match self.path_index.get(path) {
            Some(&i) => Some(i),
            None => self.add_browsed(read_track(0, path)),
        };
        if let Some(i) = index {
            self.load_to_free_deck(i);
        }
    }

    /// Keeps a file read for Files that the collection doesn't have, with
    /// an id of its own. Returns where it is in `library`.
    pub(super) fn add_browsed(&mut self, mut t: Track) -> Option<usize> {
        let path = file_path(&t)?.to_path_buf();
        if let Some(&i) = self.path_index.get(&path) {
            return Some(i);
        }
        t.id = self.files.next_id;
        self.files.next_id += 1;
        Some(self.push_track(t))
    }

    /// Appends a track to `library` and its indexes; returns its index.
    pub(super) fn push_track(&mut self, t: Track) -> usize {
        let index = self.library.len();
        self.index_of.insert(t.id, index);
        if let Some(p) = file_path(&t) {
            self.path_index.insert(p.to_path_buf(), index);
        }
        self.indexed.push(Indexed::new(&t));
        self.library.push(Arc::new(t));
        index
    }

    /// Adds files shown in Files (by index into `library`) to the
    /// collection, as loading, rating or listing them does. Returns how
    /// many joined it.
    pub(super) fn adopt(&mut self, indices: &[usize]) -> usize {
        let mut pick: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|&i| self.library.get(i).is_some_and(|t| is_browsed(t)))
            .collect();
        pick.sort_unstable();
        pick.dedup();
        let Some(db) = &mut self.db else { return 0 };
        if pick.is_empty() {
            return 0;
        }
        let tracks: Vec<Track> = pick.iter().map(|&i| (*self.library[i]).clone()).collect();
        let added = match db.add_files(&tracks) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("can't add to the library: {e}");
                return 0;
            }
        };
        let mut known = self.files.reader.collection.write().ok();
        for (&i, t) in pick.iter().zip(added) {
            self.index_of.remove(&self.library[i].id);
            self.index_of.insert(t.id, i);
            if let (Some(k), Some(p)) = (known.as_mut(), file_path(&t)) {
                k.insert(p.to_path_buf());
            }
            self.library[i] = Arc::new(t);
        }
        drop(known);
        self.collection_stale = true;
        pick.len()
    }
}

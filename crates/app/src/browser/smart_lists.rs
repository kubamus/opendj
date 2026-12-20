//! Saved searches and smart lists: start, copy and edit their rules.

use super::*;

impl Browser {
    /// Saves a search as a smart list at the top level (under "Smart
    /// Lists"), named after the search, and selects it. Returns its row.
    pub(super) fn save_search(&mut self, text: &str) -> i32 {
        let text = query::and_text(text.trim(), &self.filter.saved_text());
        if text.is_empty() || !self.saved() || self.tree != COLLECTION || self.history_tab {
            return -1;
        }
        let Some(db) = &self.db else { return -1 };
        let name: String = text.chars().take(40).collect();
        match db.create_smart_list(&name, None, &text) {
            Ok(id) => {
                self.search.clear();
                self.filter.clear_all();
                self.refresh_filter_ui();
                self.reload_tree(Some(id));
                self.visible_nodes
                    .iter()
                    .position(|&n| n == self.current_node)
                    .map_or(-1, |p| p as i32)
            }
            Err(e) => {
                eprintln!("can't save the smart list: {e}");
                -1
            }
        }
    }

    /// Starts a smart playlist from the + on Playlists: shows the whole
    /// collection with the search and filters cleared and the filter bar
    /// on, so the DJ picks filters and saves them as the smart list.
    pub(super) fn start_smart_list(&mut self) {
        if !self.saved() || self.tree != COLLECTION || self.history_tab {
            return;
        }
        if let Some(n) = self
            .nodes
            .iter()
            .position(|n| matches!(n.contents, Contents::All))
        {
            self.current_node = n;
        }
        self.sync_rules();
        self.health_status.clear();
        self.close_cleanup();
        self.search.clear();
        self.filter.clear_all();
        if let Some(app) = self.app.upgrade() {
            app.set_current_track(-1);
            app.global::<crate::StoreUi>()
                .set_search_text(SharedString::new());
            app.global::<crate::FilterUi>().set_shown(true);
        }
        self.refresh_tree();
        self.refresh_filter_ui();
        self.refresh_rows();
    }

    /// Copies the smart list at `row` of the tree beside it: as another
    /// smart list with its rules and limit, or (`fixed`) as a playlist of
    /// the tracks it has now. Returns the copy's row, to name it.
    pub(super) fn copy_smart_list(&mut self, row: usize, fixed: bool) -> i32 {
        let Some(&i) = self.visible_nodes.get(row) else {
            return -1;
        };
        let n = &self.nodes[i];
        let (Contents::Query(q), Some(id)) = (&n.contents, n.playlist) else {
            return -1;
        };
        let Some(parent) = self
            .db
            .as_ref()
            .and_then(|db| db.playlists().ok())
            .and_then(|all| all.into_iter().find(|p| p.id == id))
            .map(|p| p.parent)
        else {
            return -1;
        };
        let taken: Vec<&str> = self
            .nodes
            .iter()
            .filter(|n| n.playlist.is_some())
            .map(|n| n.name.as_str())
            .collect();
        let name = untaken_name(&format!("{} copy", n.name), &taken);
        let tracks: Vec<usize> = if fixed {
            self.smart_tracks(i, q)
                .into_iter()
                .map(|t| self.library[t].id)
                .collect()
        } else {
            Vec::new()
        };
        let limit = self.smart_limits.get(&id).copied();
        let q = q.clone();
        let Some(db) = &mut self.db else { return -1 };
        let made = if fixed {
            match parent {
                Some(p) => db.create_playlist(&name, Some(p), PlaylistKind::List),
                None => db.create_top_playlist(&name),
            }
            .and_then(|copy| db.add_to_playlist(copy, &tracks).map(|_| copy))
        } else {
            db.create_smart_list(&name, parent, &q)
                .and_then(|copy| db.set_limit(copy, limit).map(|_| copy))
        };
        match made {
            Ok(copy) => {
                self.reload_tree(Some(copy));
                self.visible_nodes
                    .iter()
                    .position(|&n| n == self.current_node)
                    .map_or(-1, |p| p as i32)
            }
            Err(e) => {
                eprintln!("can't copy the smart list: {e}");
                -1
            }
        }
    }

    /// The search of the smart list at `row` of the tree.
    pub(super) fn rule_at(&self, row: usize) -> String {
        match self.visible_nodes.get(row).and_then(|&n| self.nodes.get(n)) {
            Some(Node {
                contents: Contents::Query(q),
                ..
            }) => q.clone(),
            _ => String::new(),
        }
    }

    pub(super) fn set_rule(&mut self, row: usize, text: &str) {
        let (Some(id), Some(db)) = (self.playlist_at(row), &self.db) else {
            return;
        };
        if let Err(e) = db.set_query(id, text) {
            eprintln!("can't change the smart list: {e}");
        }
        self.reload_tree(None);
    }
}

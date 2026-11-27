use super::*;

impl Settings {
    // A state text, or None when it was never stored.
    pub(crate) fn state_text(&self, key: &str) -> Option<&str> {
        self.state.get(key).and_then(|v| v.as_str())
    }

    // A state flag, or None when it was never stored (the UI reads it; only tests need it here).
    #[cfg(test)]
    pub(crate) fn state_flag(&self, key: &str) -> Option<bool> {
        self.state.get(key).and_then(|v| v.as_bool())
    }

    pub(crate) fn has_removed_ui_values(&self) -> bool {
        removed_ui_value_keys().iter().any(|k| self.ui_values.contains_key(*k))
            || removed_ui_flag_keys().iter().any(|k| self.ui_flags.contains_key(*k))
            || removed_ui_text_keys().iter().any(|k| self.ui_texts.contains_key(*k))
    }

    // Brings a loaded or imported settings value to the current shape: one-time key moves, the
    // removal of retired keys, and a view list that always has at least one valid view.
    pub(crate) fn migrate(&mut self) {
        // Saved searches and recent searches became one list: a saved search is now a pinned
        // one (query, tag keys, sort; the name is gone). The stored order is oldest first, pins are
        // newest first, so it is reversed. Identity is the trimmed lowercase query plus the sorted
        // tag keys; an empty entry (no query, no tags) and a twin are skipped, at most ten are
        // kept. Pins already stored are never touched. Runs while the old list is stored and
        // the removal below drops it, so it happens once. Pins are only visible with the recent
        // searches switched on, so that switch comes on unless saved searches were switched off.
        if let Some(raw) = self.ui_texts.get("savedSearches") {
            if !self.ui_texts.contains_key("pinnedSearches") && !self.state.contains_key("pinnedSearches") {
                if let Ok(old) = serde_json::from_str::<Vec<serde_json::Value>>(raw) {
                    let mut seen: Vec<String> = Vec::new();
                    let mut pins: Vec<serde_json::Value> = Vec::new();
                    for e in old.iter().rev() {
                        let query = e.get("query").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                        let mut tags: Vec<String> = e
                            .get("tags")
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|t| t.as_str()).map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect())
                            .unwrap_or_default();
                        tags.sort();
                        tags.dedup();
                        if query.is_empty() && tags.is_empty() {
                            continue;
                        }
                        let key = format!("{}\u{0}{}", query.to_lowercase(), tags.join(","));
                        if seen.contains(&key) || pins.len() >= 10 {
                            continue;
                        }
                        seen.push(key);
                        let sort = e.get("sort").and_then(|v| v.as_str()).unwrap_or("");
                        pins.push(serde_json::json!({ "query": query, "tags": tags, "sort": sort }));
                    }
                    if !pins.is_empty() {
                        self.ui_texts.insert("pinnedSearches".into(), serde_json::Value::Array(pins).to_string());
                        if self.ui_flags.get("searchSuggest") == Some(&false) && self.ui_flags.get("savedSearches") != Some(&false) {
                            self.ui_flags.insert("searchSuggest".into(), true);
                        }
                    }
                }
            }
        }
        // The copy history used to be grouped by prompt unless its switch was off; the switch is
        // gone and the history sort field took its place with newest first as the default. A store
        // from before that keeps its grouping once, unless a sort other than the old "recent" was
        // picked (the old select stored "recent", which the grouping covered on its own). Runs
        // before the removal below drops the old flag.
        if !self.history_sort_seeded {
            let sort = self.ui_texts.get("journalSort").map(String::as_str);
            if self.ui_flags.get("historyGrouped") != Some(&false) && matches!(sort, None | Some("recent")) {
                self.ui_texts.insert("journalSort".into(), "grouped".into());
            }
            self.history_sort_seeded = true;
        }
        // The remembered use of the app used to sit among the settings. Rows already moved win.
        for k in STATE_FLAG_KEYS {
            if let Some(v) = self.ui_flags.remove(k) {
                self.state.entry(k.to_string()).or_insert(serde_json::Value::Bool(v));
            }
        }
        for k in STATE_TEXT_KEYS {
            // The `varDefaults` switch is an expert flag and stays where it is: only its text moves.
            if let Some(v) = self.ui_texts.remove(k) {
                self.state.entry(k.to_string()).or_insert(serde_json::Value::String(v));
            }
        }
        // A stored value of the wrong type would break a reader that trusts the kind.
        self.state.retain(|k, v| (is_state_flag_key(k) && v.is_boolean()) || (is_state_text_key(k) && v.is_string()));
        for k in removed_ui_value_keys() {
            self.ui_values.remove(*k);
        }
        for k in removed_ui_flag_keys() {
            self.ui_flags.remove(*k);
        }
        for k in removed_ui_text_keys() {
            self.ui_texts.remove(*k);
        }
        // The font list shrank to six: a stored font that is gone becomes the closest kept one.
        self.tile_font = match canonical_font(&self.tile_font).as_str() {
            "" => default_tile_font(),
            key => key.to_string(),
        };
        if !self.retention_defaults_v2 {
            for k in ["historyDays", "recordingRetentionDays"] {
                self.ui_values.entry(k.to_string()).or_insert(0.0);
            }
            self.retention_defaults_v2 = true;
        }
        if self.views.is_empty() {
            self.views.push(View {
                id: gen_id(),
                name: home_name(resolve_lang(&self.language)).to_string(),
                cols: default_cols(),
                rows: default_rows(),
                layouts: HashMap::new(),
                color: String::new(),
                members: Vec::new(),
                sync_ids: Vec::new(),
            });
        }
        // Every view arrives through here, including from an imported backup, so this is where the
        // ceilings the commands enforce must hold: a hand-edited backup with cols near u32::MAX
        // would make the grid renderer build billions of cells and the window never paint again.
        self.views.truncate(MAX_VIEWS);
        // A later view reusing an id would be deleted together with the first one.
        let mut seen_view_ids = std::collections::HashSet::new();
        for v in self.views.iter_mut() {
            while !seen_view_ids.insert(v.id.clone()) {
                v.id = gen_id();
            }
        }
        for v in self.views.iter_mut() {
            v.cols = v.cols.clamp(GRID_MIN, GRID_MAX);
            v.rows = v.rows.clamp(GRID_MIN, GRID_MAX);
            v.sync_ids.truncate(16);
            // One-time backfill for a view saved before membership tracking: derive membership from the
            // union of every saved grid size (current size first) instead of leaving it empty, which
            // would make every entry look hidden. Never runs once `members` is populated.
            if v.members.is_empty() {
                let current_key = grid_key(v.cols, v.rows);
                let mut sizes: Vec<&String> = v.layouts.keys().collect();
                sizes.sort_by_key(|k| if **k == current_key { 0 } else { 1 });
                let mut seen = std::collections::HashSet::new();
                for key in sizes {
                    if let Some(layout) = v.layouts.get(key) {
                        for id in layout.keys() {
                            if seen.insert(id.clone()) {
                                v.members.push(id.clone());
                            }
                        }
                    }
                }
            }
        }
        // A record whose tile is no longer in any view is stale.
        let views = &self.views;
        self.sync_file_cells.retain(|id, _| views.iter().any(|v| v.layouts.values().any(|m| m.contains_key(id))));
        if !self.views.iter().any(|v| v.id == self.active_view) {
            if let Some(first) = self.views.first() {
                self.active_view = first.id.clone();
            }
        }
        // Last, so values the steps above wrote are held to the same limits.
        clamp_ui_values(&mut self.ui_values);
    }

    pub(crate) fn active_index(&self) -> usize {
        self.views
            .iter()
            .position(|v| v.id == self.active_view)
            .unwrap_or(0)
    }

    pub(crate) fn active_view_mut(&mut self) -> &mut View {
        let i = self.active_index();
        &mut self.views[i]
    }
}

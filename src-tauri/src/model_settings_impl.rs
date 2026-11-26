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

    // Ensure at least one view exists; migrate legacy single-grid data.
    pub(crate) fn migrate(&mut self) {
        // An install that stored settings before the consent question existed
        // keeps exactly the update behaviour it had.
        if self.update_consent == UpdateConsent::Legacy {
            self.update_consent = if self.auto_update { UpdateConsent::Yes } else { UpdateConsent::No };
        }
        // Merges that read an old key run first, before the removal loops below.
        //
        // Five search-list caps merged into "searchListMax": the largest user-set value wins so no
        // one loses rows, and an unstored cap counts with its old default so lowering one cap does
        // not shrink the others. A stored 0 ("keep no recent searches") cannot be kept, since the
        // merged list has no off stop. A value already under the new key is never overwritten.
        if !self.ui_values.contains_key("searchListMax") {
            let caps: [(&str, f64); 5] = [
                ("searchRecentMax", 8.0),
                ("globalSearchLimit", 5.0),
                ("gsRecentMax", 5.0),
                ("launcherMaxResults", 8.0),
                ("trayMenuMax", 8.0),
            ];
            let stored_max = caps
                .iter()
                .filter_map(|(k, _)| ui_value_stored(self, k))
                .filter(|v| *v > 0.0)
                .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
            if let Some(stored) = stored_max {
                let largest = caps
                    .iter()
                    .filter(|(k, _)| !self.ui_values.contains_key(*k))
                    .fold(stored, |m, (_, def)| m.max(*def));
                self.ui_values.insert("searchListMax".into(), largest.clamp(3.0, 20.0));
            }
        }
        //
        // Tile lift on hover merged a highlight switch, a lift switch and a distance into one
        // distance ("hoverLift", 0 = off, default 0). An install with none of the old keys takes the
        // default; one with any of them keeps the lift it shows today (an unstored switch counts as
        // its old default, on). Runs only while an old switch is stored, so a later stored 0 survives
        // every launch.
        if self.ui_flags.contains_key("tileHoverLift") || self.ui_flags.contains_key("tileHover") {
            let on = self.ui_flags.get("tileHover") != Some(&false)
                && self.ui_flags.get("tileHoverLift") != Some(&false);
            if on {
                let v = ui_value_stored(self, "hoverLift").unwrap_or(1.0).max(1.0);
                self.ui_values.insert("hoverLift".into(), v);
            } else {
                self.ui_values.remove("hoverLift");
            }
        }
        // Three dim-until-hovered switches (tiles, media, top bar) and two opacity sliders merged
        // into one strength, "hoverDim". The strongest dim anyone had applies to all three. Never
        // overwrites a stored strength.
        if !self.ui_values.contains_key("hoverDim") {
            let mut s: f64 = 0.0;
            if self.ui_flags.get("tilesHoverDim") == Some(&true) {
                s = s.max(100.0 - ui_value_stored(self, "tilesHoverOpacity").unwrap_or(45.0));
            }
            if self.ui_flags.get("mediaHoverDim") == Some(&true) {
                s = s.max(100.0 - ui_value_stored(self, "mediaHoverOpacity").unwrap_or(80.0));
            }
            if self.ui_flags.get("toolbarHoverDim") == Some(&true) {
                s = s.max(50.0);
            }
            if s > 0.0 {
                self.ui_values.insert("hoverDim".into(), (s / 5.0).round() * 5.0);
            }
        }
        // The attachment preview size slider became three steps: a stored size of 4 KB or less
        // reads as "short", 20 KB or more as "long", anything between stays "medium" (no key). A
        // stored choice is never overwritten.
        if !self.ui_texts.contains_key("attachPreviewSize") {
            if let Some(kb) = ui_value_stored(self, "attachPreviewKb") {
                if kb <= 4.0 {
                    self.ui_texts.insert("attachPreviewSize".into(), "short".into());
                } else if kb >= 20.0 {
                    self.ui_texts.insert("attachPreviewSize".into(), "long".into());
                }
            }
        }
        // Seven look switches for tile text merged into one choice, "tileStyle". Combined styles
        // cannot be kept, so the first in this order wins. A stored choice is never overwritten.
        if !self.ui_texts.contains_key("tileStyle") {
            for (flag, style) in [
                ("boldTileNames", "bold"),
                ("uppercaseTiles", "uppercase"),
                ("monospaceTiles", "mono"),
                ("italicTiles", "italic"),
                ("tileTextShadow", "shadow"),
                ("compactTiles", "compact"),
                ("tileGradient", "gradient"),
            ] {
                if self.ui_flags.get(flag) == Some(&true) {
                    self.ui_texts.insert("tileStyle".into(), style.into());
                    break;
                }
            }
        }
        //
        // The favorites view merged "favView" and "favViewButton" (header star, on unless stored
        // false) into "favViewButton", off by default. It stays on exactly when it was visible
        // before: favView on and the star not hidden. Runs only while favView is stored, and removes
        // it, so it happens once.
        if let Some(on) = self.ui_flags.remove("favView") {
            let star = self.ui_flags.get("favViewButton") != Some(&false);
            if on && star {
                self.ui_flags.insert("favViewButton".into(), true);
            } else {
                self.ui_flags.remove("favViewButton");
            }
        }
        if !self.retention_defaults_v2 {
            for k in ["historyDays", "recordingRetentionDays"] {
                self.ui_values.entry(k.to_string()).or_insert(0.0);
            }
            self.retention_defaults_v2 = true;
        }
        // The screenshot editor's expert drawing defaults became the sizes each tool remembers. A
        // set value becomes that tool's starting size unless sizes are already remembered; values
        // outside a field's range are not carried.
        if !self.ui_texts.contains_key("snipToolSizes") {
            let mut sizes = serde_json::Map::new();
            let mut put = |old: &str, tool: &str, field: &str, scale: f64, lo: f64, hi: f64| {
                if let Some(v) = ui_value_stored(self, old) {
                    let v = v / scale;
                    if v.is_finite() && v >= lo && v <= hi {
                        let entry = sizes.entry(tool.to_string()).or_insert_with(|| serde_json::json!({}));
                        entry[field] = serde_json::json!(v);
                    }
                }
            };
            for (old, tool) in [
                ("snipPenPx", "pen"),
                ("snipMarkerPx", "marker"),
                ("snipLinePx", "line"),
                ("snipArrowPx", "arrow"),
                ("snipRectPx", "rect"),
                ("snipEllipsePx", "ellipse"),
                ("snipStepPx", "step"),
            ] {
                put(old, tool, "width", 1.0, 1.0, 80.0);
            }
            put("snipTextPx", "text", "fontPx", 1.0, 10.0, 96.0);
            put("snipTextOutlinePx", "text", "outlinePx", 1.0, 1.0, 12.0);
            put("snipPixelBlock", "pixelate", "blockPx", 1.0, 4.0, 64.0);
            put("snipSpotlightDim", "spotlight", "dim", 100.0, 0.1, 0.9);
            if !sizes.is_empty() {
                self.ui_texts.insert("snipToolSizes".into(), serde_json::Value::Object(sizes).to_string());
            }
        }
        // Grid folders and floating-button folders share one switch now. Folders stay on unless both
        // old switches were stored off, since switching them off hides the folders a user kept.
        if !self.ui_flags.contains_key("folders")
            && (self.ui_flags.contains_key("tileFolders") || self.ui_flags.contains_key("pillFolders"))
        {
            let both_off = self.ui_flags.get("tileFolders") == Some(&false)
                && self.ui_flags.get("pillFolders") == Some(&false);
            self.ui_flags.insert("folders".into(), !both_off);
        }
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
        // "Hide from screen capture" (on unless stored false) became "allow screenshots" (off unless
        // stored true). Anyone who had turned the hiding off keeps their screenshots.
        if let Some(hidden) = self.ui_flags.remove("captureExclusion") {
            if !hidden {
                self.ui_flags.insert(ALLOW_SCREENSHOT_KEY.to_string(), true);
            }
        }
        // Rewrite a stored "ai" theme (renamed "neon") so nobody's colours reset to "system".
        if self.theme == "ai" {
            self.theme = "neon".to_string();
        }
        for c in self.custom_themes.iter_mut() {
            if c.base == "ai" {
                c.base = "neon".to_string();
            }
        }
        // The Black & White theme was removed. It was a light one, so whoever used it (as the theme
        // or as a custom theme's base) gets Light, keeping the custom theme's own colours.
        if self.theme == "mono" {
            self.theme = "light".to_string();
        }
        for c in self.custom_themes.iter_mut() {
            if c.base == "mono" {
                c.base = "light".to_string();
            }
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

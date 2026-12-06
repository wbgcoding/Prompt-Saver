use super::*;

// ---------- Data model ----------

#[path = "model_prompt.rs"]
mod prompt;
pub(crate) use prompt::*;

#[path = "model_settings.rs"]
mod settings;
pub(crate) use settings::*;

#[path = "model_consts.rs"]
mod consts;
pub(crate) use consts::*;

#[path = "model_ui_values.rs"]
mod ui_values;
pub(crate) use ui_values::*;

#[path = "model_settings_impl.rs"]
mod settings_impl;
#[allow(unused_imports)]
pub(crate) use settings_impl::*;

// Whether an install is marked as having seen the first-run tour, so it is never sprung on
// an existing user. Mirrors seed_example_prompts' freshness check (prompts exist, or the
// example-seeding marker is set, which counts even after the examples were deleted). Pure
// rather than a Settings method so it is testable without a Store.
pub(crate) fn tour_should_be_marked_seen(has_prompts: bool, examples_seeded: bool) -> bool {
    has_prompts || examples_seeded
}

// Features that were on by default in earlier versions and are off for new installs. An
// existing install keeps what it had: the value is written once, never over a choice.
pub(crate) fn pin_legacy_flag_defaults(ui_flags: &mut HashMap<String, bool>) {
    ui_flags.entry("autoPaste".to_string()).or_insert(true);
}

// In-memory store, flushed to disk on mutations.
pub(crate) struct Store {
    pub(crate) prompts: Vec<Prompt>,
    // Kept under the store lock so a search sees the same committed rows as the library.
    pub(crate) search_index: std::cell::RefCell<crate::search_index::SearchIndex>,
    // Prompts the user deleted, kept whole (media and version history untouched) until a real
    // purge. Newest-deleted first, like the other "most recent on top" lists.
    pub(crate) trash: Vec<Prompt>,
    pub(crate) settings: Settings,
    // Set when db_load found encrypted prompt rows it could not decrypt (e.g. DPAPI failed
    // after a profile move or password reset). While true, save_prompts refuses to rewrite the
    // prompts table: those rows are missing from the in-memory list, so a write would delete
    // them as "gone". The raw data.db is snapshotted aside on detect.
    pub(crate) prompts_locked: bool,
    // What the prompts/trash tables already hold, so a save re-seals only rows that changed
    // (see WrittenRows). It sits under the same lock as the prompt list: a separate lock could
    // let one window update the map for a list another window is still writing. A RefCell, not a
    // Mutex, since it is a detail of the write path and every save_* takes a shared &Store.
    pub(crate) written: std::cell::RefCell<WrittenRows>,
}

impl Store {
    pub(crate) fn sync_search_index(&self) {
        self.search_index.borrow_mut().sync(&self.prompts);
    }

    // The sync after a committed save: only the rows that save wrote are hashed again.
    pub(crate) fn sync_search_index_delta(&self, delta: &crate::store::RowDelta) {
        self.search_index.borrow_mut().sync_delta(&self.prompts, &delta.changed, &delta.removed);
    }

    // The sync after a committed one-prompt save: nothing but that prompt is looked at.
    pub(crate) fn sync_search_index_change(&self, change: RowChange) {
        let mut index = self.search_index.borrow_mut();
        match change {
            RowChange::Trashed(id) => index.sync_one(&self.prompts, None, Some(id)),
            _ => index.sync_one(&self.prompts, change.row(self), None),
        }
    }

    // Void everything believed to be on disk, so the next save rewrites every row. The keys stay
    // (only the hashes go), so a row this process knew about is still deletable by the first
    // save. Mandatory wherever the tables change without going through write_rows: a wholesale
    // replacement of the prompt set, a swapped or restored data.db, a raw DELETE, a move to
    // another data folder.
    pub(crate) fn forget_written_rows(&self) {
        self.written.borrow_mut().invalidate_all();
    }

    // Keeps both folder lists valid against the current prompt list: call after every mutation
    // that can remove a prompt. Idempotent.
    pub(crate) fn normalize_folders(&mut self) {
        let ids: Vec<String> = self.prompts.iter().map(|p| p.id.clone()).collect();
        normalize_float_folders(&mut self.settings.float_folders, &ids);
        let view_ids: Vec<String> = self.settings.views.iter().map(|v| v.id.clone()).collect();
        normalize_tile_folders(&mut self.settings.tile_folders, &ids, &view_ids);
    }
}

pub(crate) type Db = Mutex<Store>;

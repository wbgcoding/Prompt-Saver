use super::*;

#[derive(Serialize, Deserialize, Clone, Copy)]
pub(crate) struct VideoPrefs {
    pub(crate) volume: u32, // 0..=100
    pub(crate) muted: bool,
    #[serde(rename = "loop")]
    pub(crate) looped: bool,
}

// A user-defined theme. It inherits every rule of `base` (one of the built-in
// themes) and overrides only the colour variables listed in `vars`.
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct CustomTheme {
    #[serde(default)]
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default = "default_custom_base")]
    pub(crate) base: String,
    #[serde(default)]
    pub(crate) vars: HashMap<String, String>,
}

pub(crate) fn default_custom_base() -> String {
    "light".to_string()
}

// The folder the delete marks below belong to, and the marks of folders used before.
#[derive(Serialize, Deserialize, Clone, Default)]
pub(crate) struct SyncFolderState {
    #[serde(default)]
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) others: Vec<SyncFolderMarks>,
    // When the sync last moved to this folder from another one; 0 while it never did.
    #[serde(default)]
    pub(crate) since: u64,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub(crate) struct SyncFolderMarks {
    #[serde(default)]
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) trash_marks: HashMap<String, u64>,
    #[serde(default)]
    pub(crate) unmarks: HashMap<String, (String, u64)>,
    #[serde(default)]
    pub(crate) tomb_seen: HashMap<String, (String, u64)>,
}

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Settings {
    #[serde(default = "default_theme")]
    pub(crate) theme: String,
    #[serde(default)]
    pub(crate) floating: HashMap<String, Pos>,
    // Per-floating-button size factor (1.0 = default).
    #[serde(default)]
    pub(crate) float_scale: HashMap<String, f64>,
    // Per-floating-button free size (logical px, width x height) from dragging an edge or
    // corner. Present = the pill opens at exactly this box; the S/M/L buttons clear it.
    #[serde(default)]
    pub(crate) float_size: HashMap<String, [f64; 2]>,
    // Pill folders. Kept while the feature is off, so turning it back on restores them.
    #[serde(default)]
    pub(crate) float_folders: Vec<FloatFolder>,
    // Per-prompt video player state (volume, mute, loop), grid and pill.
    #[serde(default)]
    pub(crate) video_prefs: HashMap<String, VideoPrefs>,
    #[serde(default)]
    pub(crate) window: Option<WindowGeom>,
    // The media manager window's last size and position (logical size, physical position).
    #[serde(default)]
    pub(crate) manager_window: Option<WindowGeom>,
    #[serde(default = "default_on")]
    pub(crate) minimize_to_tray: bool,
    // False for a store written before the 30/90-day retention defaults; migrate() pins such a
    // store to keep-forever once.
    #[serde(default)]
    pub(crate) retention_defaults_v2: bool,
    // False for a store written while the copy history defaulted to the grouped list; migrate()
    // carries that choice into the history sort once. A fresh install starts at true.
    #[serde(default)]
    pub(crate) history_sort_seeded: bool,
    #[serde(default)]
    pub(crate) autostart: bool,
    #[serde(default)]
    pub(crate) start_minimized: bool,
    // Keep the main window above all other windows (except while minimized).
    #[serde(default)]
    pub(crate) always_on_top: bool,
    // Global hotkey accelerator (e.g. "CommandOrControl+Shift+P"); empty = off.
    #[serde(default)]
    pub(crate) hotkey: String,
    // Global voice-dictation hotkey; empty = off. Validated like `hotkey` (see HotkeyOwner).
    #[serde(default)]
    pub(crate) voice_hotkey: String,
    // Global stop/pause hotkeys for a running recording, registered only while one is active
    // (see rearm_hotkeys). Unlike `hotkey`/`voice_hotkey` they ship with a default, since a
    // long-running capture needs a way out from the start.
    #[serde(default = "default_rec_stop_hotkey")]
    pub(crate) rec_stop_hotkey: String,
    #[serde(default = "default_rec_pause_hotkey")]
    pub(crate) rec_pause_hotkey: String,
    #[serde(default = "default_on")]
    pub(crate) auto_update: bool,
    // Whether the user allowed the automatic update check. A profile starts Unasked and
    // never goes online until answered.
    #[serde(default)]
    pub(crate) update_consent: UpdateConsent,
    // How far the one-time rewrites of stored content have run (see DATA_VERSION).
    // A stored settings blob without the key is at step 0.
    #[serde(default)]
    pub(crate) data_version: u32,
    // Update versions the user chose to skip: never offered again.
    #[serde(default)]
    pub(crate) skipped_versions: Vec<String>,
    // Highest app version the "what's new" list has already shown. Empty means
    // never shown (fresh install), see whats_new_check.
    #[serde(default)]
    pub(crate) last_seen_version: String,
    // Expert toggles: feature key -> enabled. A missing key means enabled, so
    // every feature is on by default and only explicit `false` disables it.
    #[serde(default)]
    pub(crate) ui_flags: HashMap<String, bool>,
    // Expert numeric tweaks: key -> value. A missing key uses the frontend default.
    #[serde(default)]
    pub(crate) ui_values: HashMap<String, f64>,
    // Expert string options (e.g. copy-feedback font). Missing key = default.
    #[serde(default)]
    pub(crate) ui_texts: HashMap<String, String>,
    // What the app remembers about its own use (searches, tour seen, panels left open, picked
    // colours): no setting. A settings export, import and reset leave it alone. Values are bools
    // (STATE_FLAG_KEYS) or strings (STATE_TEXT_KEYS).
    #[serde(default)]
    pub(crate) state: HashMap<String, serde_json::Value>,
    // Seeded once on a genuinely fresh install; never re-seeded after the user deletes everything.
    #[serde(default)]
    pub(crate) examples_seeded: bool,
    // Ids of the seeded example prompts, so "remove examples" finds exactly those.
    #[serde(default)]
    pub(crate) example_prompt_ids: Vec<String>,
    // Content fingerprint of each seeded example when it was created (example_seed_fingerprint).
    // "Remove examples" deletes only an id whose fingerprint still matches; an edited one is the
    // user's now. An id with no entry (installs seeded before this field existed) counts as
    // unchanged.
    #[serde(default)]
    pub(crate) example_prompt_seeds: HashMap<String, u64>,
    // Each entry is one group of prompt ids dismissed together as "not a duplicate", never
    // re-suggested as a group. A stored array of two ids loads as a 2-member group, so older
    // pair-shaped saves need no migration.
    #[serde(default)]
    pub(crate) dup_ignored: Vec<Vec<String>>,
    // User-defined themes. `theme` points at one of them with "custom:<id>";
    // each carries only the variables that differ from its built-in base.
    #[serde(default)]
    pub(crate) custom_themes: Vec<CustomTheme>,
    // Per-prompt copy count + last-used time (unix seconds). Both bounded by the
    // number of prompts, so they stay small in the blob.
    #[serde(default)]
    pub(crate) usage: HashMap<String, u32>,
    #[serde(default)]
    pub(crate) last_used: HashMap<String, u64>,
    // Rotation pointer for "variants" prompts, kept out of Prompt (see rotation_next) so a copy
    // does not rewrite the prompt rows, bump the version history or touch the Markdown sync file.
    // Index of the next entry to serve.
    #[serde(default)]
    pub(crate) rotate_pos: HashMap<String, u32>,
    // Shuffled remaining indices for "random" mode (drawn without repetition, reshuffled when
    // empty). Absent or empty means "reshuffle on next use".
    #[serde(default)]
    pub(crate) rotate_bag: HashMap<String, Vec<u32>>,
    #[serde(default = "default_on")]
    pub(crate) show_header: bool,
    #[serde(default = "default_on")]
    pub(crate) show_composer: bool,
    #[serde(default = "default_language")]
    pub(crate) language: String,
    #[serde(default = "default_tile_font")]
    pub(crate) tile_font: String,
    #[serde(default = "default_tile_size")]
    pub(crate) tile_size: u32,
    #[serde(default)]
    pub(crate) active_view: String,
    #[serde(default)]
    pub(crate) views: Vec<View>,
    // Grid folders. Kept while the feature is off: members show as their own tiles again.
    #[serde(default)]
    pub(crate) tile_folders: Vec<TileFolder>,
    // Where a synced file put a tile that this machine had to seat elsewhere, per prompt id.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub(crate) sync_file_cells: HashMap<String, crate::md_sync::SyncFileCell>,
    // Prompts this machine has seen in a pill folder, as far as the folder sync knows. A prompt
    // in here that sits in no folder now was taken out of one here, which is the only case its
    // file says "left the folder"; a machine that never had the prompt in one says nothing.
    #[serde(default, skip_serializing_if = "std::collections::HashSet::is_empty")]
    pub(crate) sync_float_members: std::collections::HashSet<String>,
    // What the folder sync knows about the delete marker of a trashed prompt, per id: 0 while
    // the marker is still owed to the folder (the delete was made here), otherwise the time it
    // was first seen there. Lets a restart tell a delete that never reached the folder from a
    // restore made on another machine.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub(crate) sync_trash_marks: HashMap<String, u64>,
    // Delete markers a restore still owes the folder a removal of, per prompt id: the text the
    // marker held when last seen and the time of the restore. A restart must not act on the
    // marker of a prompt that was restored meanwhile.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub(crate) sync_unmarks: HashMap<String, (String, u64)>,
    // Ids of deleted confidential prompts whose plain file may still lie in the folder. A purge
    // takes the row and its flag, so the id is kept here until the file is gone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) sync_secret_files: Vec<String>,
    #[serde(default)]
    pub(crate) sync_folder: SyncFolderState,
    // Ids of prompts deleted while the folder sync was off, oldest first: their files may still
    // lie in the folder and must not be taken for new prompts when the sync is switched on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) sync_off_deletes: Vec<String>,
    // When this machine first saw each delete marker in the sync folder, per prompt id: the text
    // the marker held and the time. Kept across restarts, or a machine that is restarted more
    // often than the markers live would never let one expire.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub(crate) sync_tomb_seen: HashMap<String, (String, u64)>,
    // Per prompt what file and library held when they last agreed: the hash of the file's bytes
    // and of the library's render. A start then knows which of the two moved on since.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub(crate) sync_agreed: HashMap<String, (u64, u64)>,
    // Set by a backup restore while the folder sync is on: the restored library still has to be
    // written over the folder, or the next read of the folder would undo the restore.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) sync_restore_owed: bool,
    // Attachment paths (as `asset_scope::stored_key`) that a prompt file or the synced folder
    // named and this machine never vouched for. They stay in the prompt as written, but are not
    // shown, copied or put on the clipboard until the user picks the file again. Kept across
    // restarts, so a restart never turns a foreign path into a trusted one.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub(crate) untrusted_paths: std::collections::BTreeSet<String>,
}

pub(crate) fn default_theme() -> String {
    "system".to_string()
}
pub(crate) fn default_cols() -> u32 {
    5
}
pub(crate) fn default_rows() -> u32 {
    4
}
pub(crate) fn default_on() -> bool {
    true
}
pub(crate) fn default_language() -> String {
    "auto".to_string()
}
pub(crate) fn default_tile_font() -> String {
    "system".to_string()
}
// 0 = auto-fit (default): each tile text grows to the largest size that fits.
pub(crate) fn default_tile_size() -> u32 {
    0
}
pub(crate) fn default_rec_stop_hotkey() -> String {
    "Ctrl+Alt+S".to_string()
}
pub(crate) fn default_rec_pause_hotkey() -> String {
    // Distinct from the quick-launcher's default (`hotkey`), which would collide on a fresh
    // install and keep the pause hotkey from registering.
    "Ctrl+Alt+O".to_string()
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub(crate) enum UpdateConsent {
    #[default]
    Unasked,
    Yes,
    No,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: default_theme(),
            floating: HashMap::new(),
            float_scale: HashMap::new(),
            float_size: HashMap::new(),
            float_folders: Vec::new(),
            video_prefs: HashMap::new(),
            window: None,
            manager_window: None,
            minimize_to_tray: true,
            retention_defaults_v2: true,
            history_sort_seeded: true,
            autostart: false,
            start_minimized: false,
            always_on_top: false,
            // A fresh install ships with the quick-launcher bound so the feature is discoverable. An
            // existing install's stored value (even empty/off) is untouched, since #[serde(default)]
            // only fills in values never written.
            hotkey: "CommandOrControl+Alt+P".to_string(),
            // Voice dictation ships without a global binding: a fresh install should not start
            // listening on a key combo.
            voice_hotkey: String::new(),
            rec_stop_hotkey: default_rec_stop_hotkey(),
            rec_pause_hotkey: default_rec_pause_hotkey(),
            auto_update: true,
            update_consent: UpdateConsent::Unasked,
            data_version: 0,
            skipped_versions: Vec::new(),
            last_seen_version: String::new(),
            ui_flags: HashMap::new(),
            ui_values: HashMap::new(),
            ui_texts: HashMap::new(),
            state: HashMap::new(),
            examples_seeded: false,
            example_prompt_ids: Vec::new(),
            example_prompt_seeds: HashMap::new(),
            dup_ignored: Vec::new(),
            custom_themes: Vec::new(),
            usage: HashMap::new(),
            last_used: HashMap::new(),
            rotate_pos: HashMap::new(),
            rotate_bag: HashMap::new(),
            show_header: true,
            show_composer: true,
            language: default_language(),
            tile_font: default_tile_font(),
            tile_size: default_tile_size(),
            active_view: String::new(),
            views: Vec::new(),
            tile_folders: Vec::new(),
            sync_file_cells: HashMap::new(),
            sync_float_members: Default::default(),
            sync_trash_marks: HashMap::new(),
            sync_unmarks: HashMap::new(),
            sync_secret_files: Vec::new(),
            sync_folder: Default::default(),
            sync_off_deletes: Vec::new(),
            sync_tomb_seen: HashMap::new(),
            sync_agreed: HashMap::new(),
            sync_restore_owed: false,
            untrusted_paths: std::collections::BTreeSet::new(),
        }
    }
}

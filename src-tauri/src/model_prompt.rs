use super::*;

#[derive(Serialize, Deserialize, Clone, Default)]
pub(crate) struct Prompt {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) text: String,
    // Optional tile color (hex); empty = default surface color.
    #[serde(default)]
    pub(crate) color: String,
    // Optional PNG data URL (scaled to ≤1024px); empty = no image.
    #[serde(default)]
    pub(crate) image: String,
    // When true the tile shows the image instead of the name text.
    #[serde(default)]
    pub(crate) show_image: bool,
    // True = clicking copies the image itself; false = the image is only an
    // icon and clicking copies the text.
    #[serde(default)]
    pub(crate) copy_image: bool,
    // Attached file: clicking puts the file itself on the clipboard.
    #[serde(default)]
    pub(crate) file_path: String,
    // Page of an attached PDF the preview shows (0-based), ignored for other attachments.
    // Clamped against the real page count at render time (pdf_preview), since the file can
    // change independently of this number.
    #[serde(default)]
    pub(crate) pdf_page: u32,
    // Gif/video used as the tile icon only: shown, never copied.
    #[serde(default)]
    pub(crate) icon_path: String,
    // Optional caption shown over media tiles (size 0 = default).
    #[serde(default)]
    pub(crate) caption: String,
    #[serde(default)]
    pub(crate) caption_size: u32,
    // Per-tile style overrides; empty / 0 = follow the global settings.
    #[serde(default)]
    pub(crate) font: String,
    #[serde(default)]
    pub(crate) font_size: u32,
    // Marked as a favorite (starred) in the library.
    #[serde(default)]
    pub(crate) favorite: bool,
    // Free-form tag names. Compared case-insensitively; the casing stored here
    // is the one first used in the library (see sanitize_tags).
    #[serde(default)]
    pub(crate) tags: Vec<String>,
    // Private context for the user. Shown in the editor and (optionally) in the
    // tile tooltip: never part of anything that reaches the clipboard.
    #[serde(default)]
    pub(crate) notes: String,
    // Global accelerator that copies this prompt from anywhere ("" = none).
    #[serde(default)]
    pub(crate) hotkey: String,
    // What THIS hotkey does: "copy", "paste" (copy and paste into the app the
    // user was in), or "" = follow the global promptHotkeyPaste setting.
    #[serde(default)]
    pub(crate) hotkey_paste: String,
    // Unix seconds set when a prompt moves into the trash table; 0 for every prompt still in
    // store.prompts. Drives the trash list's "deleted N days ago" and the retention sweep, and
    // never appears in an export or a fresh add_prompt/update_prompt.
    #[serde(default)]
    pub(crate) trashed_at: u64,
    // "Rotating prompts": `text` is entry 1 and `variants` holds entries 2..n, so every consumer
    // of `text` (tile preview, search, export, dup-finder, tooltip, Markdown sync) stays correct,
    // and "rotation is on" is exactly `!variants.is_empty()` with no separate bool to drift.
    #[serde(default)]
    pub(crate) variants: Vec<String>,
    // "" = in order, "random" = shuffled bag (see rotation_next).
    #[serde(default)]
    pub(crate) rotate_mode: String,
    // Auto-rotate: after each paste the clipboard advances to the next entry. Meaningless
    // without variants (like rotate_mode).
    #[serde(default)]
    pub(crate) rotate_auto: bool,
    // Duration of an attached video, measured once when the attachment is set (probe_media_meta),
    // never on render. 0 = never measured, or no video stream. Read only by the library/history
    // thumbnail badge.
    #[serde(default)]
    pub(crate) media_duration_ms: u64,
    // Pixel width/height of an attached video or still image, 0 = unknown.
    #[serde(default)]
    pub(crate) media_width: u32,
    #[serde(default)]
    pub(crate) media_height: u32,
    // Size in bytes of the attached file (file_path/icon_path), 0 = unknown.
    #[serde(default)]
    pub(crate) media_size_bytes: u64,
    // Text recognized in the attached picture: a search index only, never shown, exported or
    // synchronized. Empty unless ocrIndex was on when the picture was attached; cleared when the
    // picture is removed or replaced.
    #[serde(default)]
    pub(crate) image_text: String,
    // Marked confidential: `text` and every entry of `variants` hold AES-GCM ciphertext (see
    // secret_encrypt), gated by the session vault password (secret_vault_unlock). Name, tags and
    // image stay plain, or the library grid could not draw the tile while locked.
    #[serde(default)]
    pub(crate) secret: bool,
}

// A saved floating window position plus the identity of the screen it was placed on (name,
// resolution, offset in the virtual desktop). Coordinates alone cannot tell a returning
// screen from a different one at the same spot; `screen` lets a parked pill find its way
// home. Empty on older saves, read as "unknown" rather than "no screen", so an upgrade never
// parks a button nothing moved (see resolve_float_spot).
#[derive(Serialize, Deserialize, Clone, Default)]
pub(crate) struct Pos {
    pub(crate) x: i32,
    pub(crate) y: i32,
    #[serde(default)]
    pub(crate) screen: String,
}

// Saved main-window geometry (physical pixels). Validated against monitors on load.
#[derive(Serialize, Deserialize, Clone, Copy)]
pub(crate) struct WindowGeom {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    // The window was maximized when last seen. The bounds above stay the normal (restored)
    // ones, so closing while maximized and starting again restores the old size under it.
    #[serde(default)]
    pub(crate) maximized: bool,
}

// A named page with its own grid size and one placement map per grid size,
// so switching grid dimensions restores the arrangement saved for that size.
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct View {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default = "default_cols")]
    pub(crate) cols: u32,
    #[serde(default = "default_rows")]
    pub(crate) rows: u32,
    // "6x5" -> promptId -> [col,row]
    #[serde(default)]
    pub(crate) layouts: HashMap<String, HashMap<String, [u32; 2]>>,
    // Optional tab color (hex); empty = default.
    #[serde(default)]
    pub(crate) color: String,
    // Ordered membership: who belongs to this view, independent of where a grid size has room
    // to show them. `layouts` says where a member sits, never whether it belongs, so a
    // grid-size change cannot drop or resurrect an entry. A member without a cell in the
    // current size's layout is an overflow entry.
    #[serde(default)]
    pub(crate) members: Vec<String>,
    // Ids other machines' files use for this view when it was matched to them by name (it keeps
    // its own id here). Kept with the view so the match survives a restart; the smallest one
    // that is not a local view's id is what this view's files carry.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) sync_ids: Vec<String>,
}

// An Android-style folder inside the grid. It occupies one cell of one view and holds
// prompts that are no longer tiles of their own: a member's layout entry is dropped when it
// joins and it gets a free cell when it leaves. If the view's grid size changes and the
// folder's cell disappears, it moves to the first free one.
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct TileFolder {
    #[serde(default)]
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) name: String,
    // Optional folder colour (hex); empty = default.
    #[serde(default)]
    pub(crate) color: String,
    #[serde(default)]
    pub(crate) view_id: String,
    #[serde(default)]
    pub(crate) cell: [u32; 2],
    #[serde(default)]
    pub(crate) members: Vec<String>,
}

// An Android-style folder holding several floating pills. It owns one window (the folder
// icon; expanding only resizes it), so `pos` is the icon's top-left in physical desktop
// pixels, the space `Settings.floating` uses. A member keeps its own `floating` entry so
// switching the feature off restores every pill.
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct FloatFolder {
    #[serde(default)]
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) pos: Pos,
    #[serde(default = "default_folder_scale")]
    pub(crate) scale: f64,
    #[serde(default)]
    pub(crate) members: Vec<String>,
}

pub(crate) fn default_folder_scale() -> f64 {
    1.0
}

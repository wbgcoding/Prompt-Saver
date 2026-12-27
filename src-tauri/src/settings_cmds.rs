use super::*;

// ---------- Settings commands ----------

// Secret text rows an earlier version kept for its remote receiver: the password hash and
// the TLS key, certificate and CA. The rows are purged when settings load, but a copy that
// leaves the backend (a window, an export, a backup) is stripped again so none of them can
// reach a file or a window even if a stale one slipped in.
pub(crate) const REMOTE_PASSWORD_KEY: &str = "remotePasswordHash";
const REMOTE_SECRET_KEYS: [&str; 4] = [REMOTE_PASSWORD_KEY, "remoteTlsKey", "remoteTlsCert", "remoteTlsCa"];

pub(crate) fn is_remote_secret_key(key: &str) -> bool {
    REMOTE_SECRET_KEYS.contains(&key)
}

pub(crate) fn strip_remote_secrets(texts: &mut std::collections::HashMap<String, String>) {
    for k in REMOTE_SECRET_KEYS {
        texts.remove(k);
    }
}

// The copy of the settings a window may hold: no leftover receiver secret, no vault row and no sealed
// backup password.
pub(crate) fn webview_settings(settings: &Settings) -> Settings {
    let mut copy = settings.clone();
    strip_remote_secrets(&mut copy.ui_texts);
    // The sealed backup password is read in the backend only; the window asks
    // has_backup_password whether one is set.
    copy.ui_texts.remove(BACKUP_PW_KEY);
    // The vault rows help an offline password guess and the window never reads them;
    // secret_vault_status gives it the few facts it needs.
    copy.ui_texts.retain(|k, _| !is_vault_key(k));
    copy
}

#[tauri::command(async)]
pub(crate) fn get_settings(state: State<Db>) -> Settings {
    webview_settings(&lock(&state).settings)
}

// The full hash of a stored image is the costly part of a grid refresh (a PNG data URL runs to
// hundreds of KB, and get_state ran it for every prompt with the store locked). It is kept per
// prompt id with the image length and a cheap fingerprint (both ends, strided windows across
// the middle, and the length), and reused while those still match. The rev only decides
// whether a tile reloads its picture: a same-length edit that misses both 4 KB ends and every
// sampled window keeps the old thumbnail until the next change. That is accepted over stamping
// the hash at every write path (add, update, import, sync, restore), where one missed path
// would be a stale thumbnail with no cause in sight.
const IMAGE_FINGERPRINT_EDGE: usize = 4096;
// The middle is sampled in this many evenly strided windows of this many bytes each.
const IMAGE_FINGERPRINT_WINDOWS: usize = 32;
const IMAGE_FINGERPRINT_WINDOW: usize = 64;

// Per prompt id: image length, cheap fingerprint, full rev.
type ImageRevs = std::collections::HashMap<String, (usize, u64, u64)>;

static IMAGE_REVS: std::sync::Mutex<Option<ImageRevs>> = std::sync::Mutex::new(None);

fn image_fingerprint(image: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let b = image.as_bytes();
    let edge = IMAGE_FINGERPRINT_EDGE.min(b.len());
    let mut h = std::collections::hash_map::DefaultHasher::new();
    b[..edge].hash(&mut h);
    b[b.len() - edge..].hash(&mut h);
    // Window i starts at edge + i * middle / WINDOWS, so the middle of the string is always hit.
    // Under two edges' worth of bytes the ends already cover everything.
    let middle = b.len().saturating_sub(2 * edge);
    if middle > 0 {
        for i in 0..IMAGE_FINGERPRINT_WINDOWS {
            let start = edge + i * middle / IMAGE_FINGERPRINT_WINDOWS;
            let end = (start + IMAGE_FINGERPRINT_WINDOW).min(b.len() - edge);
            b[start..end].hash(&mut h);
        }
    }
    b.len().hash(&mut h);
    h.finish()
}

pub(crate) fn cached_image_rev(id: &str, image: &str) -> u64 {
    let fingerprint = image_fingerprint(image);
    {
        let cache = IMAGE_REVS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(&(len, fp, rev)) = cache.as_ref().and_then(|m| m.get(id)) {
            if len == image.len() && fp == fingerprint {
                return rev;
            }
        }
    }
    let rev = text_hash(image);
    IMAGE_REVS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).insert(id.to_string(), (image.len(), fingerprint, rev));
    rev
}

// Drops the entries of prompts that are gone, once the cache has outgrown the prompt list.
pub(crate) fn prune_image_revs(prompts: &[Prompt]) {
    let mut cache = IMAGE_REVS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(map) = cache.as_mut() {
        if map.len() > prompts.len() {
            let live: std::collections::HashSet<&str> = prompts.iter().map(|p| p.id.as_str()).collect();
            map.retain(|id, _| live.contains(id.as_str()));
        }
    }
}

#[cfg(test)]
pub(crate) fn image_rev_cached(id: &str) -> bool {
    IMAGE_REVS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|m| m.contains_key(id))
}

// What the window needs from a prompt to draw it: every field of `Prompt` except the image
// itself. A stored image is a PNG data URL of up to ~400 KB, too costly to resend on every
// grid rebuild. `has_image` tells the tile an image exists; `image_rev` changes whenever the
// stored image does, so a cached copy knows when it went stale. The bytes come from
// `prompt_image`, one prompt at a time.
#[derive(Serialize)]
pub(crate) struct SlimPrompt {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) text: String,
    pub(crate) color: String,
    pub(crate) has_image: bool,
    pub(crate) image_rev: u64,
    pub(crate) show_image: bool,
    pub(crate) copy_image: bool,
    pub(crate) file_path: String,
    pub(crate) pdf_page: u32,
    pub(crate) icon_path: String,
    pub(crate) caption: String,
    pub(crate) caption_size: u32,
    pub(crate) font: String,
    pub(crate) font_size: u32,
    pub(crate) favorite: bool,
    pub(crate) tags: Vec<String>,
    pub(crate) notes: String,
    pub(crate) hotkey: String,
    pub(crate) hotkey_paste: String,
    pub(crate) trashed_at: u64,
    pub(crate) variants: Vec<String>,
    pub(crate) rotate_mode: String,
    pub(crate) rotate_auto: bool,
    pub(crate) media_duration_ms: u64,
    pub(crate) media_width: u32,
    pub(crate) media_height: u32,
    pub(crate) media_size_bytes: u64,
    // Mirrors Prompt.secret. `text`/`variants` above already carry the ciphertext
    // (locked) or the session-decrypted plain text (unlocked): see slim_prompts.
    pub(crate) secret: bool,
    // True while `secret` is true and the session vault is not unlocked. The
    // window shows the locked bar and refuses to copy exactly when this is true;
    // never persisted, computed fresh on every slim_prompts() call.
    pub(crate) locked: bool,
}

impl From<&Prompt> for SlimPrompt {
    fn from(p: &Prompt) -> Self {
        // Destructured on purpose: a field added to `Prompt` breaks this line until someone decides
        // whether the window needs it. image_text is the deliberate exception, bound to `_`: it is a
        // search index and never reaches the frontend.
        let Prompt {
            id, name, text, color, image, show_image, copy_image, file_path, pdf_page,
            icon_path, caption, caption_size, font, font_size, favorite, tags, notes,
            hotkey, hotkey_paste, trashed_at, variants, rotate_mode, rotate_auto,
            media_duration_ms, media_width, media_height, media_size_bytes,
            image_text: _, secret,
        } = p;
        SlimPrompt {
            id: id.clone(),
            name: name.clone(),
            text: text.clone(),
            color: color.clone(),
            has_image: !image.is_empty(),
            // 0 for "no image" keeps the empty case from hashing to some arbitrary
            // non-zero number that a cache could mistake for real content.
            image_rev: if image.is_empty() { 0 } else { cached_image_rev(id, image) },
            show_image: *show_image,
            copy_image: *copy_image,
            file_path: file_path.clone(),
            pdf_page: *pdf_page,
            icon_path: icon_path.clone(),
            caption: caption.clone(),
            caption_size: *caption_size,
            font: font.clone(),
            font_size: *font_size,
            favorite: *favorite,
            tags: tags.clone(),
            notes: notes.clone(),
            hotkey: hotkey.clone(),
            hotkey_paste: hotkey_paste.clone(),
            trashed_at: *trashed_at,
            variants: variants.clone(),
            rotate_mode: rotate_mode.clone(),
            rotate_auto: *rotate_auto,
            media_duration_ms: *media_duration_ms,
            media_width: *media_width,
            media_height: *media_height,
            media_size_bytes: *media_size_bytes,
            secret: *secret,
            locked: false,
        }
    }
}

// `secret_key` is the already-checked session key (see secret_session_key): None means locked
// (no key, or the timeout expired). A confidential prompt's ciphertext never reaches the
// frontend while locked: text/variants are blanked, so a locked entry cannot be searched,
// previewed or copied from the window's JSON state. Unlocked, the text is decrypted here and
// flows like any other prompt.
pub(crate) fn slim_prompts(prompts: &[Prompt], secret_key: Option<&[u8; 32]>) -> Vec<SlimPrompt> {
    slim_prompt_rows(prompts.iter(), secret_key)
}

fn slim_prompt_rows<'a>(prompts: impl Iterator<Item = &'a Prompt>, secret_key: Option<&[u8; 32]>) -> Vec<SlimPrompt> {
    prompts
        .map(|p| {
            let mut s = SlimPrompt::from(p);
            if p.secret {
                // A ciphertext the session key does not open (sealed under another
                // vault's salt) is sent as locked too, never as an empty open entry
                // an editor save could overwrite.
                match reveal_secret_text(p, secret_key) {
                    Ok((text, variants)) => {
                        s.text = text;
                        s.variants = variants;
                        // Notes and caption are sealed like the text. One that does not open
                        // is sent empty (the stored value stays; see update_prompt).
                        let (notes, caption) = reveal_secret_notes_caption(p, secret_key).unwrap_or_default();
                        s.notes = notes;
                        s.caption = caption;
                        s.locked = false;
                    }
                    Err(_) => {
                        s.text = String::new();
                        s.variants = Vec::new();
                        s.notes = String::new();
                        s.caption = String::new();
                        s.locked = true;
                    }
                }
            }
            s
        })
        .collect()
}

// Prompts + settings in one IPC roundtrip (renderGrid hot path).
#[derive(Serialize)]
pub(crate) struct AppState {
    pub(crate) prompts: Vec<SlimPrompt>,
    pub(crate) settings: Settings,
}

// Async: cloning every prompt must not run on the UI thread; a big library would
// otherwise stall the window on each render.
#[tauri::command]
pub(crate) async fn get_state(state: State<'_, Db>) -> Result<AppState, String> {
    let store = lock(&state);
    let secret_key = secret_session_key(secret_timeout_min(&store.settings));
    Ok(AppState {
        prompts: {
            let slim = slim_prompts(&store.prompts, secret_key.as_deref());
            prune_image_revs(&store.prompts);
            slim
        },
        settings: webview_settings(&store.settings),
    })
}

pub(crate) fn slim_prompts_by_ids(prompts: &[Prompt], ids: &[String], secret_key: Option<&[u8; 32]>) -> Vec<SlimPrompt> {
    if ids.is_empty() {
        return Vec::new();
    }
    let ids: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
    slim_prompt_rows(prompts.iter().filter(|p| ids.contains(p.id.as_str())), secret_key)
}

#[tauri::command]
pub(crate) async fn get_prompts_by_ids(state: State<'_, Db>, ids: Vec<String>) -> Result<Vec<SlimPrompt>, String> {
    let store = lock(&state);
    let secret_key = secret_session_key(secret_timeout_min(&store.settings));
    Ok(slim_prompts_by_ids(&store.prompts, &ids, secret_key.as_deref()))
}

#[derive(Clone, Copy, Serialize)]
pub(crate) struct StoreSyncRefresh<'a> {
    pub(crate) ids: &'a [String],
    pub(crate) full: bool,
}

impl StoreSyncRefresh<'_> {
    pub(crate) const FULL: Self = Self { ids: &[], full: true };
}

// The picture of a confidential entry is refused like its text while the vault is locked. An
// error, not an empty answer: the window caches the latter as "has no picture".
pub(crate) fn viewable_image(p: &Prompt, secret_key: Option<&[u8; 32]>) -> Result<String, String> {
    if p.secret {
        reveal_secret_text(p, secret_key)?;
    }
    Ok(p.image.clone())
}

// One prompt's stored image, on demand. Empty string = it has none (or the id is
// gone), which the window treats the same way: nothing to draw.
#[tauri::command]
pub(crate) async fn prompt_image(state: State<'_, Db>, id: String) -> Result<String, String> {
    let store = lock(&state);
    let secret_key = secret_session_key(secret_timeout_min(&store.settings));
    store.prompts.iter().find(|p| p.id == id).map_or(Ok(String::new()), |p| viewable_image(p, secret_key.as_deref()))
}

// The quick launcher only reads id/name/text/color on a surface that must be ready the instant
// its hotkey fires, so only those four small strings are cloned instead of whole prompts.
#[derive(Serialize)]
pub(crate) struct LauncherItem {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) text: String,
    pub(crate) color: String,
}
#[derive(Serialize)]
pub(crate) struct LauncherState {
    pub(crate) prompts: Vec<LauncherItem>,
    pub(crate) language: String,
    pub(crate) usage: HashMap<String, u32>,
    pub(crate) last_used: HashMap<String, u64>,
    pub(crate) prefill: String,
}
#[tauri::command]
pub(crate) async fn launcher_items(state: State<'_, Db>) -> Result<LauncherState, String> {
    let store = lock(&state);
    let key = secret_session_key(secret_timeout_min(&store.settings));
    Ok(LauncherState {
        prompts: store
            .prompts
            .iter()
            .filter_map(|p| {
                // Same rule as the library search: a confidential entry with no key
                // available drops out of the list entirely, rather than showing its
                // ciphertext as if it were the real body.
                let text = if p.secret { reveal_secret_text(p, key.as_deref()).ok()?.0 } else { p.text.clone() };
                Some(LauncherItem { id: p.id.clone(), name: p.name.clone(), text, color: p.color.clone() })
            })
            .collect(),
        language: store.settings.language.clone(),
        usage: store.settings.usage.clone(),
        last_used: store.settings.last_used.clone(),
        prefill: std::mem::take(&mut *LAUNCHER_PREFILL.lock().unwrap_or_else(|e| e.into_inner())),
    })
}

// UI language preference: "auto" or one of LANG_CODES.
#[tauri::command(async)]
pub(crate) fn set_language(app: AppHandle, state: State<Db>, lang: String) {
    let resolved = {
        let mut store = lock(&state);
        store.settings.language = lang;
        let resolved = resolve_lang(&store.settings.language);
        // Start page still has a default name -> translate it along.
        let home = home_name(resolved);
        for view in &mut store.settings.views {
            if HOME_NAMES.contains(&view.name.as_str()) {
                view.name = home.to_string();
            }
        }
        save_settings(&app, &store.settings);
        resolved
    };
    announce_language(&app, resolved);
}

// Live updates without a restart: tray menu + every window and floating pill.
pub(crate) fn announce_language(app: &AppHandle, resolved: &str) {
    apply_tray_menu(app);
    let _ = app.emit("language-changed", resolved);
}

// Theme, language (with the tray menu) and always-on-top of the open windows, after the whole
// settings set was replaced by a reset or an import.
pub(crate) fn apply_window_look(app: &AppHandle, settings: &Settings) {
    push_theme(app, settings);
    announce_language(app, resolve_lang(&settings.language));
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.set_always_on_top(settings.always_on_top);
    }
}

// Font family + size for the saved prompt tiles only. size 0 = auto-fit.
#[tauri::command(async)]
pub(crate) fn set_tile_style(app: AppHandle, state: State<Db>, font: String, size: u32) {
    {
        let mut store = lock(&state);
        store.settings.tile_font = match canonical_font(&font).as_str() {
            "" => default_tile_font(),
            key => key.to_string(),
        };
        store.settings.tile_size = if size == 0 { 0 } else { size.clamp(10, 40) };
        save_settings(&app, &store.settings);
    }
    // The pills and folders on screen read the tile font and size only when told settings changed.
    notify_float_settings(&app);
}

#[tauri::command(async)]
pub(crate) fn set_bars(app: AppHandle, state: State<Db>, header: bool, composer: bool) {
    let mut store = lock(&state);
    store.settings.show_header = header;
    store.settings.show_composer = composer;
    save_settings(&app, &store.settings);
}

// The live effects of a flag switch that do not depend on the store lock: the window
// capture exclusion, the collected error list and a running auto-advance session. Shared by
// the settings window and the command line, so a `settings set` takes effect
// without a restart there too.
pub(crate) fn apply_flag_effects(app: &AppHandle, key: &str, enabled: bool) {
    if key == CAPTURE_TOOLS_KEY {
        apply_capture_tools_state(app);
        rearm_hotkeys(app);
        apply_tray_menu(app);
    }
    // Capture exclusion applies live to every open window; never hold the store lock across
    // window API calls (deadlock risk). The flag says "allow screenshots", so the exclusion is
    // its opposite.
    if key == ALLOW_SCREENSHOT_KEY {
        apply_capture_exclusion_all(app, !enabled);
    }
    // A running key capture must not outlive the switch.
    #[cfg(windows)]
    if key == "keyOverlay" {
        keylog::flag_changed(enabled && require_capture_tools_for(app).is_ok());
    }
    // Switching the graphics card off frees the worker that keeps a model loaded on it.
    #[cfg(feature = "whisper")]
    {
        crate::whisper_gpu::setting_flag_written(key, enabled);
        // The background load follows the switch, the card switch and the dictation switch.
        if crate::whisper_preload::flag_changes_load(key) {
            crate::whisper_preload::reschedule(app, crate::whisper_prehash::SETTING_DELAY);
        }
    }
    // Nor may a dictation keep the microphone open; "manual" still delivers the running sentence.
    if key == "voice" && !enabled {
        if let Some(vs) = app.try_state::<VoiceState>() {
            crate::voice_cmds::end_voice(&vs, "manual");
        }
    }
    // Turning either gate off must not leave a session silently running.
    #[cfg(windows)]
    if !enabled && (key == "rotatingPrompts" || key == "rotateAuto") {
        clipwatch::end_any();
    }
}

// Toggle an expert feature flag. Err only where switching it ON has a hard precondition
// that failed (e.g. the safety backup prompt-sync takes before its first write); the flag
// is then left OFF so the UI and the store never disagree. Runs off the main thread: the
// activation backup takes as long as the library is large.
#[tauri::command(async)]
pub(crate) fn set_ui_flag(app: AppHandle, state: State<Db>, key: String, enabled: bool) -> Result<(), String> {
    // The close handler reads a mirror of the top-level setting that save_settings updates.
    if key == "minimizeOnClose" {
        let mut store = lock(&state);
        store.settings.minimize_to_tray = enabled;
        save_settings(&app, &store.settings);
        return Ok(());
    }
    // Only the demo start arguments change the demo marker, together with the store swap.
    if key == "demoMode" {
        return Err("demo-mode-flag".to_string());
    }
    if is_state_flag_key(&key) {
        return Err("state-flag".to_string());
    }
    let is_hotkeys = matches!(key.as_str(), "promptHotkeys" | "voice" | "voiceHotkey" | "screenRecord" | "recStopHotkey" | "recPauseHotkey");
    let is_tray = key == "trayRecent" || key == "trayFavs" || key == TRAY_CUSTOM_MENU_KEY;
    let is_folders = key == "folders";
    let is_sync_enable = key == "promptSync" && enabled; // Prompt-folders-as-Markdown
    // The activation work below (a full backup, then one file per prompt) takes as long as the
    // library is large, so it runs on a snapshot taken under a short lock, like
    // spawn_sync_write_all: otherwise every copy, save and other window would wait for it.
    let clear_ocr_index = key == "ocrIndex" && !enabled;
    // From before the flag exists: a save during the backup would otherwise queue a write of
    // this library into a folder that has not been read yet.
    let sync_hold = is_sync_enable.then(sync_hold_writes_for_activation);
    let snapshot = {
        let mut store = lock(&state);
        store.settings.ui_flags.insert(key.clone(), enabled);
        save_settings(&app, &store.settings);
        if clear_ocr_index {
            // A running "read existing pictures" pass would write the text straight back.
            if clear_ocr_index_text(&mut store) {
                write_ocr_wipe(&app, &store, "index switch-off");
            }
        }
        is_sync_enable.then(|| (store.settings.clone(), crate::rotation_allowed_for(&store)))
    };
    if let Some((settings, rotate)) = snapshot {
        // Switching the feature back off has to happen under its own lock, and
        // must not clobber whatever else was written in the meantime.
        let abort = |app: &AppHandle, state: &State<Db>| {
            let mut store = lock(state);
            store.settings.ui_flags.insert("promptSync".to_string(), false);
            save_settings(app, &store.settings);
        };
        // Safety net before the first sync run touches this library: the same backup a manual one
        // takes, so a bad first sync is recoverable. A failure here aborts the activation instead
        // of syncing unprotected.
        let keep = ui_value(&settings, "backupKeep") as usize;
        let gfs = gfs_from_settings(&settings);
        if let Err(e) = do_backup(&app, keep, gfs, rotate) {
            append_crash_log(&format!("prompt-sync activation backup failed: {e}"));
            abort(&app, &state);
            return Err(format!("sync-backup-failed: {e}"));
        }
        // Synchronous and immediate on purpose (unlike spawn_sync_write_all): this is a one-time,
        // user-initiated activation and the folder must really exist before the command returns
        // "on". If it does not, the activation fails visibly instead of leaving the switch on over
        // an empty folder.
        let failed = sync_activate_impl(&app);
        if failed > 0 {
            abort(&app, &state);
            return Err(format!("sync-write-failed: {failed}"));
        }
        // The poll loop ends itself when it next finds the feature off, so switching back on needs
        // a fresh one; the claim inside start_sync_poll makes this safe even if one is still
        // winding down. The hold ends first: the folder is learned and written by now, and
        // start_sync_poll raises its own for the first read.
        drop(sync_hold);
        start_sync_poll(app.clone());
    }
    apply_flag_effects(&app, &key, enabled);
    // The window itself always runs (started at boot) because the auto-advance session needs
    // it; the toggle only changes what on_clipboard_update does with each event, checked live.
    // Switching the feature off unregisters every prompt accelerator but keeps
    // the stored ones, so switching it back on restores them all.
    if is_hotkeys {
        rearm_hotkeys(&app);
    }
    // Switching a section on or off redraws the tray menu.
    if is_tray {
        apply_tray_menu(&app);
    }
    // Switching folders off puts every member back on screen as its own pill (the folders are
    // kept, so switching on restores them). Opening and closing windows inline from a command
    // deadlocks WebView2, hence the hop onto the runtime.
    if is_folders {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move { sync_float_windows(&handle) });
    }
    notify_float_settings(&app);
    Ok(())
}

// The value a numeric setting is stored as: held to the range the setting offers
// (the same rule as when settings load), and a number that is not finite is refused.
pub(crate) fn checked_ui_value(key: &str, value: f64) -> Result<f64, String> {
    clamp_ui_value(key, value).ok_or_else(|| "invalid number".to_string())
}

// Set an expert numeric value (CSS var / behaviour tweak).
#[tauri::command(async)]
pub(crate) fn set_ui_value(app: AppHandle, state: State<Db>, key: String, value: f64) -> Result<(), String> {
    let is_tray = key == "trayRecentN" || key == "trayFavN";
    let value = checked_ui_value(&key, value)?;
    {
        let mut store = lock(&state);
        store.settings.ui_values.insert(key.clone(), value);
        save_settings(&app, &store.settings);
    }
    if is_tray {
        rebuild_tray(&app); // dragging a slider must not rebuild on every step
    }
    notify_float_settings(&app);
    Ok(())
}

// Settings that name a folder the backend itself writes into or deletes from. The generic
// setter and a settings/backup import must never point one at an arbitrary folder. Only
// set_dir, set_sync_dir and set_backup_dir validate the picker grants that give the app
// write or delete authority over those folders; the model folder (`whisperDir`) is written
// only by `move_whisper_dir`.
pub(crate) const PROTECTED_FOLDER_KEYS: [&str; 6] =
    ["screenshotDir", "videoExportDir", "recordingDir", "syncDir", "backupDir", crate::whisper_move::DIR_KEY];

pub(crate) fn is_protected_folder_key(key: &str) -> bool {
    PROTECTED_FOLDER_KEYS.contains(&key)
}

// Text rows with their own validated writer (folders, sealed backup password, vault salt
// and verifier, the remembered app state with set_state) or none at all (leftover receiver
// rows): the generic string setter never writes them.
pub(crate) fn is_generic_text_write_denied(key: &str) -> bool {
    is_machine_text_key(key) || is_vault_key(key)
}

// Text rows only the screenshot editor reads (the last size per tool and the last tool). No
// other window shows them, so writing one must not wake every float and folder window.
pub(crate) fn text_write_notifies(key: &str) -> bool {
    !matches!(key, "snipToolSizes" | "snipLastTool")
}

// Set an expert string option (e.g. the copy-feedback font key).
#[tauri::command(async)]
pub(crate) fn set_ui_text(app: AppHandle, state: State<Db>, key: String, value: String) {
    if is_generic_text_write_denied(&key) {
        return;
    }
    let notify = text_write_notifies(&key);
    #[cfg(feature = "whisper")]
    let (written_key, written_value) = (key.clone(), value.clone());
    {
        let mut store = lock(&state);
        store.settings.ui_texts.insert(key, value);
        save_settings(&app, &store.settings);
    }
    // A model or engine change frees the worker that keeps the old model loaded and moves the
    // background file check to the newly chosen model.
    #[cfg(feature = "whisper")]
    {
        crate::whisper_gpu::setting_text_written(&written_key, &written_value);
        if crate::whisper_prehash::setting_changes_pass(&written_key) {
            crate::whisper_preload::reschedule(&app, crate::whisper_prehash::SETTING_DELAY);
        }
    }
    if notify {
        notify_float_settings(&app);
    }
}

// Remember something about the app's own use (Settings.state): a flag is a bool, a text a string,
// nothing else. Unknown keys are refused so the map cannot grow without bound.
pub(crate) const MAX_STATE_TEXT_BYTES: usize = 256 * 1024;

pub(crate) fn state_value_accepted(key: &str, value: &serde_json::Value) -> Result<(), String> {
    if is_state_flag_key(key) {
        return if value.is_boolean() { Ok(()) } else { Err(format!("{key} takes true or false")) };
    }
    if is_state_text_key(key) {
        return match value.as_str() {
            Some(s) if s.len() <= MAX_STATE_TEXT_BYTES => Ok(()),
            Some(_) => Err(format!("{key} is too long")),
            None => Err(format!("{key} takes text")),
        };
    }
    Err(format!("{key} is not a state key"))
}

#[tauri::command(async)]
pub(crate) fn set_state(app: AppHandle, state: State<Db>, key: String, value: serde_json::Value) -> Result<(), String> {
    state_value_accepted(&key, &value)?;
    let notify = value.is_string();
    {
        let mut store = lock(&state);
        store.settings.state.insert(key, value);
        save_settings(&app, &store.settings);
    }
    // The float windows share the pick history and the saved searches only through the store.
    if notify {
        notify_float_settings(&app);
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum DirKind {
    Screenshot,
    VideoExport,
    Recording,
}

// The capture folder holds undecided takes that the sweep removes, so it is neither a recording
// folder nor an export folder (an export is named after its take and would go with them).
pub(crate) fn refuse_capture_folder(kind: &DirKind, dir: &str, data: &Path) -> Result<(), String> {
    let kept = matches!(kind, DirKind::Recording | DirKind::VideoExport);
    if kept && !dir.is_empty() && path_matches_configured_dir(Path::new(dir), &data.join("recordings")) {
        return Err("recording-dir-is-capture-folder".to_string());
    }
    Ok(())
}

#[tauri::command(async)]
pub(crate) fn set_dir(app: AppHandle, state: State<Db>, win: tauri::Window, kind: DirKind, path: String) -> Result<(), String> {
    // The shared capability must still limit each secondary window to its own folder.
    let (key, default_dir, purpose) = match (&kind, win.label()) {
        (DirKind::Screenshot, "main") => ("screenshotDir", default_screenshot_dir(), "screenshot"),
        // With no configured export folder, the editor saves beside the source file.
        (DirKind::VideoExport, "main" | "video-editor") => ("videoExportDir", String::new(), "videoExport"),
        (DirKind::Recording, "main" | "camera") => ("recordingDir", default_recording_dir(), "recording"),
        _ => return Err("source-not-allowed".to_string()),
    };
    let value = accept_dir_setting(&path, Path::new(&default_dir), purpose)?;
    refuse_capture_folder(&kind, &value, &data_dir(&app))?;
    let mut store = lock(&state);
    store.settings.ui_texts.insert(key.to_string(), value);
    save_settings(&app, &store.settings);
    drop(store);
    notify_float_settings(&app);
    Ok(())
}

// Flags a full reset keeps although they are not UI state: the demo marker. A running demo
// session is a sample store, and it must never be saved without the marker (the boot heal and
// the multi-instance guard would take it for a real library).
pub(crate) const RESET_KEEPS_FLAGS: [&str; 1] = ["demoMode"];

// Numeric settings where 0 means "keep forever": a reset keeps whichever side keeps longer.
const RESET_KEEPS_LONGER: [&str; 5] =
    ["historyDays", "recordingRetentionDays", "trashRetentionDays", "editStateKeepDays", "recDiscardKeepH"];
// Count limits that trim what is stored: a reset keeps them when they keep more than the default.
const RESET_KEEPS_LARGER: [&str; 9] = [
    "historyMax", "historyPerPrompt", "backupKeep", "backupDaily", "backupWeekly", "backupMonthly",
    "backupYearly", "clipInboxMax", "pickHistoryN",
];
// Switches that, at this position, delete less than their default does.
const RESET_KEEPS_DECISIONS: [(&str, bool); 2] = [("backupGfs", true), ("cleanupFiles", false)];
// Text entries that are no preference: collected data, and the folders where data lies.
const RESET_KEEPS_TEXTS: [&str; 7] = [
    BACKUP_PW_KEY, "varCounter", "archiveTag", crate::whisper_custom::SETTING,
    "backupDir", "syncDir", crate::whisper_move::DIR_KEY,
];

// Clears the expert flags, values and texts. What a full reset keeps stays: the retention
// windows and count limits that keep more than the default, the data entries, the backup
// password and the vault's salt and verifier (the confidential prompts are sealed with it).
pub(crate) fn reset_expert_settings(settings: &mut Settings) {
    let fresh = settings_after_reset(settings);
    // The demo marker stays, so the one write never leaves a demo store without it. The remembered
    // app state (tour seen, panels left open, pins) is not in these maps and is not touched.
    settings.ui_flags.retain(|k, _| RESET_KEEPS_FLAGS.contains(&k.as_str()));
    for (k, keeps) in RESET_KEEPS_DECISIONS {
        if fresh.ui_flags.get(k) == Some(&keeps) {
            settings.ui_flags.insert(k.to_string(), keeps);
        }
    }
    settings.ui_values = fresh.ui_values;
    settings.ui_texts = fresh.ui_texts;
}

// The store half of the expert reset. A refused write puts the old settings back, so what the
// windows show and what the next start reads stay the same. Ok says whether the picture-text
// index was on.
pub(crate) fn reset_expert_core(store: &mut Store, write: impl FnOnce(&Store) -> bool) -> Result<bool, String> {
    let old = store.settings.clone();
    let ocr_was_on = ocr_index_flag_on(store);
    reset_expert_settings(&mut store.settings);
    if !write(store) {
        store.settings = old;
        return Err("save-failed".into());
    }
    Ok(ocr_was_on)
}

// Clear all expert overrides back to the shipped defaults.
#[tauri::command(async)]
pub(crate) fn reset_expert(app: AppHandle, state: State<Db>) -> Result<(), String> {
    {
        let mut store = lock(&state);
        let ocr_was_on = reset_expert_core(&mut store, |st| save_settings(&app, &st.settings))?;
        // The reset turned the picture-text index back off: its text goes with it.
        if ocr_was_on && clear_ocr_index_text(&mut store) {
            write_ocr_wipe(&app, &store, "expert reset");
        }
    }
    // Cleared flags put the screenshot permission back to its default (off), which
    // means the exclusion is on: re-assert it on every window so it is immediate.
    apply_capture_exclusion_all(&app, true);
    apply_tray_menu(&app); // The tray sections fall back to their defaults too
    // Both ship on: a reset that brings them back must register the per-prompt hotkeys and merge
    // the pills again, as switching them on does. The window sync hops onto the runtime
    // (opening and closing windows inline from a command deadlocks WebView2).
    rearm_hotkeys(&app);
    let handle = app.clone();
    tauri::async_runtime::spawn(async move { sync_float_windows(&handle) });
    notify_float_settings(&app);
    // The key overlay falls back to its default too: a running capture must not outlive it.
    #[cfg(windows)]
    {
        let on = keylog::enabled(&lock(&state).settings.ui_flags);
        keylog::flag_changed(on);
    }
    Ok(())
}

// The settings a reset leaves behind: every default, plus what is no preference. That is
// user data and bookkeeping, the folders where data lies, the backup password (dropping it
// would make every protected backup unreadable), the vault's salt and verifier (what the
// confidential prompts are sealed with) and the limits that keep more than the default.
pub(crate) fn settings_after_reset(old: &Settings) -> Settings {
    let mut fresh = Settings::default();
    fresh.migrate();
    // A reset must never start deleting what the old settings kept: each retention window
    // and count limit stays at whichever of the old value and the default keeps more.
    for k in RESET_KEEPS_LONGER {
        let was = ui_value(old, k);
        if was <= 0.0 || was > ui_default(k) {
            fresh.ui_values.insert(k.to_string(), was.max(0.0));
        }
    }
    for k in RESET_KEEPS_LARGER {
        let was = ui_value(old, k);
        if was > ui_default(k) {
            fresh.ui_values.insert(k.to_string(), was);
        }
    }
    for (k, keeps) in RESET_KEEPS_DECISIONS {
        if old.ui_flags.get(k) == Some(&keeps) {
            fresh.ui_flags.insert(k.to_string(), keeps);
        }
    }
    carry_vault_keys(old, &mut fresh);
    // Factory settings dictate offline, like a fresh install.
    crate::whisper_cmds::seed_default_voice_engine(&mut fresh, &crate::whisper::system_profile());
    for (key, text) in &old.ui_texts {
        // The takeover entries record which old data locations are already settled.
        if RESET_KEEPS_TEXTS.contains(&key.as_str()) || key.starts_with(crate::data_cmds::TAKEOVER_DECISION_PREFIX) {
            fresh.ui_texts.insert(key.clone(), text.clone());
        }
    }
    // What the app remembers about its own use is no setting: tour seen, pins and the rest survive.
    fresh.state.clone_from(&old.state);
    fresh.usage.clone_from(&old.usage);
    fresh.last_used.clone_from(&old.last_used);
    fresh.rotate_pos.clone_from(&old.rotate_pos);
    fresh.rotate_bag.clone_from(&old.rotate_bag);
    fresh.dup_ignored.clone_from(&old.dup_ignored);
    // The user's own colour schemes stay, the chosen theme resets.
    fresh.custom_themes.clone_from(&old.custom_themes);
    fresh.examples_seeded = old.examples_seeded;
    fresh.example_prompt_ids.clone_from(&old.example_prompt_ids);
    fresh.example_prompt_seeds.clone_from(&old.example_prompt_seeds);
    // Without it, paths a foreign file named would count as trusted.
    fresh.untrusted_paths.clone_from(&old.untrusted_paths);
    fresh.data_version = old.data_version;
    fresh.skipped_versions.clone_from(&old.skipped_versions);
    fresh.last_seen_version.clone_from(&old.last_seen_version);
    // Not preferences: without them the next sync lets an older file win over a newer edit
    // or forgets what was deleted or restored.
    fresh.sync_agreed.clone_from(&old.sync_agreed);
    fresh.sync_trash_marks.clone_from(&old.sync_trash_marks);
    fresh.sync_off_deletes.clone_from(&old.sync_off_deletes);
    fresh.sync_unmarks.clone_from(&old.sync_unmarks);
    fresh.sync_secret_files.clone_from(&old.sync_secret_files);
    fresh.sync_folder.clone_from(&old.sync_folder);
    fresh.sync_tomb_seen.clone_from(&old.sync_tomb_seen);
    fresh.sync_restore_owed = old.sync_restore_owed;
    fresh
}

// The in-memory half of a settings reset with its write. The write result decides: a failed write
// puts the old settings, the corrupt-row lock and the colour history back, so the session never
// shows factory settings while the disk keeps the old ones. Returns the old settings and whether
// the picture-text index was on.
pub(crate) fn reset_settings_core(store: &mut Store, write: impl FnOnce(&Store) -> bool) -> Result<(Settings, bool), String> {
    let old = store.settings.clone();
    let was_locked = SETTINGS_LOCKED.load(Ordering::Relaxed);
    let ocr_was_on = ocr_index_flag_on(store);
    // The backup password is a key, not a preference: dropping it would make
    // every password-protected backup permanently unreadable.
    store.settings = settings_after_reset(&store.settings);
    SETTINGS_LOCKED.store(false, Ordering::Relaxed); // explicit reset overrides the corrupt-row lock
    load_pick_history(&store.settings); // reset clears the mirror too
    // The prompt rows are untouched, but the store around them is rebuilt from defaults: start
    // the row bookkeeping from scratch.
    store.forget_written_rows();
    if !write(store) {
        store.settings = old;
        SETTINGS_LOCKED.store(was_locked, Ordering::Relaxed);
        load_pick_history(&store.settings);
        mirror_minimize_to_tray(&store.settings);
        return Err("save-failed".into());
    }
    Ok((old, ocr_was_on))
}

// Reset every SETTING to its default (theme, views/layouts, toggles, expert values)
// while keeping the stored prompts intact. The front-end reloads so each default
// re-applies cleanly; cleared views make normalizeLayout re-place the kept prompts.
#[tauri::command]
pub(crate) async fn reset_settings(app: AppHandle, state: State<'_, Db>) -> Result<(), String> {
    let labels: Vec<String> = app
        .webview_windows()
        .keys()
        .filter(|l| l.starts_with("float-") || l.starts_with("folder-"))
        .cloned()
        .collect();
    for label in labels {
        if let Some(win) = app.get_webview_window(&label) {
            // Tracked, so a sync right after a failed reset waits for the teardown instead of
            // keeping the half-closed window.
            close_tracked(&label, &win);
        }
    }
    let reset = {
        let mut store = lock(&state);
        match reset_settings_core(&mut store, |st| save_settings(&app, &st.settings)) {
            Ok((_old, ocr_was_on)) => {
                // Defaults switch the picture-text index off: erase its text as well.
                if ocr_was_on && clear_ocr_index_text(&mut store) {
                    write_ocr_wipe(&app, &store, "reset");
                }
                Ok(())
            }
            Err(e) => Err(e),
        }
    };
    match reset {
        Ok(()) => {}
        Err(e) => {
            // The settings rolled back, so the windows closed above belong back; the store
            // lock is released here, as the window calls require.
            sync_float_windows(&app);
            return Err(e);
        }
    };
    // Another copy's Run entry (portable versus installed) is not this reset's to remove.
    if !autostart_removal_skipped() {
        let _ = apply_autostart(false, false, false);
    }
    // Defaults mean the screenshot switch is off: open windows go back to excluded.
    apply_capture_exclusion_all(&app, true);
    // The defaults bring back the app hotkey, the per-prompt hotkey switch, the capture tools
    // and the tray sections: the OS registrations and the tray menu follow them (store lock
    // released, this command is async and off the main thread).
    rearm_hotkeys(&app);
    let settings = lock(&state).settings.clone();
    apply_window_look(&app, &settings);
    // The key overlay defaults off too: end a running capture.
    #[cfg(windows)]
    keylog::flag_changed(false);
    Ok(())
}

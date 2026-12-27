use super::*;

// A backup password guards whole exports against offline guessing and is never shown again:
// it needs the minimum length and a matching repeat. An empty value clears the password.
pub(crate) fn check_backup_password(password: &str, confirm: &str) -> Result<(), String> {
    if password.is_empty() {
        return Ok(());
    }
    check_password_length(password)?;
    if password.chars().count() < PASSWORD_MIN_CHARS {
        return Err("password-too-short".to_string());
    }
    if password != confirm {
        return Err("password-mismatch".to_string());
    }
    Ok(())
}

// Store (DPAPI-sealed) or clear the optional backup password. Never returned in clear.
#[tauri::command]
pub(crate) async fn set_backup_password(app: AppHandle, state: State<'_, Db>, password: String, confirm: String) -> Result<(), String> {
    let password = zeroize::Zeroizing::new(password);
    let confirm = zeroize::Zeroizing::new(confirm);
    check_backup_password(&password, &confirm)?;
    {
        let mut store = lock(&state);
        let original = store.settings.ui_texts.get(BACKUP_PW_KEY).cloned();
        if password.is_empty() {
            store.settings.ui_texts.remove(BACKUP_PW_KEY);
        } else {
            store
                .settings
                .ui_texts
                .insert(BACKUP_PW_KEY.to_string(), enc_str(&password));
        }
        // A failed save must not report the new backup password as set: the
        // very next export would otherwise silently use the OLD (or no) password
        // while the UI believes it changed.
        if !save_settings(&app, &store.settings) {
            match original {
                Some(v) => { store.settings.ui_texts.insert(BACKUP_PW_KEY.to_string(), v); }
                None => { store.settings.ui_texts.remove(BACKUP_PW_KEY); }
            }
            return Err("save-failed".into());
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn has_backup_password(state: State<'_, Db>) -> Result<bool, String> {
    // Readable here, not merely present: a row sealed under another PC or Windows user stays in
    // the settings, and an export then seals with the shared key, so the warning must show.
    let store = lock(&state);
    Ok(stored_backup_password(&store).is_some())
}

// The clear backup password for this machine (sealed → dec_str), if one is set.
pub(crate) fn stored_backup_password(store: &Store) -> Option<String> {
    store
        .settings
        .ui_texts
        .get(BACKUP_PW_KEY)
        .map(|v| dec_str(v))
        .filter(|s| !s.is_empty())
}

// The prompts as a backup file carries them: a demo attachment without its folder.
pub(crate) fn backup_prompts(dir: &Path, is_demo: bool, prompts: &[Prompt]) -> Vec<Prompt> {
    strip_data_dir_prefix(dir, is_demo, prompts).into_owned()
}

#[tauri::command]
pub(crate) async fn export_all(app: AppHandle, state: State<'_, Db>) -> Result<usize, String> {
    let (json, count, password) = {
        let mut store = lock(&state);
        export_guard(&store)?;
        // The export itself takes the live block, so it is right either way: but
        // an export is also the moment the store on disk should agree with it.
        merge_pending_float_pos(&mut store.settings);
        sync_forget_confidential(&mut store);
        flush_settings(&app, &store.settings);
        let mut backup_settings = store.settings.clone();
        strip_remote_secrets(&mut backup_settings.ui_texts);
        backup_settings.state.clear();
        let dir = data_dir(&app);
        let backup = Backup {
            prompts: backup_prompts(&dir, data_dir_is_demo(&app, &dir), &store.prompts),
            settings: backup_settings,
        };
        let json = serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())?;
        (json, store.prompts.len(), stored_backup_password(&store))
    };
    // Always encrypted: fixed key by default (restorable anywhere), user password if set.
    // The key derivation and the compression of the whole library run on a blocking worker.
    let blob = tauri::async_runtime::spawn_blocking(move || backup_encrypt(json.as_bytes(), password.as_deref()))
        .await
        .map_err(|e| e.to_string())??;
    // The save dialog is modal: it waits on a blocking thread, not on an async worker.
    let dialog_app = app.clone();
    let file = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
        file_dialog(&dialog_app)
            .set_file_name(format!("{}-backup.psb", brand::SLUG))
            .add_filter(format!("{} backup", brand::DISPLAY_NAME), &["psb", "json"])
            .save_file()
        })
        .flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    match file {
        Some(path) => {
            tauri::async_runtime::spawn_blocking(move || write_bytes_atomic_strict(&path, &blob).map_err(|e| e.to_string()))
                .await
                .map_err(|e| e.to_string())??;
            Ok(count)
        }
        None => Err("canceled".to_string()),
    }
}

// What a full import restored: the UI names the file in its confirmation.
#[derive(Serialize)]
pub(crate) struct ImportSummary {
    pub(crate) name: String,
    pub(crate) count: usize,
    // Prompt hotkeys the restore had to give up (unusable or already bound).
    pub(crate) dropped_hotkeys: usize,
    // The file carried its own (foreign-machine, undecryptable-here) backup
    // password, which was discarded in favour of this machine's own.
    pub(crate) backup_pw_dropped: bool,
    // Confidential entries in the trash were sealed with a vault key that the
    // imported prompt set replaced.
    pub(crate) vault_mismatch: bool,
    // Links to files on other machines that the restore cut from the prompts.
    pub(crate) network_links_removed: usize,
}

#[tauri::command]
pub(crate) async fn pick_backup_file(app: AppHandle) -> Option<String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
        file_dialog(&app)
            .add_filter(format!("{} backup", brand::DISPLAY_NAME), &["psb", "json"])
            .pick_file()
        })
        .flatten()
    })
    .await
    .ok()
    .flatten()?;
    // The pick is the consent to read this file: import_all spends it, so a path the page
    // made up (a UNC spelling would make Windows authenticate to a foreign host) is refused.
    grant_picked_dir(&picked, BACKUP_IMPORT_GRANT);
    Some(picked.display().to_string())
}

pub(crate) const BACKUP_IMPORT_GRANT: &str = "backupImportFile";

// A password error leaves the file picked: the page asks again and calls import_all with the
// same path, so the grant is handed back only for that case.
pub(crate) fn keeps_backup_grant(err: &str) -> bool {
    err.to_lowercase().contains("password")
}

// Settings-only export/import: a plain, unencrypted JSON of just the expert-menu
// state: never prompts, never hotkey bindings, the same "settings vs data"
// split the app's own prompt-library export already draws. Deliberately a
// separate, smaller pair of commands rather than export_all/import_all's
// "settings" scope, which carries the WHOLE Settings struct (window
// geometry, the hotkey, ...).
pub(crate) const MAX_SETTINGS_IMPORT_BYTES: u64 = 2 * 1024 * 1024;

#[derive(serde::Serialize, serde::Deserialize, Default)]
pub(crate) struct SettingsOnlyExport {
    #[serde(default)]
    pub(crate) ui_flags: HashMap<String, bool>,
    #[serde(default)]
    pub(crate) ui_values: HashMap<String, f64>,
    #[serde(default)]
    pub(crate) ui_texts: HashMap<String, String>,
}

// The settings-only export copy. Everything an import would skip is left out
// of the file too: the receiver's password hash and certificate, the sealed
// backup password, network and machine switches. The vault's salt and
// verifier stay out too: the verifier is a ciphertext of a known marker, so a shared file
// would hand out an offline password-guessing oracle.
pub(crate) fn settings_only_payload(settings: &Settings) -> SettingsOnlyExport {
    let mut payload = SettingsOnlyExport {
        ui_flags: settings.ui_flags.clone(),
        ui_values: settings.ui_values.clone(),
        ui_texts: settings.ui_texts.clone(),
    };
    payload.ui_flags.retain(|k, _| !is_import_denied_flag(k));
    payload.ui_values.retain(|k, _| !is_import_denied_value(k));
    payload.ui_texts.retain(|k, _| !is_machine_text_key(k) && !is_vault_key(k));
    payload
}

#[tauri::command]
pub(crate) async fn export_settings_only(app: AppHandle, state: State<'_, Db>) -> Result<String, String> {
    let payload = settings_only_payload(&lock(&state).settings);
    let json = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    let dialog_app = app.clone();
    let file = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
        file_dialog(&dialog_app)
            .set_file_name(format!("{}-settings.json", brand::SLUG))
            .add_filter("JSON", &["json"])
            .save_file()
        })
        .flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    match file {
        Some(path) => {
            write_bytes_atomic_strict(&path, json.as_bytes()).map_err(|e| e.to_string())?;
            Ok(path.display().to_string())
        }
        None => Err("canceled".to_string()),
    }
}

#[tauri::command]
pub(crate) async fn pick_settings_import_file(app: AppHandle) -> Option<String> {
    let picked = tauri::async_runtime::spawn_blocking(move || crate::floating::on_dialog_thread(move || file_dialog(&app).add_filter("JSON", &["json"]).pick_file()).flatten())
        .await
        .ok()
        .flatten()?;
    // The pick is the consent to read this file: the preview and the apply step spend it.
    grant_picked_dir(&picked, SETTINGS_IMPORT_GRANT);
    Some(picked.display().to_string())
}

pub(crate) const SETTINGS_IMPORT_GRANT: &str = "settingsImportFile";

// Spends the pick grant for the settings file the page names, so a path the renderer made up
// never reaches the file system. `keep` records the grant again for the apply step that
// follows the preview.
pub(crate) fn take_settings_import_grant(path: &Path, keep: bool) -> Result<(), String> {
    if !consume_granted_dir(path, SETTINGS_IMPORT_GRANT) {
        return Err("bad-file".to_string());
    }
    if keep {
        grant_picked_dir(path, SETTINGS_IMPORT_GRANT);
    }
    Ok(())
}

// A plain .json backup may have been re-saved by an editor that adds a byte-order mark.
pub(crate) fn legacy_backup_text(raw: Vec<u8>) -> Result<String, String> {
    let text = String::from_utf8(raw).map_err(|_| format!("not a {} backup", brand::DISPLAY_NAME))?;
    Ok(strip_bom(&text).to_string())
}

pub(crate) fn parse_settings_only(raw: &[u8]) -> Result<SettingsOnlyExport, String> {
    let text = strip_bom(std::str::from_utf8(raw).map_err(|_| "bad-file".to_string())?);
    // A wholly empty or non-object file (no ui_flags/ui_values/ui_texts key at
    // all) is rejected too: this ONLY accepts a file this same export produced,
    // never an unrelated JSON document that would otherwise silently parse into
    // three empty maps and "successfully" change nothing.
    let value: serde_json::Value = serde_json::from_str(text).map_err(|_| "bad-file".to_string())?;
    if !value.is_object()
        || !(value.get("ui_flags").is_some() || value.get("ui_values").is_some() || value.get("ui_texts").is_some())
    {
        return Err("bad-file".to_string());
    }
    serde_json::from_value(value).map_err(|_| "bad-file".to_string())
}

// Counts how many of the file's own rows would actually change against the
// live store, without writing anything: what the import preview shows before
// the user confirms.
pub(crate) fn settings_import_diff(current: &Settings, incoming: &SettingsOnlyExport) -> (usize, usize) {
    let mut changed = 0;
    let total = incoming.ui_flags.len() + incoming.ui_values.len() + incoming.ui_texts.len();
    for (k, v) in &incoming.ui_flags {
        if current.ui_flags.get(k) != Some(v) {
            changed += 1;
        }
    }
    for (k, v) in &incoming.ui_values {
        if ui_value_stored(current, k).as_ref() != Some(v) {
            changed += 1;
        }
    }
    for (k, v) in &incoming.ui_texts {
        if current.ui_texts.get(k) != Some(v) {
            changed += 1;
        }
    }
    (changed, total)
}

// Settings no imported file may set, whether a settings-only file or a whole
// backup: network exposure, credentials and the machine's own integrations. A
// file is untrusted (it can be a hostile one the user was talked into picking),
// and each of these has its own dedicated command with its own validation, so
// the value this machine already has is the one that stays. The receiver's
// password hash and certificate values come in through the same helper the
// generic setters use; every other `remote*` row is covered by the prefix, so
// a receiver setting added later is denied without touching this list.
pub(crate) const IMPORT_DENIED_FLAGS: [&str; 12] = [
    "clipWatcher",
    "remoteApi",
    "remoteNetworkFilter",
    "urlScheme",
    "urlSchemeOpenAllowed",
    "urlSchemeCopyAllowed",
    "demoMode",
    "allowMultipleInstances",
    "promptSync",
    // Consent switch: a file never grants the online speech consent.
    "voiceOnlineOk",
    // The key display in recordings: a file that switches it on, or widens it to every key,
    // would put typed passwords into the video unnoticed.
    "keyOverlay",
    "keyOverlayShortcutsOnly",
];

pub(crate) fn is_import_denied_flag(key: &str) -> bool {
    key.starts_with("remote") || IMPORT_DENIED_FLAGS.contains(&key) || is_state_flag_key(key)
}

pub(crate) fn is_import_denied_value(key: &str) -> bool {
    key.starts_with("remote")
}

// Text rows that belong to this machine: the receiver's password hash,
// allowed ranges and certificate, the sealed backup password and the folder
// authority keys (see PROTECTED_FOLDER_KEYS), plus the remembered app state (STATE_TEXT_KEYS),
// which only set_state writes.
pub(crate) fn is_machine_text_key(key: &str) -> bool {
    is_remote_secret_key(key) || key.starts_with("remote") || is_protected_folder_key(key) || key == BACKUP_PW_KEY || is_state_text_key(key) || key == crate::whisper_custom::SETTING
}

// The confidential-prompt vault's salt and verifier. Not secrets, but the
// prompts on this machine are sealed with a key derived from THIS salt, so a
// foreign one would make every confidential prompt unreadable.
pub(crate) fn is_vault_key(key: &str) -> bool {
    SECRET_VAULT_KEYS.contains(&key)
}

// Copies the whole vault set of `from` (salt, verifier, password wrap, recovery wrap, offer
// marker) into `to`, overwriting what `to` has: the rows only work together, so a row `from`
// lacks is removed from `to` instead of being left from another vault. A `from` without a
// salt or verifier leaves `to` untouched.
pub(crate) fn carry_vault_keys(from: &Settings, to: &mut Settings) {
    if !has_vault_keys(from) {
        return;
    }
    for key in SECRET_VAULT_KEYS {
        match from.ui_texts.get(key) {
            Some(v) => { to.ui_texts.insert(key.to_string(), v.clone()); }
            None => { to.ui_texts.remove(key); }
        }
    }
}

pub(crate) fn clear_vault_keys(settings: &mut Settings) {
    for key in SECRET_VAULT_KEYS {
        settings.ui_texts.remove(key);
    }
}

pub(crate) fn has_vault_keys(settings: &Settings) -> bool {
    settings.ui_texts.contains_key(SECRET_SALT_KEY) || settings.ui_texts.contains_key(SECRET_VERIFY_KEY)
}

pub(crate) fn vault_keys_differ(a: &Settings, b: &Settings) -> bool {
    SECRET_VAULT_KEYS.iter().any(|k| a.ui_texts.get(*k) != b.ui_texts.get(*k))
}

// The session key belongs to the vault it was derived for: whenever another store replaces the
// settings with those of a different vault, the key must not outlive the swap. Rows of the same
// vault (an older or newer password) keep it, since the data key does not change with them.
pub(crate) fn end_session_if_vault_changed(old: &Settings, new: &Settings) {
    if vault_identity(old) != vault_identity(new) {
        *SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

// Removes every denied row from a settings block that came from a file.
pub(crate) fn drop_machine_rows(incoming: &mut Settings) {
    incoming.ui_flags.retain(|k, _| !is_import_denied_flag(k));
    incoming.ui_values.retain(|k, _| !is_import_denied_value(k));
    incoming.ui_texts.retain(|k, _| !is_machine_text_key(k));
    // The remembered app state stays this machine's own.
    incoming.state.clear();
    // A settings block from another machine never carries its update consent.
    incoming.update_consent = UpdateConsent::Unasked;
}

// After a whole Settings block was replaced by an imported one: every denied
// row goes back to what `local` had (or stays absent), plus the autostart
// registration flag. Hotkeys, themes and layouts do come along.
pub(crate) fn keep_machine_settings(local: &Settings, incoming: &mut Settings) {
    drop_machine_rows(incoming);
    for (k, v) in &local.ui_flags {
        if is_import_denied_flag(k) {
            incoming.ui_flags.insert(k.clone(), *v);
        }
    }
    for (k, v) in &local.ui_values {
        if is_import_denied_value(k) {
            incoming.ui_values.insert(k.clone(), *v);
        }
    }
    for (k, v) in &local.ui_texts {
        if is_machine_text_key(k) {
            incoming.ui_texts.insert(k.clone(), v.clone());
        }
    }
    incoming.state.clone_from(&local.state);
    // Machine-level behaviour that is not an expert row: the registry autostart
    // entry and the update choices made on this computer.
    incoming.autostart = local.autostart;
    incoming.auto_update = local.auto_update;
    incoming.update_consent = local.update_consent;
    incoming.skipped_versions = local.skipped_versions.clone();
    // Which attachment paths this machine does not trust follows the machine, not the file.
    incoming.untrusted_paths.clone_from(&local.untrusted_paths);
}

// Drops every denied row from an incoming settings file and returns how many
// the user would have expected to be applied. Called on every incoming file
// before it is diffed or applied, so preview and apply always agree on what
// would change. The vault rows are dropped too but not counted: they are never
// something the user chose.
pub(crate) fn strip_denied_import_keys(incoming: &mut SettingsOnlyExport) -> usize {
    let count = |i: &SettingsOnlyExport| i.ui_flags.len() + i.ui_values.len() + i.ui_texts.len();
    incoming.ui_texts.retain(|k, _| !is_vault_key(k));
    let before = count(incoming);
    incoming.ui_flags.retain(|k, _| !is_import_denied_flag(k));
    incoming.ui_values.retain(|k, _| !is_import_denied_value(k));
    incoming.ui_texts.retain(|k, _| !is_machine_text_key(k));
    before - count(incoming)
}

#[tauri::command]
pub(crate) async fn preview_settings_import(state: State<'_, Db>, path: String) -> Result<(usize, usize, usize), String> {
    take_settings_import_grant(Path::new(&path), true)?;
    let raw = read_file_capped(&PathBuf::from(path), MAX_SETTINGS_IMPORT_BYTES)?;
    let mut incoming = parse_settings_only(&raw)?;
    let skipped = strip_denied_import_keys(&mut incoming);
    let store = lock(&state);
    let (changed, total) = settings_import_diff(&store.settings, &incoming);
    Ok((changed, total, skipped))
}

// Merges the file's rows into `settings` and persists through `persist`. A
// failed save puts the previous settings back and reports save-failed, so a
// settings block that is not on disk is never left active.
pub(crate) fn merge_settings_only(
    settings: &mut Settings,
    incoming: SettingsOnlyExport,
    persist: impl FnOnce(&Settings) -> bool,
) -> Result<usize, String> {
    let (changed, _) = settings_import_diff(settings, &incoming);
    let original = settings.clone();
    // Merge, not replace: a row this file never mentions (e.g. a newer
    // setting an older export predates) is left exactly as it is.
    for (k, v) in incoming.ui_flags {
        settings.ui_flags.insert(k, v);
    }
    for (k, v) in incoming.ui_values {
        settings.ui_values.insert(k, v);
    }
    for (k, v) in incoming.ui_texts {
        settings.ui_texts.insert(k, v);
    }
    clamp_ui_values(&mut settings.ui_values);
    // The prompts stay, so their vault keys stay.
    carry_vault_keys(&original, settings);
    if !persist(settings) {
        *settings = original;
        return Err("save-failed".to_string());
    }
    Ok(changed)
}

// What every import re-applies without a restart, for the settings that just
// landed: theme, language, always-on-top, screenshot exclusion, global hotkeys, tray, the pill windows
// and the error log's size cap.
pub(crate) fn refresh_after_import(app: &AppHandle, settings: &Settings) {
    apply_window_look(app, settings);
    apply_capture_exclusion_all(app, capture_excluded(settings));
    apply_capture_tools_state(app);
    rearm_hotkeys(app);
    sync_float_windows(app);
    notify_float_settings(app);
    // The float buttons read their own prompt again: its name, text and picture may have changed.
    let _ = app.emit("prompts-reloaded", ());
}

#[tauri::command]
pub(crate) async fn apply_settings_import(app: AppHandle, state: State<'_, Db>, path: String) -> Result<usize, String> {
    take_settings_import_grant(Path::new(&path), false)?;
    let raw = read_file_capped(&PathBuf::from(path), MAX_SETTINGS_IMPORT_BYTES)?;
    let mut incoming = parse_settings_only(&raw)?;
    strip_denied_import_keys(&mut incoming);
    let (changed, settings) = {
        let mut store = lock(&state);
        let ocr_was_on = ocr_index_flag_on(&store);
        let changed = merge_settings_only(&mut store.settings, incoming, |s| save_settings(&app, s))?;
        if clear_ocr_text_if_switched_off(ocr_was_on, &mut store) {
            write_ocr_wipe(&app, &store, "settings import");
        }
        (changed, store.settings.clone())
    };
    refresh_after_import(&app, &settings);
    Ok(changed)
}

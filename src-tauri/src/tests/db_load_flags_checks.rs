use super::*;
use super::diff_writes_common::*;

// A genuinely fresh install (no settings row at all yet) must never be flagged
// as unreadable: only a row that IS there but cannot be read back correctly.
#[test]
fn db_load_does_not_flag_a_settings_row_that_was_never_written() {
    let conn = row_test_db();
    conn.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
    let (_prompts, settings, _plain, _fails, settings_unreadable) = db_load(&conn, &mut WrittenRows::new());
    assert!(settings.is_none(), "no row means no settings to return");
    assert!(!settings_unreadable, "no row means first run, not corruption");
}

// A settings row that IS present but will not decrypt/parse must be flagged --
// this is the case that has to lock writes so a rewrite can never overwrite the
// real (corrupt but present) row with Settings::default().
#[test]
fn db_load_flags_a_settings_row_that_will_not_parse() {
    let conn = row_test_db();
    conn.execute_batch(
        "CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO meta VALUES('settings', 'not valid json and not an enc: blob either');",
    )
    .unwrap();
    let (_prompts, settings, _plain, _fails, settings_unreadable) = db_load(&conn, &mut WrittenRows::new());
    assert!(settings.is_none(), "an unparsable row must not be handed back as real settings");
    assert!(settings_unreadable, "a present-but-corrupt row must be flagged");
}

// A properly sealed, well-formed row must never be flagged, whatever its content.
#[test]
fn db_load_does_not_flag_a_readable_settings_row() {
    let conn = row_test_db();
    conn.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
    let s = Settings { theme: "ocean".into(), ..Default::default() };
    conn.execute(
        "INSERT INTO meta(key, value) VALUES('settings', ?1)",
        params![enc_str(&serde_json::to_string(&s).unwrap())],
    )
    .unwrap();
    let (_prompts, settings, _plain, _fails, settings_unreadable) = db_load(&conn, &mut WrittenRows::new());
    assert_eq!(settings.map(|s| s.theme), Some("ocean".to_string()));
    assert!(!settings_unreadable, "a readable row must not be flagged");
}

// The command the window polls at startup must report exactly what the flag
// holds: this is the read side of the same lock write_settings_outcome checks
// before ever touching disk (untestable here directly: it needs a real
// AppHandle, which no unit test in this file constructs).
#[test]
fn settings_locked_command_reports_the_flag() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let before = SETTINGS_LOCKED.load(Ordering::Relaxed);
    SETTINGS_LOCKED.store(true, Ordering::Relaxed);
    assert!(settings_locked());
    SETTINGS_LOCKED.store(false, Ordering::Relaxed);
    assert!(!settings_locked());
    SETTINGS_LOCKED.store(before, Ordering::Relaxed);
}

#[test]
fn heavy_backup_commands_run_off_the_async_runtime() {
    let src = include_str!("../backups.rs");
    for name in ["backup_contents", "restore_backup"] {
        assert!(fn_text(src, name).contains("spawn_blocking"), "{name} must not inflate or lock on an async worker");
    }
}

#[test]
fn forwarded_backup_restore_runs_off_the_async_runtime() {
    let src = include_str!("../cli_callers.rs");
    assert!(fn_text(src, "run_in_process_inner").contains("spawn_blocking"), "the restore must not block the pipe handler's worker");
}

#[test]
fn modal_file_dialogs_wait_on_a_blocking_thread() {
    let import_export = import_export_source();
    let vault = vault_source();
    let cases: [(&str, &str, &[&str]); 2] = [
        (import_export.as_str(), "import_export", &["export_prompts", "pick_export_file", "preview_import", "preview_import_folder"]),
        (vault.as_str(), "vault", &["export_all", "pick_backup_file", "export_settings_only", "pick_settings_import_file"]),
    ];
    for (src, file, names) in cases {
        for name in names {
            assert!(fn_text(src, name).contains("spawn_blocking"), "{file}::{name} shows a modal dialog on an async worker");
        }
    }
}

#[test]
fn folder_setter_runs_off_the_ui_thread() {
    let src = include_str!("../settings_cmds.rs");
    let at = src.find("fn set_dir(").unwrap();
    let attr = src[..at].rsplit('\n').nth(1).unwrap_or("");
    assert_eq!(attr.trim(), "#[tauri::command(async)]", "set_dir must run as an async command");
}

#[test]
fn the_webview2_staging_folder_must_be_new() {
    let src = include_str!("../webview2.rs");
    assert!(src.contains("fs::create_dir(&dir)"));
    assert!(!src.contains("create_dir_all(&dir)"));
}

#[test]
fn the_uninstaller_removes_the_downloaded_ffmpeg_before_the_folder() {
    let nsi = include_str!("../../installer.nsi");
    let rm = nsi.find("RMDir \"$INSTDIR\"\n").or_else(|| nsi.find("RMDir \"$INSTDIR\"\r\n")).expect("RMDir of the install folder");
    for exe in ["ffmpeg.exe", "ffprobe.exe"] {
        let del = nsi.find(&format!("Delete \"$INSTDIR\\{exe}\"")).unwrap_or_else(|| panic!("{exe} is not deleted"));
        assert!(del < rm, "{exe} must go before the non-recursive RMDir");
    }
}

#[test]
fn the_installer_deletes_media_tools_only_beside_their_license_file() {
    let nsi = include_str!("../../installer.nsi");
    for dir in ["$INSTDIR", "$ToolsKeptIn"] {
        let proof = format!("${{FileExists}} \"{dir}\\ffmpeg-LICENSE\"");
        let block = nsi.split_once(&proof).unwrap_or_else(|| panic!("{dir}: no license check")).1;
        let block = block.split("${EndIf}").next().unwrap();
        for exe in ["ffmpeg.exe", "ffprobe.exe"] {
            let delete = format!("Delete \"{dir}\\{exe}\"");
            assert_eq!(nsi.matches(&delete).count(), 1, "{delete}");
            assert!(block.contains(&delete), "{delete} runs without the license file beside it");
        }
    }
}

#[test]
fn every_crate_version_is_pinned_exactly() {
    let toml = include_str!("../../Cargo.toml");
    let mut in_deps = false;
    let mut loose = Vec::new();
    for line in toml.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_deps = t.contains("dependencies");
            continue;
        }
        if !in_deps || t.starts_with('#') {
            continue;
        }
        // `name = "1.2"` or `name = { version = "1.2", ... }`
        let spec = if let Some(i) = t.find("version = \"") { &t[i + 11..] } else if let Some((_, v)) = t.split_once(" = \"") { v } else { continue };
        if !spec.starts_with('=') {
            loose.push(t.to_string());
        }
    }
    assert!(loose.is_empty(), "crates must be pinned with =x.y.z: {loose:?}");
}

#[test]
fn the_update_switches_report_a_failed_save() {
    let src = include_str!("../update.rs");
    for name in ["set_auto_update", "set_update_consent"] {
        let body = fn_text(src, name);
        assert!(body.contains("-> Result<(), String>"), "{name} must return a Result");
        assert!(body.contains("set_update_choice(") && body.contains("save_settings("), "{name} must check the save");
    }
    assert!(fn_text(src, "set_update_choice").contains("\"save-failed\""), "a failed save is reported");
}

use super::*;

#[test]
fn the_skip_list_accepts_a_pre_release_tag() {
    let mut list = Vec::new();
    assert!(add_skipped_version(&mut list, "1.2.3-beta.1".to_string()), "a pre-release tag is stored");
    assert!(add_skipped_version(&mut list, "2.0.0-rc.2".to_string()));
    assert_eq!(list, ["1.2.3-beta.1", "2.0.0-rc.2"]);
    for bad in ["beta", "-1.2.3", "1.2.3-", "1.2.3 beta", "1.2.3_beta", "1.2.3-<b>", "1.2.3-é", "1.2.3-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"] {
        assert!(!add_skipped_version(&mut list, bad.to_string()), "{bad:?} is not version-shaped");
    }
}

// The WebView2 bootstrapper gate runs only a Microsoft-signed file: a valid
// signature from anybody else must not pass.
#[test]
fn only_a_microsoft_signature_passes_the_bootstrapper_gate() {
    assert!(is_microsoft_signer("Microsoft Corporation"));
    assert!(!is_microsoft_signer("Microsoft Corporation Ltd"));
    assert!(!is_microsoft_signer("Evil Corp"));
    assert!(!is_microsoft_signer(""));
    // The unsigned test binary itself is refused.
    let me = std::env::current_exe().unwrap();
    assert!(!signed_by_microsoft(&me));
    // A real Microsoft-signed program, where this machine has one, is accepted.
    for p in [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ] {
        if Path::new(p).exists() {
            assert!(signed_by_microsoft(Path::new(p)), "{p}");
        }
    }
}

// A standard account in front of an install for all users cannot run the silent setup: it would
// install a second copy into its own profile. Every other combination updates as before.
#[test]
fn only_a_standard_account_in_front_of_an_all_users_install_updates_by_hand() {
    assert!(update_needs_admin_by_hand(false, false));
    assert!(!update_needs_admin_by_hand(true, false), "an administrator confirms the setup's prompt");
    assert!(!update_needs_admin_by_hand(false, true), "a per-user install is writable");
    assert!(!update_needs_admin_by_hand(true, true));
    // The test binary's own folder is writable and the probe leaves nothing behind.
    assert!(exe_dir_writable());
    let dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    let left = std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("-write-probe-"));
    assert!(!left, "the write probe removes its file");
    // The check runs before anything is downloaded, and the UI has a text for its answer.
    let src = include_str!("../update.rs");
    let at = src.find("pub(crate) async fn install_update").unwrap();
    let body = &src[at..];
    assert!(body.find("update_needs_admin_by_hand(").unwrap() < body.find("install_update_blocking(").unwrap());
    assert!(include_str!("../../../ui/errors.js").contains("\"admin-update-manual\": \"errUpdateAdminManual\""));
}

#[test]
fn update_waits_for_a_recording_or_a_running_job() {
    assert_eq!(update_blocker(true, false, 0, false), Some("recording-active"));
    assert_eq!(update_blocker(false, true, 0, false), Some("recording-active"), "a file switch still counts as recording");
    assert_eq!(update_blocker(false, false, 2, false), Some("jobs-running"));
    assert_eq!(update_blocker(true, false, 2, false), Some("recording-active"));
    assert_eq!(update_blocker(false, false, 0, false), None);
    assert_eq!(update_blocker(false, false, 0, true), Some("editor-open"), "an install never asks about unsaved edits");
}

#[test]
fn portable_update_points_at_the_release_page_of_the_offered_version() {
    let url = format!("{}/releases/download/v9.9.9/{}-setup.exe", repo_url(), brand::SLUG);
    assert_eq!(release_page_for(&url), Some(format!("{}/releases/tag/v9.9.9", repo_url())));
    assert_eq!(release_page_for("https://example.com/releases/download/v9.9.9/x-setup.exe"), None, "only our own repo");
    assert_eq!(release_page_for(&format!("{}/releases/download/../x/y.exe", repo_url())), None);
}

#[test]
fn an_update_signature_must_match_the_digest_and_the_key() {
    let rng = ring::rand::SystemRandom::new();
    let pkcs8 = ring::signature::Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
    let pair = ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
    let key = base64_encode(ring::signature::KeyPair::public_key(&pair).as_ref());
    let digest = [7u8; 32];
    let sig = base64_encode(pair.sign(&digest).as_ref());
    assert!(update_signature_valid(&digest, &sig, &key));
    let mut other = digest;
    other[0] ^= 1;
    assert!(!update_signature_valid(&other, &sig, &key));
    assert!(!update_signature_valid(&digest, "", &key));
    // Garbage that is not base64 decodes to nothing and must fail closed, never verify.
    for bad in ["not base64 at all!", "####", "AAAA", "   ", "=", "\u{20ac}\u{20ac}"] {
        assert!(!update_signature_valid(&digest, bad, &key), "signature {bad:?}");
    }
    assert!(!update_signature_valid(&digest, &sig, ""), "an empty key never verifies");
    assert!(!update_signature_valid(&digest, &sig, "%%%%"), "a garbage key never verifies");
    assert!(!update_signature_valid(&digest, &sig, UPDATE_PUBLIC_KEY_B64));
}

// The helper script is a batch file: `%NAME%` expands even inside quotes, so a user folder
// named with percent signs must not run an environment lookup, and a quote cannot be escaped.
#[test]
fn update_script_escapes_percent_and_refuses_quotes() {
    let script = |inst: &str, exe: &str| update_script_content(Path::new(inst), Path::new(exe), "9.9.9", Path::new("C:\\r\\result.txt"));
    let s = script("C:\\t\\%TEMP%\\setup.exe", "C:\\a\\x.exe").unwrap();
    assert!(s.contains("\"C:\\t\\%%TEMP%%\\setup.exe\" /S /UPDATE\r\n>\"C:\\r\\result.txt\" echo %errorlevel% 9.9.9\r\nstart "));
    assert!(s.contains("del \"%~f0\""));
    // A path with an umlaut only resolves once cmd.exe reads the file as UTF-8.
    let s = script("C:\\Jürgen\\setup.exe", "C:\\Jürgen\\x.exe").unwrap();
    assert!(s.starts_with("@echo off\r\nchcp 65001 >nul\r\n\"C:\\Jürgen\\setup.exe\""));
    let s = script("C:\\t\\%TEMP%\\setup.exe", "C:\\a\\x.exe").unwrap();
    // The unique stage folder does not stay behind in the temp folder.
    assert!(s.trim_end().ends_with("rmdir \"C:\\t\\%%TEMP%%\""));
    assert!(script("C:\\t\\a\"b.exe", "C:\\a\\x.exe").is_err());
    assert!(script("C:\\t\\s.exe", "C:\\a\nx.exe").is_err());
}

// The renderer may send anything as a version to skip; only version-shaped text is stored
// and the list stays bounded.
#[test]
fn the_skip_list_takes_only_version_shaped_text_and_stays_bounded() {
    let mut list = Vec::new();
    assert!(add_skipped_version(&mut list, "1.2.3".to_string()));
    assert!(!add_skipped_version(&mut list, "1.2.3".to_string()));
    for bad in ["", "abc", "1.2.3
", &"1".repeat(33), "<script>"] {
        assert!(!add_skipped_version(&mut list, bad.to_string()), "{bad:?}");
    }
    for n in 0..40 {
        add_skipped_version(&mut list, format!("2.{n}.0"));
    }
    assert_eq!(list.len(), 20);
    assert_eq!(list.last().unwrap(), "2.39.0");
    assert!(!list.contains(&"1.2.3".to_string()));
}

#[test]
fn a_skip_that_cannot_be_saved_reports_it_and_keeps_the_old_list() {
    let mut settings = Settings { skipped_versions: vec!["1.0.0".to_string()], ..Default::default() };
    let failed = skip_version_in(&mut settings, "2.0.0".to_string(), |_| false);
    assert_eq!(failed, Err("save-failed".to_string()));
    assert_eq!(settings.skipped_versions, ["1.0.0"]);
    assert_eq!(skip_version_in(&mut settings, "2.0.0".to_string(), |_| true), Ok(()));
    assert_eq!(settings.skipped_versions, ["1.0.0", "2.0.0"]);
}

#[test]
fn an_installer_must_carry_a_version_newer_than_this_app() {
    assert!(installer_version_is_newer(Some("999.0.0")));
    assert!(!installer_version_is_newer(Some(APP_VERSION)), "the same version is no update");
    assert!(!installer_version_is_newer(Some("0.0.1")), "an older signed installer under a new tag is refused");
    assert!(!installer_version_is_newer(None), "an installer without a readable version is refused");
}

// cmd.exe splits an unquoted path at `&`, `^` and `(`, so the staged script path must reach it
// quoted even when it holds no space (a short temp path under a user name containing `&`).
#[test]
fn update_cmd_line_quotes_the_script_path_without_a_space() {
    let line = update_cmd_line(Path::new(r"C:\Temp\A&B\Te^mp(x)\u\update.cmd")).unwrap();
    assert_eq!(line, r#"/D /C call "C:\Temp\A&B\Te^mp(x)\u\update.cmd""#);
    // A path with a space is quoted the same way.
    let line = update_cmd_line(Path::new(r"C:\Temp\A B\update.cmd")).unwrap();
    assert_eq!(line, r#"/D /C call "C:\Temp\A B\update.cmd""#);
    // A quote cannot be escaped and a percent sign would expand inside quotes: both refused.
    assert!(update_cmd_line(Path::new(r#"C:\t\a"b.cmd"#)).is_err());
    assert!(update_cmd_line(Path::new(r"C:\t\%TEMP%\u.cmd")).is_err());
}

// A staged update file stays readable but cannot be rewritten, replaced or removed while the
// held handle lives, and an existing file is never overwritten.
#[cfg(windows)]
#[test]
fn a_staged_update_file_cannot_be_swapped_while_held() {
    let dir = std::env::temp_dir().join(format!("ps-stage-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("setup.exe");
    let held = stage_file_locked(&path, b"MZ-original").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"MZ-original", "readers (the installer launch) still work");
    assert!(fs::write(&path, b"MZ-evil").is_err(), "no rewrite while held");
    assert!(fs::remove_file(&path).is_err(), "no delete while held");
    assert!(fs::rename(&path, dir.join("moved.exe")).is_err(), "no rename while held");
    assert_eq!(fs::read(&path).unwrap(), b"MZ-original");
    assert!(stage_file_locked(&path, b"other").is_err(), "an existing file is never overwritten");
    drop(held);
    fs::remove_file(&path).expect("the file is free again once the handle is gone");
    let _ = fs::remove_dir_all(&dir);
}

// A pre-release suffix is cut off its component, so a tag such as "2.1.5-rc1" is read as 2.1.5
// instead of 2.1.0.
#[test]
fn a_pre_release_suffix_does_not_zero_its_component() {
    assert!(version_newer("2.1.5-rc1", "2.1.4"));
    assert!(!version_newer("2.1.5-rc1", "2.1.5"));
    assert!(!version_newer("2.1.4", "2.1.5-rc1"));
}

// A reset that brings the two switches back to their shipped "on" must also redo what flipping
// them does: register the per-prompt hotkeys and re-plan the pill windows.
#[test]
fn the_expert_reset_redoes_the_hotkey_and_folder_effects() {
    let src = include_str!("../settings_cmds.rs").replace("\r\n", "\n");
    let body = &src[src.find("pub(crate) fn reset_expert(").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    assert!(body.contains("rearm_hotkeys(&app)"));
    assert!(body.contains("sync_float_windows"));
}

// Every early return after the staging folder exists removes it again: the guard is the one
// cleanup path, and it only lets go once the updater process has been started.
#[test]
fn a_failed_stage_is_removed() {
    let base = std::env::temp_dir().join(format!("ps-stagedir-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let gone = base.join("gone");
    let kept = base.join("kept");
    fs::create_dir_all(&gone).unwrap();
    fs::create_dir_all(&kept).unwrap();
    fs::write(gone.join("setup.exe"), b"MZ").unwrap();
    fs::write(kept.join("setup.exe"), b"MZ").unwrap();
    drop(StageDir { path: gone.clone(), keep: false });
    assert!(!gone.exists(), "an unfinished stage is removed with its files");
    let mut guard = StageDir { path: kept.clone(), keep: false };
    guard.keep = true;
    drop(guard);
    assert!(kept.join("setup.exe").exists(), "a stage whose updater was started stays");
    let _ = fs::remove_dir_all(&base);
}

// The staged files are held open without delete sharing: declared after the guard, they close
// first, so the folder removal succeeds.
#[cfg(windows)]
#[test]
fn a_stage_with_held_files_is_removed_once_they_close() {
    let dir = std::env::temp_dir().join(format!("ps-stagedir-held-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    {
        let _stage = StageDir { path: dir.clone(), keep: false };
        let _held = stage_file_locked(&dir.join("setup.exe"), b"MZ").unwrap();
    }
    assert!(!dir.exists());
}

#[test]
fn every_early_exit_of_the_install_goes_through_the_stage_guard() {
    let src = include_str!("../update.rs").replace("\r\n", "\n");
    let at = src.find("pub(crate) fn install_update_blocking(").unwrap();
    let rest = &src[at..];
    let body = &rest[..rest.find("\n}\n").unwrap()];
    let made = body.find("create_dir_all(&stage)").unwrap();
    let guard = body.find("StageDir").expect("the stage folder has a guard");
    let first_file = body.find("stage_file_locked(&installer").unwrap();
    assert!(made < guard && guard < first_file, "the guard exists before the first file is staged");
    assert!(!body.contains("remove_dir_all(&stage)"), "the guard is the only cleanup path");
}

// Hands out one piece per read and cancels `target` while the first one is on its way.
struct CancelDuringRead<'a> {
    cancel: &'a UpdateCancel,
    target: u64,
    reads: u32,
}

impl std::io::Read for CancelDuringRead<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.reads += 1;
        self.cancel.cancel(self.target);
        if self.reads > 3 {
            return Ok(0);
        }
        buf[..2].copy_from_slice(b"MZ");
        Ok(2)
    }
}

#[test]
fn a_cancel_during_the_download_stops_it_and_nothing_is_launched() {
    let cancel = UpdateCancel::new();
    let mut source = CancelDuringRead { cancel: &cancel, target: 5, reads: 0 };
    assert_eq!(read_installer(&mut source, &cancel, 5), Err("update-cancelled".to_string()));
    assert_eq!(source.reads, 1, "no piece is read after the cancel");
    let mut launched = false;
    let out = cancel.commit(5, || {
        launched = true;
        Ok(())
    });
    assert_eq!(out, Err("update-cancelled".to_string()));
    assert!(!launched);
}

#[test]
fn a_run_after_a_cancel_works_and_does_not_revive_the_old_one() {
    let cancel = UpdateCancel::new();
    cancel.cancel(5);
    let mut source = CancelDuringRead { cancel: &cancel, target: 5, reads: 0 };
    assert_eq!(read_installer(&mut source, &cancel, 6).unwrap(), b"MZMZMZ");
    assert_eq!(cancel.commit(6, || Ok(1)), Ok(1));
    assert!(cancel.check(5).is_err(), "the old run stays cancelled");
    // A cancel that arrives late, for an older run, leaves the newer one alone.
    cancel.cancel(4);
    assert!(cancel.check(5).is_err());
    assert!(cancel.check(6).is_ok());
}

// The download goes through the cancellable read, and the helper is started only inside the
// commit, after the last look at recordings and jobs.
#[test]
fn the_install_asks_for_a_cancel_around_the_download_and_the_launch() {
    let src = include_str!("../update.rs").replace("\r\n", "\n");
    let rest = &src[src.find("pub(crate) fn install_update_blocking(").unwrap()..];
    let body = &rest[..rest.find("\n}\n").unwrap()];
    assert!(body.contains("read_installer("));
    assert!(!body.contains("read_to_end"));
    let blocker = body.find("blocker()").unwrap();
    let commit = body.find("UPDATE_CANCEL.commit(run, || cmd.spawn()").expect("the launch is committed");
    assert!(blocker < commit);
    assert_eq!(body.matches(".spawn()").count(), 1, "the commit is the only launch");
}

fn assets(names: &[&str]) -> serde_json::Value {
    let list: Vec<_> = names
        .iter()
        .map(|n| serde_json::json!({ "name": n, "browser_download_url": format!("https://example.test/dl/{n}") }))
        .collect();
    serde_json::Value::Array(list)
}

// The installer is picked by its file name: the current "Prompt-Saver-Setup-<version>.exe" wins,
// the older "<name>_<version>_x64-setup.exe" is only a fallback for releases made before the rename.
#[test]
fn the_installer_pick_takes_the_new_name() {
    let a = assets(&["prompt-saver.exe", "Prompt-Saver-Setup-3.2.0.exe", "Prompt-Saver-Setup-3.2.0.exe.sha256", "Prompt-Saver-Setup-3.2.0.exe.sig"]);
    assert_eq!(pick_installer_url(&a).as_deref(), Some("https://example.test/dl/Prompt-Saver-Setup-3.2.0.exe"));
    let lower = assets(&["prompt-saver-setup-3.2.0.EXE"]);
    assert_eq!(pick_installer_url(&lower).as_deref(), Some("https://example.test/dl/prompt-saver-setup-3.2.0.EXE"), "case does not matter");
}

#[test]
fn the_installer_pick_falls_back_to_the_old_name() {
    let a = assets(&["prompt-saver.exe", "Prompt Saver_3.1.0_x64-setup.exe", "Prompt Saver_3.1.0_x64-setup.exe.sha256"]);
    assert_eq!(pick_installer_url(&a).as_deref(), Some("https://example.test/dl/Prompt Saver_3.1.0_x64-setup.exe"));
}

#[test]
fn the_installer_pick_prefers_the_new_name_over_the_old_one() {
    // The old-style file comes first in the list: the new name still wins.
    let a = assets(&["Prompt Saver_3.2.0_x64-setup.exe", "Prompt-Saver-Setup-3.2.0.exe"]);
    assert_eq!(pick_installer_url(&a).as_deref(), Some("https://example.test/dl/Prompt-Saver-Setup-3.2.0.exe"));
}

#[test]
fn the_installer_pick_ignores_sidecars_and_the_portable_exe() {
    let a = assets(&["prompt-saver.exe", "Prompt-Saver-Setup-3.2.0.exe.sha256", "Prompt-Saver-Setup-3.2.0.exe.sig", "notes.txt"]);
    assert_eq!(pick_installer_url(&a), None);
    assert_eq!(pick_installer_url(&serde_json::json!({})), None, "no asset list");
}

#[test]
fn an_update_that_left_the_old_version_is_reported() {
    assert_eq!(failed_update_version("1 9.9.9\r\n", "3.0.0").as_deref(), Some("9.9.9"));
    assert_eq!(failed_update_version("0 3.0.0\r\n", "3.0.0"), None, "installed");
    assert_eq!(failed_update_version("", "3.0.0"), None);
}

#[test]
fn a_failed_update_fetch_is_retried_soon() {
    assert_eq!(next_update_check(true), UPDATE_CHECK_INTERVAL);
    assert!(next_update_check(false) < Duration::from_secs(3600));
}

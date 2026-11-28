use super::*;
use super::data_lock_common::*;

#[test]
fn acquire_data_dir_lock_reads_a_fresh_foreign_lock_as_read_only() {
    let _g = DdlockGuard::capture();
    let dir = scratch_dir("ddlock", "fresh-foreign");
    write_data_dir_lock(
        &data_dir_lock_path(&dir),
        &DataDirLockInfo { host: "OTHER-PC".to_string(), pid: 999, seen: now_secs(), id: String::new(), beat: 0 },
    );
    acquire_data_dir_lock(&dir);
    assert!(DATA_DIR_READONLY.load(Ordering::Relaxed), "a fresh foreign lock must open the store read-only");
    assert_eq!(
        DATA_DIR_LOCK_HOST.lock().unwrap_or_else(|e| e.into_inner()).as_deref(),
        Some("OTHER-PC"),
        "the read-only banner needs the other machine's name"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn acquire_data_dir_lock_does_not_trust_the_other_machines_clock() {
    let _g = DdlockGuard::capture();
    let dir = scratch_dir("ddlock", "stale-foreign");
    let path = data_dir_lock_path(&dir);
    // A timestamp far in the past says nothing: this process has not watched the
    // lock stand still for the stale limit, so it is read-only for now.
    let old_seen = now_secs().saturating_sub(DATA_DIR_LOCK_STALE_SECS + 10);
    write_data_dir_lock(&path, &DataDirLockInfo { host: "OTHER-PC".to_string(), pid: 999, seen: old_seen, id: "x".into(), beat: 3 });
    acquire_data_dir_lock(&dir);
    assert!(DATA_DIR_READONLY.load(Ordering::Relaxed));
    assert_eq!(read_data_dir_lock(&path).unwrap().host, "OTHER-PC", "the foreign lock is left alone");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn acquire_data_dir_lock_never_treats_its_own_hostname_as_foreign() {
    let _g = DdlockGuard::capture();
    let dir = scratch_dir("ddlock", "own-host");
    // Same host, different (long-gone) pid and a timestamp that would count as
    // stale too (neither should matter); a crash-and-restart on THIS machine
    // is not the two-machine case this guards against, and single-instance
    // already rules out a second live process here.
    write_data_dir_lock(
        &data_dir_lock_path(&dir),
        &DataDirLockInfo { host: local_host_name(), pid: 424_242, seen: now_secs().saturating_sub(DATA_DIR_LOCK_STALE_SECS + 999), id: String::new(), beat: 0 },
    );
    acquire_data_dir_lock(&dir);
    assert!(!DATA_DIR_READONLY.load(Ordering::Relaxed), "this machine's own old lock must never lock this machine out");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn refresh_data_dir_lock_keeps_an_owned_lock_fresh() {
    let _g = DdlockGuard::capture();
    let dir = scratch_dir("ddlock", "owned-refresh");
    acquire_data_dir_lock(&dir); // claims it -- no prior lock file
    assert!(!DATA_DIR_READONLY.load(Ordering::Relaxed));
    let path = data_dir_lock_path(&dir);
    // Back-date the file the way a real clock tick would leave it just before
    // the next scheduler round is due.
    write_data_dir_lock(&path, &DataDirLockInfo { host: local_host_name(), pid: std::process::id(), seen: now_secs() - 25, id: lock_claim_id().to_string(), beat: 0 });
    refresh_data_dir_lock(&dir);
    let refreshed = read_data_dir_lock(&path).expect("refresh must not delete the lock file");
    assert!(now_secs().saturating_sub(refreshed.seen) < 5, "a round while owned must bring the timestamp back to now");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn refresh_data_dir_lock_never_touches_a_foreign_lock_while_read_only() {
    let _g = DdlockGuard::capture();
    let dir = scratch_dir("ddlock", "readonly-refresh");
    let path = data_dir_lock_path(&dir);
    let foreign_seen = now_secs();
    write_data_dir_lock(&path, &DataDirLockInfo { host: "OTHER-PC".to_string(), pid: 1, seen: foreign_seen, id: String::new(), beat: 0 });
    acquire_data_dir_lock(&dir); // becomes read-only against the fresh foreign lock
    assert!(DATA_DIR_READONLY.load(Ordering::Relaxed));
    refresh_data_dir_lock(&dir); // must be a no-op: this file is not ours to touch
    let after = read_data_dir_lock(&path).expect("a read-only round must not delete the other machine's lock");
    assert_eq!(after.host, "OTHER-PC");
    assert_eq!(after.seen, foreign_seen, "a read-only process must never rewrite the lock it does not own");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_read_only_tick_that_wins_the_lock_reports_a_takeover_and_keeps_the_flag_up() {
    let _g = DdlockGuard::capture();
    let dir = scratch_dir("ddlock", "takeover-tick");
    let path = data_dir_lock_path(&dir);
    write_data_dir_lock(&path, &DataDirLockInfo { host: "OTHER-PC".to_string(), pid: 1, seen: now_secs(), id: "other".to_string(), beat: 0 });
    acquire_data_dir_lock(&dir);
    assert!(DATA_DIR_READONLY.load(Ordering::Relaxed));
    assert!(!refresh_data_dir_lock(&dir), "a live foreign lock is no takeover");
    // The old owner is gone: what is left names this machine under another claim.
    write_data_dir_lock(&path, &DataDirLockInfo { host: local_host_name(), pid: 1, seen: now_secs(), id: "crashed-run".to_string(), beat: 0 });
    assert!(refresh_data_dir_lock(&dir), "winning the lock from the read-only state must be reported");
    assert!(DATA_DIR_READONLY.load(Ordering::Relaxed), "saves stay refused until the store has been replaced");
    assert!(DATA_DIR_LOCK_OWNED.load(Ordering::Relaxed));
    assert_eq!(read_data_dir_lock(&path).unwrap().id, lock_claim_id());
    assert!(!refresh_data_dir_lock(&dir), "the next tick is a plain owner refresh, not a second takeover");
    // The reload resolves the lock again (load_store -> acquire_data_dir_lock): that clears the flag.
    acquire_data_dir_lock(&dir);
    assert!(!DATA_DIR_READONLY.load(Ordering::Relaxed));
    assert!(DATA_DIR_LOCK_OWNED.load(Ordering::Relaxed));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_quiet_write_gate_follows_the_read_only_flag_for_background_jobs() {
    let _g = DdlockGuard::capture();
    DATA_DIR_READONLY.store(true, Ordering::Relaxed);
    assert!(data_dir_write_blocked_quiet(), "auto backup, backup rotation and the adopt offer stay out of a folder another machine owns");
}

// Eight paths: one for each provider's folder-name convention, one OneDrive
// path recognised only through its environment variable (business tenants
// rename the visible folder), and two ordinary local paths that must stay
// unrecognised.
#[test]
fn sync_folder_hint_recognises_known_cloud_folders_and_rejects_plain_ones() {
    assert_eq!(sync_folder_hint(Path::new(r"D:\Sync\OneDrive\PromptSaver")), Some("OneDrive"));
    assert_eq!(sync_folder_hint(Path::new(r"D:\Sync\Dropbox\PromptSaver")), Some("Dropbox"));
    assert_eq!(sync_folder_hint(Path::new(r"D:\Sync\Google Drive\PromptSaver")), Some("Google Drive"));
    assert_eq!(sync_folder_hint(Path::new(r"D:\Sync\GoogleDrive\PromptSaver")), Some("Google Drive"));
    assert_eq!(sync_folder_hint(Path::new(r"D:\Sync\iCloudDrive\PromptSaver")), Some("iCloud Drive"));
    assert_eq!(sync_folder_hint(Path::new(r"D:\Sync\Nextcloud\PromptSaver")), Some("Nextcloud"));
    assert_eq!(sync_folder_hint(Path::new(r"D:\Data\PromptSaver")), None);
    assert_eq!(sync_folder_hint(Path::new(r"D:\Backups\PromptSaver")), None);

    // The env-var path: a business tenant's OneDrive root is often renamed in
    // Explorer (e.g. "BGCoding") with nothing resembling "onedrive" in the
    // visible name, so only the environment variable catches it.
    let guard = EnvVarGuard::set("OneDrive", r"D:\Company\BGCoding");
    assert_eq!(sync_folder_hint(Path::new(r"D:\Company\BGCoding\PromptSaver")), Some("OneDrive"));
    drop(guard);
}

#[test]
fn startup_legacy_import_waits_for_the_lock() {
    let dir = scratch_dir("ddlock", "startup-import");
    let mut conn = db_conn_at(&dir).unwrap();
    let written = std::cell::RefCell::new(WrittenRows::new());
    let plan = || StartupWrites { legacy_import: Some((numbered_prompts(3), Settings::default())), ..Default::default() };
    assert!(write_sealed_json(&dir.join("prompts.json"), &numbered_prompts(3)));
    apply_startup_writes(&dir, &mut conn, &written, plan(), false);
    assert_eq!(prompt_rows(&conn), 0);
    assert!(dir.join("prompts.json").is_file(), "the legacy file stays until the import really ran");
    apply_startup_writes(&dir, &mut conn, &written, plan(), true);
    assert_eq!(prompt_rows(&conn), 3);
    assert!(!dir.join("prompts.json").exists());
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

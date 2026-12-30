use super::*;
use super::diff_writes_common::*;

// A backup that could never be restored (past MAX_INFLATED) must be refused at
// creation time, not silently produced and only discovered useless on the day
// it is actually needed.
#[test]
fn a_store_past_the_restore_ceiling_refuses_to_back_up() {
    assert!(!too_large_to_restore(MAX_INFLATED), "exactly at the ceiling must still be backable up");
    assert!(too_large_to_restore(MAX_INFLATED + 1), "one byte past the ceiling must refuse a backup nobody could ever restore");
}

// The test above only proves the pure ceiling function itself; it never proves
// do_backup's real production path (vacuum_and_check_size) actually runs VACUUM
// INTO the destination it then measures. MAX_INFLATED is 512 MB: deliberately
// far past any real store, and deliberately too large to manufacture in a fast
// unit test, so the reject path itself stays unexercised here; this proves the
// wiring on the path that IS practical to run for real: a normal-sized source
// actually gets vacuumed into `tmp`, not silently skipped or pointed at `src`.
#[test]
fn vacuum_and_check_size_writes_a_real_vacuumed_copy_at_tmp() {
    let dir = std::env::temp_dir().join(format!("{}-test-vacuum-size-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("data.db");
    let tmp = dir.join("data.db.tmp");
    {
        let conn = Connection::open(&src).unwrap();
        conn.execute_batch("CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL); INSERT INTO prompts VALUES('a', 0, 'x');").unwrap();
    }
    assert!(!tmp.exists());
    let result = vacuum_and_check_size(&src, &tmp);
    assert!(result.is_ok(), "a normal-sized store must not be rejected: {result:?}");
    assert!(tmp.exists(), "VACUUM INTO must have actually written the destination file");
    let conn = Connection::open(&tmp).unwrap();
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1, "the vacuumed copy must contain the real data, not an empty placeholder");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gzip_and_gunzip_stream_a_file_larger_than_the_copy_buffer() {
    let dir = scratch_dir("stream", "roundtrip");
    let raw = dir.join("raw.db");
    let data = stream_test_bytes(3 * 1024 * 1024 + 17);
    std::fs::write(&raw, &data).unwrap();
    let gz = dir.join("data.db.gz");
    gzip_to(&raw, &gz).unwrap();
    assert!(!dir.join("data.db.gz.part").exists(), "the temp file must be renamed away");
    let back = dir.join("back.db");
    gunzip_to(&gz, &back).unwrap();
    assert_eq!(std::fs::read(&back).unwrap(), data, "the round trip must be byte exact");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gzip_to_leaves_no_part_file_when_the_source_is_missing() {
    let dir = scratch_dir("stream", "gzfail");
    let gz = dir.join("data.db.gz");
    assert!(gzip_to(&dir.join("absent.db"), &gz).is_err());
    assert!(!gz.exists());
    assert!(!dir.join("data.db.gz.part").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gunzip_refuses_output_one_byte_above_the_cap_and_removes_it() {
    let dir = scratch_dir("stream", "cap");
    let raw = dir.join("raw.db");
    let data = stream_test_bytes(100_000);
    std::fs::write(&raw, &data).unwrap();
    let gz = dir.join("data.db.gz");
    gzip_to(&raw, &gz).unwrap();
    let out = dir.join("out.db");
    gunzip_to_capped(&gz, &out, data.len() as u64).expect("exactly at the cap is allowed");
    assert_eq!(std::fs::read(&out).unwrap().len(), data.len());
    let err = gunzip_to_capped(&gz, &out, data.len() as u64 - 1).unwrap_err();
    assert!(err.contains("expands"), "{err}");
    assert!(!out.exists(), "a refused inflate must not leave partial output");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gunzip_of_a_truncated_snapshot_fails_and_leaves_nothing() {
    let dir = scratch_dir("stream", "trunc");
    let raw = dir.join("raw.db");
    std::fs::write(&raw, stream_test_bytes(200_000)).unwrap();
    let gz = dir.join("data.db.gz");
    gzip_to(&raw, &gz).unwrap();
    let bytes = std::fs::read(&gz).unwrap();
    std::fs::write(&gz, &bytes[..bytes.len() / 2]).unwrap();
    let out = dir.join("out.db");
    assert!(gunzip_to(&gz, &out).is_err(), "a cut-off stream must never count as restored");
    assert!(!out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

// The store lock must be free while the copy is being packed, and still held
// while the point-in-time copy itself is taken.
#[test]
fn backup_releases_the_store_lock_before_packing() {
    let dir = scratch_dir("stream", "lock");
    {
        let conn = Connection::open(dir.join("data.db")).unwrap();
        conn.execute_batch("CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL); INSERT INTO prompts VALUES('a', 0, 'x');").unwrap();
    }
    let root = dir.join("backups");
    let store = std::sync::Mutex::new(0u8);
    let guard = store.lock().unwrap();
    let mut free_while_paused = false;
    let name = backup_released(guard, &dir, &root, 5, None, true, || {
        free_while_paused = store.try_lock().is_ok();
        // The backup folder may lie on a slow drive: nothing asks it while the store is locked.
        assert!(!root.exists(), "the backup folder was touched under the lock");
        assert_eq!(raw_copies(&dir), 1);
        assert!(backup_pending(&dir));
        assert!(retained_snapshot_refs(&dir, Some("")).all_unknown, "the copy may name any attachment");
    })
    .unwrap();
    assert_eq!(raw_copies(&dir), 0, "the raw copy must not be left behind");
    assert!(free_while_paused, "packing must run with the store lock released");
    let folder = root.join(&name);
    assert!(folder.join(BACKUP_DB_GZ).exists());
    assert!(!folder.join("data.db.tmp").exists(), "the raw copy must not be left behind");
    let check = dir.join("check.db");
    gunzip_to(&folder.join(BACKUP_DB_GZ), &check).unwrap();
    let n: i64 = Connection::open(&check).unwrap().query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
    // A failing snapshot frees the lock too.
    let guard = store.lock().unwrap();
    std::fs::write(dir.join("no-folder"), b"x").unwrap();
    let failed = backup_released(guard, &dir, &dir.join("no-folder"), 5, None, true, || {});
    assert!(failed.is_err(), "a backup folder that cannot be made");
    assert_eq!(raw_copies(&dir), 0, "a failed backup leaves no raw copy either");
    let guard = store.lock().unwrap();
    let err = backup_released(guard, &dir.join("nowhere"), &root, 5, None, true, || {}).unwrap_err();
    assert_eq!(err, "no-store");
    assert!(store.try_lock().is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_full_backup_file_is_written_from_a_copy_without_leftover_receiver_secrets() {
    let src = vault_source();
    let body = fn_text(&src, "export_all");
    let strip = body.find("strip_remote_secrets(&mut backup_settings.ui_texts)").expect("export_all must strip the leftover receiver secrets");
    let write = body.find("Backup {").expect("export_all builds the backup value");
    assert!(strip < write, "the secrets must be stripped before the backup value is built");
    assert!(body.contains("settings: backup_settings"), "the backup must carry the stripped copy, not the live settings");
}

#[test]
fn rotation_ignores_an_incomplete_folder_and_keeps_good_snapshots() {
    let dir = scratch_dir("stream", "rotate-incomplete");
    fake_snapshot(&dir, "2026-01-01_10-00-00");
    fake_snapshot(&dir, "2026-01-02_10-00-00");
    // Newer than both, but still being packed: only the raw copy exists.
    let pending = dir.join("2026-01-03_10-00-00");
    std::fs::create_dir_all(&pending).unwrap();
    std::fs::write(pending.join("data.db.tmp"), b"raw").unwrap();
    rotate_backups_at(&dir, 2, None, &[]);
    assert!(dir.join("2026-01-01_10-00-00").exists(), "a good snapshot must not be dropped for an incomplete folder");
    assert!(dir.join("2026-01-02_10-00-00").exists());
    assert!(pending.exists(), "the folder being packed is not rotation's to delete");
    assert_eq!(list_backups_impl_at(&dir).len(), 2, "the list shows complete snapshots only");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_restore_safety_snapshot_never_rotates_away_the_chosen_snapshot() {
    let dir = scratch_dir("stream", "rotate-protect");
    let root = dir.join("backups");
    fake_snapshot(&root, "2026-01-01_10-00-00");
    fake_snapshot(&root, "2026-01-02_10-00-00");
    fake_snapshot(&root, "2026-01-03_10-00-00");
    {
        let conn = Connection::open(dir.join("data.db")).unwrap();
        conn.execute_batch("CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);")
            .unwrap();
    }
    // The list is full: the safety snapshot pushes the oldest out, which is
    // exactly the one being restored.
    do_backup_protecting_at(&dir, &root, 2, None, "2026-01-01_10-00-00", true).unwrap();
    assert!(root.join("2026-01-01_10-00-00").exists(), "the snapshot being restored must survive the rotation");
    assert!(!root.join("2026-01-02_10-00-00").exists(), "other old snapshots still rotate out");
    // Without a protected name the oldest goes, as before.
    do_backup_at(&dir, &root, 2, None, true).unwrap();
    assert!(!root.join("2026-01-01_10-00-00").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

// Twelve snapshots, a kept number of ten: one asked-for backup of a locked store joins them.
#[test]
fn a_locked_store_keeps_every_snapshot_and_takes_none_by_itself() {
    let dir = scratch_dir("stream", "rotate-locked");
    let root = dir.join("backups");
    for day in 1..=12 {
        fake_snapshot(&root, &format!("2026-01-{day:02}_10-00-00"));
    }
    {
        let conn = Connection::open(dir.join("data.db")).unwrap();
        conn.execute_batch("CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);")
            .unwrap();
    }
    for (settings_locked, prompts_locked) in [(true, false), (false, true), (true, true)] {
        let allowed = backup_rotation_allowed(settings_locked, prompts_locked);
        assert!(!allowed);
        assert!(!auto_backup_is_due(allowed, None, 6), "no automatic snapshot of an unreadable store");
    }
    assert!(auto_backup_is_due(backup_rotation_allowed(false, false), None, 6));
    // What the window's "back up now" passes on for such a library.
    let locked = Store {
        prompts: Vec::new(),
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: true,
        search_index: Default::default(),
        written: Default::default(),
    };
    assert!(!rotation_allowed_for(&locked));
    do_backup_at(&dir, &root, 10, None, rotation_allowed_for(&locked)).unwrap();
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 13);
    // A failure while packing: nothing is rotated and the half-made folder goes.
    let pending = backup_snapshot(&dir).unwrap();
    std::fs::remove_file(&pending.tmp).unwrap();
    assert!(backup_pack(pending, &root, 10, None, true).is_err());
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 13);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn startup_cleanup_never_removes_a_folder_that_is_not_stamp_named() {
    let dir = scratch_dir("stream", "cleanup-foreign");
    for name in ["2024", "2023-05"] {
        let own = dir.join(name);
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("photo.txt"), b"mine").unwrap();
    }
    cleanup_incomplete_backups(&dir, Duration::ZERO, None);
    for name in ["2024", "2023-05"] {
        assert!(dir.join(name).join("photo.txt").exists(), "{name} is the user's own folder");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// A shared backup folder may hold another tool's stamp-named folders (photos, camera dumps).
#[test]
fn startup_cleanup_keeps_a_stamp_named_folder_with_foreign_files() {
    let dir = scratch_dir("stream", "cleanup-foreign-stamp");
    let foreign = dir.join("2024-05-01_12-30-00");
    std::fs::create_dir_all(&foreign).unwrap();
    std::fs::write(foreign.join("photo.txt"), b"mine").unwrap();
    let ours = dir.join("2024-05-02_12-30-00");
    std::fs::create_dir_all(&ours).unwrap();
    std::fs::write(ours.join("data.db.tmp"), b"raw").unwrap();
    std::fs::write(ours.join(BACKUP_COUNT_FILE), b"3").unwrap();
    cleanup_incomplete_backups(&dir, Duration::ZERO, None);
    assert!(foreign.join("photo.txt").exists(), "a folder with foreign files is never removed");
    assert!(!ours.exists(), "a folder of only our own leftovers still goes");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn startup_cleanup_removes_leftovers_and_keeps_complete_snapshots() {
    let dir = scratch_dir("stream", "cleanup");
    fake_snapshot(&dir, "2026-01-01_10-00-00");
    let good = dir.join("2026-01-01_10-00-00");
    std::fs::write(good.join("data.db.tmp"), b"raw").unwrap();
    std::fs::write(good.join("data.db.gz.part"), b"half").unwrap();
    for stray in ["count.tmp", "names.tmp", "purge.tmp"] {
        std::fs::write(good.join(stray), b"unpacked library").unwrap();
    }
    let broken = dir.join("2026-01-02_10-00-00");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join("data.db.tmp"), b"raw").unwrap();
    // Too fresh to be sure it is abandoned: untouched.
    cleanup_incomplete_backups(&dir, Duration::from_secs(3600), None);
    assert!(broken.exists());
    assert!(good.join("data.db.tmp").exists());
    cleanup_incomplete_backups(&dir, Duration::ZERO, None);
    assert!(!broken.exists(), "a folder without a snapshot is removed");
    assert!(!good.join("data.db.tmp").exists());
    assert!(!good.join("data.db.gz.part").exists());
    for stray in ["count.tmp", "names.tmp", "purge.tmp"] {
        assert!(!good.join(stray).exists(), "{stray} is swept");
    }
    assert!(good.join(BACKUP_DB_GZ).exists(), "a complete snapshot is never touched");
    let _ = std::fs::remove_dir_all(&dir);
}

fn raw_copies(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(STAGED_BACKUP_PREFIX)).count()
}

#[test]
fn the_raw_copy_of_a_cut_off_backup_is_the_apps_to_remove() {
    let dir = scratch_dir("stream", "stale-raw-copy");
    std::fs::create_dir_all(&dir).unwrap();
    let raw = format!("{STAGED_BACKUP_PREFIX}-{}", gen_id());
    assert!(is_store_side_file(&raw));
    assert!(!is_store_side_file(&format!("{STAGED_BACKUP_PREFIX}-mine")));
    std::fs::write(dir.join(&raw), b"x").unwrap();
    std::fs::write(dir.join("data.db"), b"x").unwrap();
    remove_stale_staged_backups(&dir, Duration::from_secs(3600));
    assert!(dir.join(&raw).exists(), "a running backup keeps its copy");
    remove_stale_staged_backups(&dir, Duration::ZERO);
    assert!(!dir.join(&raw).exists());
    assert!(dir.join("data.db").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

// These need a running app, so the order is read from the source.
#[test]
fn the_backup_folder_is_looked_up_before_the_store_is_locked() {
    let backups = include_str!("../backups.rs");
    let callers = include_str!("../cli_callers.rs");
    for (src, from, lookups) in [
        (backups, "pub(crate) fn auto_backup_tick", &["backups_dir(app), newest_backup_age(app)"][..]),
        (backups, "pub(crate) async fn create_backup", &["backups_dir(&app)"][..]),
        (callers, "let incoming = match &cmd", &["crate::backups_dir(app)"][..]),
    ] {
        let body = &src[src.find(from).unwrap()..];
        let locked = body.find("= lock(&state)").unwrap();
        for lookup in lookups {
            assert!(body.find(lookup).is_some_and(|at| at < locked), "{from}: {lookup}");
        }
    }
}

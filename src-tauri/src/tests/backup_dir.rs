use super::*;

#[test]
fn backups_dir_falls_back_to_the_data_folder_without_a_usable_choice() {
    let data = scratch_dir("bdir", "resolve-data");
    let default = data.join("backups");
    assert_eq!(resolve_backups_dir(&data, ""), default);
    assert_eq!(resolve_backups_dir(&data, "   "), default, "blank text is no choice");
    assert_eq!(resolve_backups_dir(&data, "relative\\folder"), default, "a relative path is never taken");
    let gone = data.join("missing-drive").join("snapshots");
    assert_eq!(resolve_backups_dir(&data, &gone.to_string_lossy()), default, "a folder that vanished falls back");
}

#[test]
fn backups_dir_uses_an_existing_chosen_folder() {
    let data = scratch_dir("bdir", "resolve-pick-data");
    let pick = scratch_dir("bdir", "resolve-pick-target");
    assert_eq!(resolve_backups_dir(&data, &pick.to_string_lossy()), pick);
    assert_eq!(resolve_backups_dir(&data, &format!("  {}  ", pick.to_string_lossy())), pick, "surrounding blanks are ignored");
}

#[test]
fn moving_snapshots_carries_only_snapshot_folders() {
    let old = scratch_dir("bdir", "move-old");
    let new = scratch_dir("bdir", "move-new");
    diff_writes_common::fake_snapshot(&old, "2026-01-01_10-00-00");
    diff_writes_common::fake_snapshot(&old, "2026-01-02_10-00-00");
    fs::write(old.join("notes.txt"), b"mine").unwrap();
    fs::create_dir_all(old.join("not a snapshot")).unwrap();
    fs::create_dir_all(old.join("2024")).unwrap();
    fs::write(old.join("2024").join("photo.txt"), b"mine").unwrap();

    let outcome = move_snapshots(&old, &new, None);

    assert_eq!((outcome.moved, outcome.left), (2, 0));
    assert!(old.join("2024").join("photo.txt").exists(), "an all-digit folder of the user stays where it is");
    assert!(!new.join("2024").exists());
    assert!(new.join("2026-01-01_10-00-00").join(BACKUP_DB_GZ).exists());
    assert!(new.join("2026-01-02_10-00-00").join(BACKUP_DB_GZ).exists());
    assert!(!old.join("2026-01-01_10-00-00").exists(), "a moved snapshot leaves the old folder");
    assert!(old.join("notes.txt").exists(), "a foreign file stays where it is");
    assert!(old.join("not a snapshot").exists(), "a foreign folder stays where it is");
    assert!(!new.join("notes.txt").exists() && !new.join("not a snapshot").exists());
}

// What a quit leaves behind in the new folder, step by step: the folder, the first copy still
// under its temp name, some files placed and the database not yet.
#[test]
fn a_move_cut_off_before_the_database_arrived_is_taken_up_again() {
    let name = "2026-01-01_10-00-00";
    let steps: [&[&str]; 3] = [&[], &["data.db.gz.copying"], &["count.txt", "data.db.gz.copying"]];
    for (step, left_behind) in steps.iter().enumerate() {
        let old = scratch_dir("bdir", &format!("move-cut-old-{step}"));
        let new = scratch_dir("bdir", &format!("move-cut-new-{step}"));
        diff_writes_common::fake_snapshot(&old, name);
        fs::write(old.join(name).join("count.txt"), b"3").unwrap();
        fs::create_dir_all(new.join(name)).unwrap();
        for file in *left_behind {
            let content: &[u8] = if *file == "count.txt" { b"3" } else { b"half" };
            fs::write(new.join(name).join(file), content).unwrap();
        }
        assert_eq!(move_snapshots(&old, &new, None), SnapshotMove { moved: 1, left: 0 }, "step {step}");
        assert_eq!(fs::read(new.join(name).join(BACKUP_DB_GZ)).unwrap(), b"x");
        assert_eq!(fs::read(new.join(name).join("count.txt")).unwrap(), b"3");
        assert!(!new.join(name).join("data.db.gz.copying").exists() && !old.join(name).exists());
    }
}

#[test]
fn a_folder_that_is_not_a_cut_off_copy_is_never_copied_into() {
    let name = "2026-01-01_10-00-00";
    // A database (the move got that far), another writer at work, a file of someone else.
    for (step, file) in [BACKUP_DB_GZ, "data.db", "data.db.tmp", "photo.jpg"].into_iter().enumerate() {
        let old = scratch_dir("bdir", &format!("move-keep-old-{step}"));
        let new = scratch_dir("bdir", &format!("move-keep-new-{step}"));
        diff_writes_common::fake_snapshot(&old, name);
        fs::create_dir_all(new.join(name)).unwrap();
        fs::write(new.join(name).join(file), b"theirs").unwrap();
        assert_eq!(move_snapshots(&old, &new, None), SnapshotMove { moved: 0, left: 1 }, "{file}");
        assert_eq!(fs::read(new.join(name).join(file)).unwrap(), b"theirs");
        assert!(old.join(name).join(BACKUP_DB_GZ).exists());
    }
}

#[test]
fn a_resumed_copy_that_fails_removes_nothing() {
    let name = "2026-01-01_10-00-00";
    let old = scratch_dir("bdir", "move-fail-old");
    let new = scratch_dir("bdir", "move-fail-new");
    diff_writes_common::fake_snapshot(&old, name);
    fs::write(old.join(name).join("count.txt"), b"3").unwrap();
    fs::create_dir_all(new.join(name)).unwrap();
    // Same name, other content: the copy stops there.
    fs::write(new.join(name).join("count.txt"), b"other").unwrap();
    assert_eq!(move_snapshots(&old, &new, None), SnapshotMove { moved: 0, left: 1 });
    assert_eq!(fs::read(new.join(name).join("count.txt")).unwrap(), b"other");
    assert!(old.join(name).join(BACKUP_DB_GZ).exists() && old.join(name).join("count.txt").exists());
}

// Cut off while the old folder was being removed: the copy in the new one is complete.
#[test]
fn a_half_removed_old_folder_leaves_the_complete_copy_alone() {
    let name = "2026-01-01_10-00-00";
    let old = scratch_dir("bdir", "move-removing-old");
    let new = scratch_dir("bdir", "move-removing-new");
    diff_writes_common::fake_snapshot(&new, name);
    fs::write(new.join(name).join("count.txt"), b"3").unwrap();
    fs::create_dir_all(old.join(name)).unwrap();
    fs::write(old.join(name).join("count.txt"), b"3").unwrap();
    assert_eq!(move_snapshots(&old, &new, None), SnapshotMove::default());
    assert!(new.join(name).join(BACKUP_DB_GZ).exists() && new.join(name).join("count.txt").exists());
}

#[test]
fn moving_snapshots_never_overwrites_a_snapshot_of_the_same_name() {
    let old = scratch_dir("bdir", "move-clash-old");
    let new = scratch_dir("bdir", "move-clash-new");
    diff_writes_common::fake_snapshot(&old, "2026-01-01_10-00-00");
    diff_writes_common::fake_snapshot(&old, "2026-01-02_10-00-00");
    diff_writes_common::fake_snapshot(&new, "2026-01-01_10-00-00");
    fs::write(new.join("2026-01-01_10-00-00").join(BACKUP_DB_GZ), b"theirs").unwrap();

    let outcome = move_snapshots(&old, &new, None);

    assert_eq!((outcome.moved, outcome.left), (1, 1));
    assert_eq!(fs::read(new.join("2026-01-01_10-00-00").join(BACKUP_DB_GZ)).unwrap(), b"theirs");
    assert!(old.join("2026-01-01_10-00-00").exists(), "the clashing one stays in the old folder");
}

// A complete copy in the new folder is a moved snapshot even when something keeps the old folder
// from being deleted (here an open handle that forbids deleting): it is not "left behind".
#[cfg(windows)]
#[test]
fn a_snapshot_whose_old_folder_cannot_be_removed_still_counts_as_moved() {
    use std::os::windows::fs::OpenOptionsExt;
    let old = scratch_dir("bdir", "move-held-old");
    let new = scratch_dir("bdir", "move-held-new");
    diff_writes_common::fake_snapshot(&old, "2026-01-01_10-00-00");
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1) // FILE_SHARE_READ: others may read it, none may delete or rename it
        .open(old.join("2026-01-01_10-00-00").join(BACKUP_DB_GZ))
        .unwrap();

    let outcome = move_snapshots(&old, &new, None);
    drop(held);

    assert_eq!((outcome.moved, outcome.left), (1, 0));
    assert!(new.join("2026-01-01_10-00-00").join(BACKUP_DB_GZ).exists(), "the copy is complete");
    assert!(old.join("2026-01-01_10-00-00").exists(), "the held source stays: that is the case under test");
}

#[test]
fn moving_snapshots_from_a_missing_folder_moves_nothing() {
    let new = scratch_dir("bdir", "move-missing-new");
    let old = new.join("never-made");
    let outcome = move_snapshots(&old, &new, None);
    assert_eq!((outcome.moved, outcome.left), (0, 0));
}

#[test]
fn moving_snapshots_into_themselves_is_refused() {
    let old = scratch_dir("bdir", "move-nest-old");
    diff_writes_common::fake_snapshot(&old, "2026-01-01_10-00-00");
    assert!(!backup_dir_change_allowed(&old, &old.join("inner")), "a folder inside the old one would swallow it");
    assert!(!backup_dir_change_allowed(&old, &old));
    let other = scratch_dir("bdir", "move-nest-other");
    assert!(backup_dir_change_allowed(&old, &other));
}

#[test]
fn same_drive_compares_the_drive_letter_ignoring_case() {
    assert!(same_drive(Path::new("C:\\Users\\Public\\example\\data"), Path::new("c:\\Backups")));
    assert!(!same_drive(Path::new("C:\\Users\\Public\\example\\data"), Path::new("D:\\Backups")));
    assert!(same_drive(Path::new("\\\\nas\\share\\a"), Path::new("\\\\NAS\\share\\b")));
    assert!(!same_drive(Path::new("\\\\nas\\share\\a"), Path::new("C:\\b")));
}

#[test]
fn backup_folder_is_a_protected_machine_setting() {
    assert!(is_protected_folder_key("backupDir"));
    assert!(is_machine_text_key("backupDir"), "never part of a settings export or import");
    let mut s = Settings::default();
    s.ui_texts.insert("backupDir".into(), "D:\\Snapshots".into());
    s.ui_texts.insert("copyFont".into(), "Consolas".into());
    let payload = settings_only_payload(&s);
    assert!(!payload.ui_texts.contains_key("backupDir"), "the export leaves the folder out");
    assert!(payload.ui_texts.contains_key("copyFont"));
}

#[test]
fn a_settings_reset_keeps_the_backup_folder() {
    let mut s = Settings::default();
    s.ui_texts.insert("backupDir".into(), "D:\\Snapshots".into());
    s.ui_texts.insert("copyFont".into(), "Consolas".into());
    s.ui_texts.insert(crate::whisper_move::DIR_KEY.into(), "D:\\Models".into());
    let fresh = settings_after_reset(&s);
    assert_eq!(fresh.ui_texts.get(crate::whisper_move::DIR_KEY).map(String::as_str), Some("D:\\Models"), "nor the speech models");
    assert_eq!(fresh.ui_texts.get("backupDir").map(String::as_str), Some("D:\\Snapshots"), "snapshots must not be stranded by a reset");
    assert!(!fresh.ui_texts.contains_key("copyFont"));
    reset_expert_settings(&mut s);
    assert_eq!(s.ui_texts.get("backupDir").map(String::as_str), Some("D:\\Snapshots"));
    assert!(!s.ui_texts.contains_key("copyFont"));
}

#[test]
fn a_backup_folder_another_program_holds_is_told_apart_from_other_failures() {
    use std::io::{Error, ErrorKind};
    assert_eq!(backup_io_error_key(&Error::from(ErrorKind::PermissionDenied)), "backup-in-use");
    assert_eq!(backup_io_error_key(&Error::from_raw_os_error(32)), "backup-in-use", "sharing violation");
    assert_eq!(backup_io_error_key(&Error::from_raw_os_error(5)), "backup-in-use", "access denied");
    assert_eq!(backup_io_error_key(&Error::from_raw_os_error(33)), "backup-in-use", "lock violation");
    assert_eq!(backup_io_error_key(&Error::from(ErrorKind::InvalidInput)), "backup-delete-failed");
    assert_eq!(backup_io_error_key(&Error::from_raw_os_error(112)), "backup-delete-failed", "disk full");
}

// Sweeps a data folder whose library names no attachment at all.
fn sweep_data(data: &std::path::Path, chosen: Option<&str>) {
    let empty = std::collections::HashSet::new();
    sweep_attachments_in(data, chosen, &empty, || Some(std::collections::HashSet::new()));
}

fn attachment(data: &std::path::Path, name: &str) -> std::path::PathBuf {
    let files = data.join("files");
    fs::create_dir_all(&files).unwrap();
    let path = files.join(format!("p1760000000000000000_0_{name}"));
    fs::write(&path, b"x").unwrap();
    path
}

#[test]
fn a_chosen_folder_that_is_away_keeps_the_attachments_of_its_snapshots() {
    let data = scratch_dir("bdir", "sweep-away-data");
    let pick = scratch_dir("bdir", "sweep-away-pick");
    let away = pick.with_extension("away");
    let _ = fs::remove_dir_all(&away);
    let chosen = pick.to_string_lossy().to_string();
    let named = attachment(&data, "x.png");
    super::trash_tests::write_snapshot(&pick, "2026-01-01_00-00-00", &[&named]);
    fs::rename(&pick, &away).unwrap();
    sweep_data(&data, Some(&chosen));
    assert!(named.exists(), "the snapshot naming it is only out of reach");
    fs::rename(&away, &pick).unwrap();
    let loose = attachment(&data, "loose.png");
    sweep_data(&data, Some(&chosen));
    assert!(named.exists() && !loose.exists(), "back in reach, only the unnamed file goes");
}

#[test]
fn a_snapshot_left_in_the_data_folder_keeps_its_attachment_after_a_switch() {
    let data = scratch_dir("bdir", "sweep-left-data");
    let pick = scratch_dir("bdir", "sweep-left-pick");
    let left = attachment(&data, "left.png");
    let moved = attachment(&data, "moved.png");
    let loose = attachment(&data, "loose.png");
    super::trash_tests::write_snapshot(&data.join("backups"), "2026-01-01_00-00-00", &[&left]);
    super::trash_tests::write_snapshot(&pick, "2026-01-02_00-00-00", &[&moved]);
    sweep_data(&data, Some(&pick.to_string_lossy()));
    assert!(left.exists(), "a snapshot that stayed behind still names it");
    assert!(moved.exists());
    assert!(!loose.exists());
}

#[test]
fn unreadable_settings_leave_every_attachment() {
    let data = scratch_dir("bdir", "sweep-locked-data");
    let file = attachment(&data, "x.png");
    sweep_data(&data, None);
    assert!(file.exists(), "which folder holds the snapshots is unknown");
}

#[test]
fn a_backup_folder_that_cannot_be_listed_leaves_every_attachment() {
    let data = scratch_dir("bdir", "sweep-unlisted-data");
    // A file where the folder belongs: listing it fails with something other than "not found".
    fs::write(data.join("backups"), b"x").unwrap();
    let file = attachment(&data, "x.png");
    sweep_data(&data, Some(""));
    assert!(file.exists());
}

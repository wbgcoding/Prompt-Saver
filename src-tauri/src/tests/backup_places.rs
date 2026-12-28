// Several libraries on one backup folder, and snapshots that lie elsewhere than the chosen folder.
use super::*;
use super::diff_writes_common::fake_snapshot;

const OLD: &str = "2026-01-01_10-00-00";
const NEWER: &str = "2026-01-02_10-00-00";

fn library(tag: &str) -> PathBuf {
    let data = scratch_dir("bplaces", tag);
    db_conn_at(&data).unwrap();
    data
}

fn marked(root: &Path, name: &str, owner: &str) {
    fake_snapshot(root, name);
    mark_snapshot(&root.join(name), Some(owner));
}

fn names(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    out.sort();
    out
}

#[test]
fn the_library_id_is_made_once_and_written_into_each_snapshot() {
    let data = library("owner");
    assert_eq!(backup_owner_id(&data), None);
    let id = ensure_backup_owner_id(&data).unwrap();
    assert_eq!(id.len(), 32);
    assert_eq!(ensure_backup_owner_id(&data).as_deref(), Some(id.as_str()));
    let root = data.join("backups");
    let made = backup_pack(backup_snapshot(&data, &root).unwrap(), &root, 5, None, true).unwrap();
    assert_eq!(fs::read_to_string(root.join(made).join(BACKUP_OWNER_FILE)).unwrap(), id);
}

#[test]
fn another_librarys_fresh_snapshot_does_not_make_the_own_backup_fresh() {
    let root = scratch_dir("bplaces", "due");
    marked(&root, NEWER, "theirs");
    assert!(own_snapshot_stamps(&root, Some("ours")).is_empty());
    assert_eq!(newest_stamp_age(stamp_secs(NEWER).unwrap(), &own_snapshot_stamps(&root, Some("ours"))), None);
    // One from before the marks counts as own, and so does the own one.
    fake_snapshot(&root, OLD);
    marked(&root, "2026-01-03_10-00-00", "ours");
    assert_eq!(own_snapshot_stamps(&root, Some("ours")).len(), 2);
}

#[test]
fn thinning_leaves_the_snapshots_of_another_library() {
    let root = scratch_dir("bplaces", "rotate");
    for day in 10..20 {
        marked(&root, &format!("2026-01-{day}_10-00-00"), "theirs");
    }
    marked(&root, OLD, "ours");
    marked(&root, NEWER, "ours");
    rotate_backups_at(&root, 1, None, &[NEWER]);
    assert_eq!(names(&root).len(), 11, "ten of theirs, one of ours");
    assert!(root.join(NEWER).exists() && !root.join(OLD).exists());
}

// A folder in the mark's place: the read fails, and not because there is no mark.
#[test]
fn a_snapshot_whose_mark_cannot_be_read_is_left_alone() {
    let root = scratch_dir("bplaces", "unreadable-mark");
    fake_snapshot(&root, OLD);
    fs::create_dir_all(root.join(OLD).join(BACKUP_OWNER_FILE)).unwrap();
    marked(&root, NEWER, "ours");
    marked(&root, "2026-01-03_10-00-00", "ours");
    assert_eq!(snapshot_owner(&root.join(OLD), Some("ours")), SnapshotOwner::Unknown);
    assert_eq!(own_snapshot_stamps(&root, Some("ours")).len(), 2);
    rotate_backups_at(&root, 1, None, &["2026-01-03_10-00-00"]);
    assert_eq!(names(&root), [OLD, "2026-01-03_10-00-00"]);
    let new = scratch_dir("bplaces", "unreadable-mark-new");
    assert_eq!(move_snapshots(&root, &new, Some("ours")), SnapshotMove { moved: 1, left: 1 });
    assert_eq!(names(&root), [OLD]);
}

#[test]
fn the_start_up_clean_up_leaves_what_another_library_is_writing() {
    let root = scratch_dir("bplaces", "incomplete");
    for (name, owner) in [(OLD, "theirs"), (NEWER, "ours")] {
        touch(&root.join(name).join("data.db.tmp"));
        mark_snapshot(&root.join(name), Some(owner));
    }
    cleanup_incomplete_backups(&root, Duration::ZERO, Some("ours"));
    assert_eq!(names(&root), [OLD]);
}

#[test]
fn a_folder_change_moves_own_snapshots_and_counts_the_one_being_written() {
    let data = library("change");
    let id = ensure_backup_owner_id(&data).unwrap();
    let (old, new) = (scratch_dir("bplaces", "change-old"), scratch_dir("bplaces", "change-new"));
    marked(&old, OLD, &id);
    marked(&old, "2026-01-05_10-00-00", "theirs");
    touch(&old.join(NEWER).join("data.db.tmp"));
    mark_snapshot(&old.join(NEWER), Some(&id));
    assert!(set_earlier_backup_dir(&data, &old, true));
    assert_eq!(move_snapshots_listed(&data, &old, &new), SnapshotMove { moved: 1, left: 1 });
    assert_eq!(earlier_backup_dirs(&data), std::slice::from_ref(&old), "one is still over there");
    // It was packed in the old folder: the next round fetches it and drops the folder.
    fs::remove_file(old.join(NEWER).join("data.db.tmp")).unwrap();
    fake_snapshot(&old, NEWER);
    gather_snapshots(&data, &new);
    assert_eq!(names(&new), [OLD, NEWER]);
    assert_eq!(names(&old), ["2026-01-05_10-00-00"], "theirs stays");
    assert!(earlier_backup_dirs(&data).is_empty());
}

#[test]
fn an_old_folder_that_cannot_be_listed_stays_on_the_list() {
    let data = library("unlisted");
    let new = scratch_dir("bplaces", "unlisted-new");
    // A plain file where the folder was: listing it fails, and not because it is missing.
    let old = data.join("not-a-folder");
    touch(&old);
    assert!(set_earlier_backup_dir(&data, &old, true));
    assert_eq!(move_snapshots_listed(&data, &old, &new), SnapshotMove { moved: 0, left: 1 });
    assert_eq!(earlier_backup_dirs(&data), std::slice::from_ref(&old));
    assert_eq!(move_snapshots(&data.join("gone"), &new, None), SnapshotMove::default(), "a missing folder holds nothing");
    for code in [53, 67] {
        assert!(!folder_is_missing(&std::io::Error::from_raw_os_error(code)), "a dropped share is not an empty folder");
    }
}

#[test]
fn snapshots_made_while_the_folder_was_away_follow_once_it_is_back() {
    let data = library("away");
    let chosen = data.join("usb");
    let text = chosen.to_string_lossy().into_owned();
    assert_eq!(unreachable_backup_dir(&data, &text), Some(text.clone()));
    let stand_in = resolve_backups_dir(&data, &text);
    fake_snapshot(&stand_in, OLD);
    fs::create_dir_all(&chosen).unwrap();
    assert_eq!(unreachable_backup_dir(&data, &text), None);
    assert_eq!(unreachable_backup_dir(&data, ""), None);
    gather_snapshots(&data, &resolve_backups_dir(&data, &text));
    assert_eq!(names(&chosen), [OLD]);
}

#[test]
fn an_earlier_folder_is_given_up_only_after_nobody_reached_it_for_long() {
    let data = library("give-up");
    let (old, current) = (scratch_dir("bplaces", "give-up-old"), scratch_dir("bplaces", "give-up-new"));
    // The same name on both sides: the snapshot stays behind.
    fake_snapshot(&old, OLD);
    fake_snapshot(&current, OLD);
    let listed_days_ago = |dir: &Path, days: i64| {
        let at = now_secs() as i64 - days * 86_400;
        let json = serde_json::to_string(&std::collections::BTreeMap::from([(dir.to_string_lossy().into_owned(), at)])).unwrap();
        let conn = db_conn_at(&data).unwrap();
        conn.execute("INSERT OR REPLACE INTO meta(key, value) VALUES('backup_dirs_earlier', ?1)", params![json]).unwrap();
    };
    listed_days_ago(&old, 200);
    gather_snapshots(&data, &current);
    let away = data.join("unplugged");
    fs::rename(&old, &away).unwrap();
    gather_snapshots(&data, &current);
    assert_eq!(earlier_backup_dirs(&data), std::slice::from_ref(&old), "it was in reach just now");
    // A clock set back reads as a time still to come.
    listed_days_ago(&old, -30);
    gather_snapshots(&data, &current);
    assert_eq!(earlier_backup_dirs(&data), std::slice::from_ref(&old));
    listed_days_ago(&old, 200);
    gather_snapshots(&data, &current);
    assert!(earlier_backup_dirs(&data).is_empty(), "never reached since then");
}

// The clean-up of attachments asks every folder that still holds snapshots.
#[test]
fn an_attachment_named_only_in_an_earlier_backup_folder_stays() {
    let data = library("earlier");
    let file = data.join("files").join("p1760000000000000000_0_x.png");
    touch(&file);
    let p = Prompt { id: "p".into(), file_path: file.to_string_lossy().into_owned(), ..Default::default() };
    let conn = db_conn_at(&data).unwrap();
    conn.execute("INSERT INTO prompts(id, ord, data) VALUES (?1, 0, ?2)", params![p.id, enc_str(&serde_json::to_string(&p).unwrap())]).unwrap();
    let old = scratch_dir("bplaces", "earlier-old");
    backup_pack(backup_snapshot(&data, &old).unwrap(), &old, 5, None, true).unwrap();
    conn.execute("DELETE FROM prompts", []).unwrap();
    drop(conn);
    let none = std::collections::HashSet::new();
    let sweep = || sweep_orphan_files_in(&data.join("files"), &none, || Some(Default::default()), || retained_snapshot_refs(&data, Some("")));
    assert!(set_earlier_backup_dir(&data, &old, true));
    sweep();
    assert!(file.exists(), "a snapshot over there names it");
    // Out of reach, the folder may still name anything.
    assert!(set_earlier_backup_dir(&data, &old, false));
    assert!(set_earlier_backup_dir(&data, &data.join("gone"), true));
    sweep();
    assert!(file.exists(), "unknown is not unused");
    assert!(set_earlier_backup_dir(&data, &data.join("gone"), false));
    sweep();
    assert!(!file.exists(), "nothing names it any more");
}

#[test]
fn an_unreadable_or_unfinished_snapshot_is_unknown_not_empty() {
    let root = scratch_dir("bplaces", "probe");
    let real = |p: &Path| p.try_exists();
    let down = |_: &Path| Err(std::io::Error::from(std::io::ErrorKind::NetworkUnreachable));
    fake_snapshot(&root, OLD);
    assert!(matches!(probe_snapshot(&root.join(OLD), &real), SnapshotProbe::Packed(_)));
    assert_eq!(probe_snapshot(&root.join(OLD), &down), SnapshotProbe::Unknown);
    touch(&root.join(NEWER).join("data.db.tmp"));
    assert_eq!(probe_snapshot(&root.join(NEWER), &real), SnapshotProbe::Unknown);
    touch(&root.join("holiday").join("photo.jpg"));
    assert_eq!(probe_snapshot(&root.join("holiday"), &real), SnapshotProbe::None);
    assert_eq!(probe_snapshot(&root.join("holiday"), &down), SnapshotProbe::None, "a folder of the user never blocks the clean-up");
    assert!(snapshot_file_refs(&root, &root).all_unknown);
}

#[test]
fn an_adopted_library_gets_an_id_of_its_own_and_a_restore_keeps_the_local_one() {
    let data = library("adopt");
    let id = ensure_backup_owner_id(&data).unwrap();
    let root = data.join("backups");
    marked(&root, OLD, &id);
    let staged = library("adopt-staged");
    let other = ensure_backup_owner_id(&staged).unwrap();
    keep_machine_in_staged(&data.join("data.db"), &staged.join("data.db")).unwrap();
    assert_eq!(backup_owner_id(&staged).as_deref(), Some(id.as_str()));
    assert_ne!(id, other);
    forget_backup_owner(&data);
    claim_copied_snapshots(&root);
    assert_eq!(backup_owner_id(&data), None);
    assert_ne!(ensure_backup_owner_id(&data).unwrap(), id);
    assert!(is_own_snapshot(&root.join(OLD), backup_owner_id(&data).as_deref()));
}

// The relaunch after a restore would end these without a word.
#[test]
fn a_restore_waits_for_jobs_and_camera_takes() {
    let src = include_str!("../backups.rs");
    let body = &src[src.find("pub(crate) fn restore_backup_core").unwrap()..];
    let write = body.find("data_dir_write_blocked(&app)").unwrap();
    // The panel lists its own restore as a job before the command starts.
    for guard in ["crate::camera::take_running(&app)", "bg_ops_running_besides(\"restore\")"] {
        assert!(body.find(guard).is_some_and(|at| at < write), "{guard} is not asked");
    }
}

#[test]
fn a_restore_waits_for_an_open_editor() {
    assert_eq!(restore_blocker(false, false, 0, true), Some("restore-editor-open"));
    assert_eq!(restore_blocker(true, false, 1, true), Some("restore-recording-active"));
    assert_eq!(restore_blocker(false, true, 0, false), Some("restore-recording-active"));
    assert_eq!(restore_blocker(false, false, 1, true), Some("restore-jobs-running"));
    assert_eq!(restore_blocker(false, false, 0, false), None);
    let src = include_str!("../backups.rs");
    let body = &src[src.find("pub(crate) fn restore_backup_core").unwrap()..];
    let write = body.find("data_dir_write_blocked(&app)").unwrap();
    for guard in ["editor_is_open(&app)", "snip_editor_has_edits()"] {
        assert!(body.find(guard).is_some_and(|at| at < write), "{guard} is not asked");
    }
}

// A snapshot on its way from one folder to the other would be in neither listing.
#[test]
fn the_clean_up_reads_the_backup_folders_only_while_none_is_moved() {
    let src = include_str!("../backups.rs");
    let body = &src[src.find("pub(crate) fn retained_snapshot_refs").unwrap()..];
    let still = body.find("snapshots_still()").expect("the reading holds off a move");
    assert!(still < body.find("snapshot_file_refs(&own").unwrap());
}

// Everything the clean-up cannot read counts as "may still be named".
#[test]
fn an_attachment_stays_while_the_backups_naming_it_cannot_be_read() {
    let data = library("refs");
    let file = data.join("files").join("p1760000000000000000_0_y.png");
    touch(&file);
    let none = std::collections::HashSet::new();
    let sweep = |chosen: Option<&str>| {
        sweep_orphan_files_in(&data.join("files"), &none, || Some(Default::default()), || retained_snapshot_refs(&data, chosen))
    };
    let away = data.join("usb").to_string_lossy().into_owned();
    sweep(Some(away.as_str()));
    assert!(file.exists(), "the chosen folder is away");
    sweep(None);
    assert!(file.exists(), "the choice cannot be read");

    let p = Prompt { id: "p".into(), file_path: file.to_string_lossy().into_owned(), ..Default::default() };
    let conn = db_conn_at(&data).unwrap();
    conn.execute("INSERT INTO prompts(id, ord, data) VALUES (?1, 0, ?2)", params![p.id, enc_str(&serde_json::to_string(&p).unwrap())]).unwrap();
    let elsewhere = scratch_dir("bplaces", "refs-elsewhere");
    backup_pack(backup_snapshot(&data, &elsewhere).unwrap(), &elsewhere, 5, None, true).unwrap();
    conn.execute("DELETE FROM prompts", []).unwrap();
    drop(conn);
    let chosen = elsewhere.to_string_lossy().into_owned();
    sweep(Some(chosen.as_str()));
    assert!(file.exists(), "a snapshot in the chosen folder names it");
    sweep(Some(""));
    assert!(!file.exists(), "nothing names it once that folder is not the choice");
}

#[test]
fn a_failed_snapshot_copy_takes_back_only_what_it_placed() {
    let root = scratch_dir("bplaces", "takeback");
    let (src, dest) = (root.join("src"), root.join("dest"));
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dest).unwrap();
    fs::write(src.join(BACKUP_OWNER_FILE), "ours").unwrap();
    fs::write(src.join(BACKUP_DB_GZ), "mine").unwrap();
    // Another library finished its snapshot here after this copy had found the name free.
    fs::write(dest.join(BACKUP_DB_GZ), "theirs").unwrap();
    fs::write(dest.join("foreign.txt"), "x").unwrap();
    assert!(copy_snapshot_dir(&src, &dest, false).is_err());
    assert_eq!(names(&dest), [BACKUP_DB_GZ, "foreign.txt"]);
}

#[test]
fn a_dropped_share_is_unknown_not_a_missing_file() {
    let dropped = |code| presence_from::<()>(Err(std::io::Error::from_raw_os_error(code)));
    for code in [53, 67] {
        assert!(dropped(code).is_err(), "{code} read as an answer");
    }
    assert_eq!(presence_from::<()>(Err(std::io::ErrorKind::NotFound.into())).ok(), Some(false));
    assert_eq!(presence_from(Ok(())).ok(), Some(true));
    let folder = scratch_dir("bplaces", "dropped").join(OLD);
    assert_eq!(probe_snapshot(&folder, &|_| dropped(53)), SnapshotProbe::Unknown);
}

#[test]
fn a_snapshot_copy_places_the_owner_mark_first_and_the_database_last() {
    let root = scratch_dir("bplaces", "order");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for name in [BACKUP_DB_GZ, BACKUP_OWNER_FILE, "prompts.names.json"] {
        fs::write(src.join(name), name).unwrap();
    }
    let mut placed = Vec::new();
    place_snapshot_files(&src, &root.join("dest"), &mut placed).unwrap();
    let order: Vec<_> = placed.iter().skip(1).filter_map(|p| p.file_name()).collect();
    assert_eq!(order, [BACKUP_OWNER_FILE, "prompts.names.json", BACKUP_DB_GZ]);
    // A folder in the database's place stops the copy there: the mark is already over.
    let cut = root.join("cut");
    fs::create_dir_all(cut.join(BACKUP_DB_GZ)).unwrap();
    assert!(place_snapshot_files(&src, &cut, &mut Vec::new()).is_err());
    assert!(cut.join(BACKUP_OWNER_FILE).is_file());
}

use super::*;
use super::data_lock_common::*;

// A unit test cannot run a command (no app handle), so the gate is pinned in the source: each
// writer opens its connection through db_conn_write, which refuses while the folder is
// another machine's, and none of them is allowed back onto the plain connection.
#[test]
fn every_read_only_gated_writer_uses_the_write_connection() {
    fn body<'a>(src: &'a str, name: &str) -> &'a str {
        let at = src.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("{name} missing"));
        let rest = &src[at..];
        let end = [rest[3..].find("\nfn "), rest[3..].find("\npub(crate) ")].into_iter().flatten().min().map(|e| e + 3).unwrap_or(rest.len());
        &rest[..end]
    }
    let copy = include_str!("../copy.rs");
    let drafts = include_str!("../drafts.rs");
    let clip = include_str!("../clip.rs");
    let watch = include_str!("../clipwatch.rs");
    let gated = [
        ("copy.rs", copy, "record_copy"),
        ("copy.rs", copy, "trim_copy_history_now"),
        ("copy.rs", copy, "clear_copy_history"),
        ("copy.rs", copy, "restore_copy_history"),
        ("copy.rs", copy, "delete_copy_entry"),
        ("drafts.rs", drafts, "save_edit_state"),
        ("drafts.rs", drafts, "discard_edit_state"),
        ("drafts.rs", drafts, "save_editor_draft"),
        ("drafts.rs", drafts, "discard_editor_draft"),
        ("clip.rs", clip, "restore_clip_inbox"),
    ];
    for (file, src, name) in gated {
        let b = body(src, name);
        assert!(b.contains("db_conn_write(") && !b.contains("db_conn(&app)"), "{file}::{name} must write through db_conn_write");
    }
    assert!(body(watch, "on_clipboard_update").contains("db_conn_write("), "the clipboard watcher writes through db_conn_write");
    let startup = include_str!("../startup.rs");
    let guard = startup.find("if !DATA_DIR_READONLY.load(Ordering::Relaxed) {").expect("read-only guard in setup");
    assert!(startup.find("cleanup_incomplete_backups(&backups_dir").unwrap() > guard, "backup cleanup runs inside the read-only guard");
}

// The owner clears takeover markers on its second refresh beat. The beat counter is process-wide,
// so every new claim (startup, folder switch, takeover after a lost lock) has to restart it, or a
// process that owned a folder before would never reach that beat again and leave its markers.
#[test]
fn every_new_claim_restarts_the_beat_that_clears_takeover_markers() {
    let src = include_str!("../store_data_dir_lock.rs").replace("\r\n", "\n");
    let kept = &src[src.find("RefreshOutcome::Kept => {").expect("the beat of a kept claim")..];
    assert!(kept.find("if beat == 2 {").unwrap() < kept.find("remove_takeover_markers(&path)").unwrap());
    let owned_sets = src.matches("DATA_DIR_LOCK_OWNED.store(true, Ordering::Relaxed);").count();
    let resets = src.matches("DATA_DIR_LOCK_BEAT.store(0, Ordering::Relaxed);\n").count();
    assert!(owned_sets >= 1 && resets == owned_sets, "each place that takes ownership restarts the beat");
    for (i, _) in src.match_indices("DATA_DIR_LOCK_OWNED.store(true, Ordering::Relaxed);") {
        assert!(src[..i].trim_end().ends_with("DATA_DIR_LOCK_BEAT.store(0, Ordering::Relaxed);"), "beat reset right before ownership");
    }
}

// A read-only instance lists another machine's snapshots without leaving a note or an unpacked
// copy in them; a writable one still caches the note and cleans up after itself.
#[test]
fn listing_snapshots_read_only_writes_nothing_into_the_folder() {
    let _g = DdlockGuard::capture();
    let dir = scratch_dir("ddlock", "ro-backup-list");
    let folder = dir.join("20260101-000000");
    fs::create_dir_all(&folder).unwrap();
    let raw = dir.join("raw.db");
    drop(full_schema_db(&raw, "ro"));
    gzip_to(&raw, &folder.join("data.db.gz")).unwrap();
    let names_of = || -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(&folder).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        v.sort();
        v
    };

    DATA_DIR_READONLY.store(true, Ordering::Relaxed);
    assert_eq!(backup_prompt_count(&folder), Some(0));
    assert!(backup_prompt_names(&folder).is_empty());
    assert_eq!(names_of(), vec!["data.db.gz".to_string()], "no note and no unpacked copy beside the snapshot");

    DATA_DIR_READONLY.store(false, Ordering::Relaxed);
    assert_eq!(backup_prompt_count(&folder), Some(0));
    assert!(backup_prompt_names(&folder).is_empty());
    let after = names_of();
    assert!(after.contains(&BACKUP_COUNT_FILE.to_string()) && after.contains(&BACKUP_NAMES_FILE.to_string()), "the notes are cached when writing is allowed");
    assert!(!after.iter().any(|n| n.contains(".tmp")), "the unpacked copies are removed again");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_leftover_sweep_knows_the_per_call_copy_names() {
    assert!(is_backup_stray("count.tmp"));
    assert!(is_backup_stray("names.tmp-p123_4"));
    assert!(!is_backup_stray("count.tmpx"));
    assert!(!is_backup_stray("prompts.count"));
}

// The unlock seals version rows in the database: a read-only instance must not do that in the
// folder another machine owns (the AppHandle-bound step has no harness, so the source is checked).
// Both ways in, the password and the recovery file, end in the same step.
#[test]
fn unlocking_the_vault_seals_versions_only_through_the_write_gate() {
    let src = vault_source();
    for entry in ["fn secret_vault_unlock(", "fn secret_recovery_unlock("] {
        let at = src.find(entry).expect(entry);
        let end = at + src[at..].find("\n}\n").expect("end of fn");
        assert!(src[at..end].contains("complete_unlock("), "{entry} must finish through the shared unlock step");
    }
    let start = src.find("fn complete_unlock(").expect("complete_unlock");
    let body = &src[start..start + src[start..].find("\n}\n").expect("end of fn")];
    let seal = body.find("seal_confidential_versions(").expect("the unlock seals versions");
    let opener = &body[..seal];
    assert!(opener.trim_end().rsplit('\n').take(3).any(|l| l.contains("db_conn_write(")), "the connection must come from db_conn_write");
}

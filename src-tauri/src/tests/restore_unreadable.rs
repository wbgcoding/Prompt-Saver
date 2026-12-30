use super::*;
use super::common::scratch_dir;
use super::diff_writes_common::numbered_prompts;
use super::backup_import_common::test_prompt;
#[cfg(windows)]
use super::md_sync_multi_common::ReadOnlyFolder;
use crate::cli::*;

// ---- restoring a backup this account can open only in part, or not at all ----

const NAME: &str = "2024-01-01_00-00-00";
const SCOPES: [&str; 3] = ["all", "data", "settings"];

fn marked_settings(mark: &str) -> Settings {
    let mut s = Settings::default();
    s.ui_texts.insert("copyFont".into(), mark.into());
    s
}

fn write_store(db: &Path, prompts: usize, mark: &str) {
    let mut conn = Connection::open(db).unwrap();
    migrate_db(&conn).unwrap();
    db_write_prompts(&mut conn, &numbered_prompts(prompts), &mut WrittenRows::new()).unwrap();
    db_write_settings(&conn, &marked_settings(mark)).unwrap();
}

// A live store with one prompt and a backup of `prompts` prompts beside it.
fn fixture(tag: &str, prompts: usize) -> (PathBuf, PathBuf) {
    let dir = scratch_dir("unreadable", tag);
    write_store(&dir.join("data.db"), 1, "Live");
    let folder = dir.join("backups").join(NAME);
    fs::create_dir_all(&folder).unwrap();
    let backup = folder.join("data.db");
    write_store(&backup, prompts, "Backup");
    (dir, backup)
}

fn foreign_seal(plain: &str) -> String {
    RowSealer::with_key(Arc::new(RowKey::new([7; 32]).unwrap())).seal(plain)
}

fn add_foreign_row(db: &Path, table: &str, id: &str) {
    let data = foreign_seal(&serde_json::to_string(&test_prompt(id)).unwrap());
    let conn = Connection::open(db).unwrap();
    conn.execute(&format!("INSERT INTO {table}(id, ord, data) VALUES(?1, 99, ?2)"), params![id, data]).unwrap();
}

fn foreign_settings(db: &Path) {
    let data = foreign_seal(&serde_json::to_string(&marked_settings("Backup")).unwrap());
    Connection::open(db).unwrap().execute("UPDATE meta SET value = ?1 WHERE key = 'settings'", params![data]).unwrap();
}

// The whole database as another account would find it: its key cannot be opened.
fn lose_key(db: &Path) {
    let conn = Connection::open(db).unwrap();
    conn.execute("UPDATE meta SET value = 'AAAAAAAAAAAAAAAAAAAAAAAA' WHERE key = 'row_key_v1'", []).unwrap();
    forget_keys_for_test();
}

// Every file below backups/ with its bytes: a snapshot taken or rotated away changes it.
fn backup_list(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for folder in fs::read_dir(dir.join("backups")).unwrap().flatten() {
        out.push((folder.path(), Vec::new()));
        for file in fs::read_dir(folder.path()).unwrap().flatten() {
            out.push((file.path(), fs::read(file.path()).unwrap()));
        }
    }
    out.sort();
    out
}

fn restore(dir: &Path, scope: &str) -> Result<usize, String> {
    restore_backup_standalone(dir, NAME, 5, scope, &unavailable_store())
}

fn assert_refused(dir: &Path, scope: &str) {
    let live = fs::read(dir.join("data.db")).unwrap();
    let list = backup_list(dir);
    assert_eq!(restore(dir, scope), Err("backup-other-account".to_string()), "{scope}");
    assert!(live == fs::read(dir.join("data.db")).unwrap(), "{scope}: the store is untouched");
    assert!(list == backup_list(dir), "{scope}: the backup list is untouched");
    let staged = fs::read_dir(dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(STAGED_RESTORE_PREFIX));
    assert!(!staged, "{scope}: no staged copy is left");
}

fn mark_of(store: &Store) -> Option<&str> {
    store.settings.ui_texts.get("copyFont").map(String::as_str)
}

#[test]
fn a_backup_of_another_account_is_refused_and_changes_nothing() {
    for (tag, prompts) in [("foreign", 3), ("foreign-empty", 0)] {
        let (dir, backup) = fixture(tag, prompts);
        lose_key(&backup);
        for scope in SCOPES {
            assert_refused(&dir, scope);
        }
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_partly_readable_backup_restores_the_rest_into_an_unlocked_store() {
    for scope in SCOPES {
        let (dir, backup) = fixture(&format!("partly-{scope}"), 2);
        add_foreign_row(&backup, "prompts", "foreign");
        add_foreign_row(&backup, "trash", "foreign-trash");
        let original = fs::read(&backup).unwrap();
        restore(&dir, scope).unwrap();
        assert!(original == fs::read(&backup).unwrap(), "{scope}: the backup file is not rewritten");
        forget_keys_for_test();
        let store = load_store_headless(&dir);
        assert!(!store.prompts_locked, "{scope}: the store opens unlocked");
        let expected = if scope == "settings" { 1 } else { 2 };
        assert_eq!((store.prompts.len(), store.trash.len()), (expected, 0), "{scope}");
        let mut conn = db_conn_at(&dir).unwrap();
        db_write_prompts(&mut conn, &numbered_prompts(3), &mut store.written.borrow_mut()).unwrap();
        drop(conn);
        let again = load_store_headless(&dir);
        assert!(!again.prompts_locked && again.prompts.len() == 3, "{scope}: a save works");
    }
}

#[test]
fn the_rows_of_the_chosen_scope_decide() {
    // No prompt opens, the settings do.
    let (dir, backup) = fixture("rows-foreign", 0);
    add_foreign_row(&backup, "prompts", "foreign");
    assert_refused(&dir, "data");
    assert_refused(&dir, "all");
    restore(&dir, "settings").unwrap();
    let store = load_store_headless(&dir);
    assert!(!store.prompts_locked && store.prompts.len() == 1);
    assert_eq!(mark_of(&store), Some("Backup"));

    // The prompts open, the settings do not: this machine's settings stay.
    let (dir, backup) = fixture("settings-foreign", 2);
    foreign_settings(&backup);
    assert_refused(&dir, "settings");
    for scope in ["data", "all"] {
        restore(&dir, scope).unwrap();
        forget_keys_for_test();
        let store = load_store_headless(&dir);
        assert!(!store.prompts_locked, "{scope}: the store opens unlocked");
        assert_eq!((store.prompts.len(), mark_of(&store)), (2, Some("Live")), "{scope}");
    }
}

#[test]
fn the_backup_content_counts_the_entries_that_cannot_be_opened() {
    let (dir, backup) = fixture("contents", 2);
    add_foreign_row(&backup, "prompts", "foreign");
    add_foreign_row(&backup, "trash", "foreign-trash");
    let count = |dir: &Path| {
        let conn = Connection::open(&backup).unwrap();
        serde_json::to_value(backup_contents_from(&conn, dir)).unwrap()["unreadable"].as_u64()
    };
    assert_eq!(count(&dir), Some(2));
    // A snapshot from before the trash existed has no rows there.
    Connection::open(&backup).unwrap().execute_batch("DROP TABLE trash;").unwrap();
    assert_eq!(count(&dir), Some(1));
    let _ = fs::remove_dir_all(&dir);
}

// The window's restore needs a running app, so its order is read from the source.
#[test]
fn the_window_restore_checks_the_backup_before_it_writes() {
    let source = include_str!("../backups.rs");
    let core = &source[source.find("fn restore_backup_core").expect("restore_backup_core")..];
    let at = |needle: &str| core.find(needle).unwrap_or_else(|| panic!("{needle} is gone"));
    let check = at("stage_restorable_backup(");
    assert!(check < at("flush_settings(") && check < at("snapshot_and_swap("));
    assert!(include_str!("../cli_commands.rs").contains("snapshot_and_swap("), "both callers share the step");
}

#[test]
fn a_restore_says_how_many_entries_it_left_out() {
    for (scope, dropped) in [("all", 2), ("data", 2), ("settings", 0)] {
        let (dir, backup) = fixture(&format!("dropped-{scope}"), 2);
        add_foreign_row(&backup, "prompts", "foreign");
        add_foreign_row(&backup, "trash", "foreign-trash");
        assert_eq!(restore(&dir, scope), Ok(dropped), "{scope}");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_backup_without_one_readable_prompt_does_not_replace_the_library() {
    let (dir, backup) = fixture("none-readable", 0);
    add_foreign_row(&backup, "prompts", "foreign");
    assert_refused(&dir, "all");
    assert_refused(&dir, "data");
    let _ = fs::remove_dir_all(&dir);
}

// The snapshot folders besides the one being restored.
fn taken_snapshots(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir.join("backups"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n != NAME))
        .collect()
}

#[test]
fn a_restore_leaves_an_undo_snapshot_of_the_library_it_replaced() {
    for scope in SCOPES {
        let (dir, _) = fixture(&format!("undo-{scope}"), 2);
        restore(&dir, scope).unwrap();
        let taken = taken_snapshots(&dir);
        assert_eq!(taken.len(), 1, "{scope}");
        let unpacked = dir.join("undo.db");
        gunzip_to(&taken[0].join(BACKUP_DB_GZ), &unpacked).unwrap();
        let (prompts, settings, ..) = db_load(&Connection::open(&unpacked).unwrap(), &mut WrittenRows::new());
        assert_eq!(prompts.len(), 1, "{scope}: the old prompts");
        assert_eq!(settings.unwrap().ui_texts.get("copyFont").map(String::as_str), Some("Live"), "{scope}: the old settings");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(windows)]
#[test]
fn a_restore_whose_undo_snapshot_cannot_be_written_changes_nothing() {
    for scope in SCOPES {
        let (dir, _) = fixture(&format!("no-undo-{scope}"), 2);
        // The library's own mark is written once, by the first backup of any kind.
        ensure_backup_owner_id(&dir).unwrap();
        let live = fs::read(dir.join("data.db")).unwrap();
        let list = backup_list(&dir);
        let refused = {
            let _denied = ReadOnlyFolder::new(&dir.join("backups"));
            restore(&dir, scope)
        };
        assert!(refused.as_ref().is_err_and(|e| e.starts_with("safety-snapshot-failed")), "{scope}: {refused:?}");
        assert!(live == fs::read(dir.join("data.db")).unwrap(), "{scope}: the store is untouched");
        assert!(list == backup_list(&dir), "{scope}: the backup list is untouched");
        let staged = fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(STAGED_RESTORE_PREFIX));
        assert!(!staged, "{scope}: no staged copy is left");
        let _ = fs::remove_dir_all(&dir);
    }
}

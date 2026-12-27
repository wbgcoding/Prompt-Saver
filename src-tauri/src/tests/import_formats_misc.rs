use super::*;
use super::backup_import_common::*;

// The checks below compare multi-line source text; a checkout with Windows line endings
// must read the same as one with Unix endings.
macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

#[test]
fn the_folder_import_scans_off_the_runtime() {
    let src = import_export_source();
    let preview = fn_body(&src, "async fn preview_import_folder(");
    let last_spawn = preview.rfind("spawn_blocking").expect("a blocking worker");
    let grant = preview.find("grant_picked_dir(").expect("the pick grants the folder");
    let scan = preview.find("scan_import_folder(").expect("the preview scans");
    assert!(grant < last_spawn, "the scan worker comes after the grant");
    assert!(last_spawn < scan, "scan_import_folder must run on a blocking worker");

    let confirm = fn_body(&src, "async fn import_folder_files(");
    let spawn = confirm.find("spawn_blocking").expect("import_folder_files spawns a blocking worker");
    for call in ["listed_folder_rel_paths(", "read_import_folder_file("] {
        let at = confirm.find(call).unwrap_or_else(|| panic!("import_folder_files calls {call}"));
        assert!(spawn < at, "{call} must run on a blocking worker");
    }
    let lock_at = confirm.find("lock(&state)").expect("the settings read");
    assert!(lock_at < spawn, "the settings are read before the worker starts");

    let read = fn_body(&src, "fn read_import_folder_file(");
    assert!(!read.contains("fs::metadata("), "the file is read once, with no separate stat");
}

#[test]
fn a_folder_file_over_the_cap_is_too_large_and_a_missing_one_is_a_read_error() {
    let dir = std::env::temp_dir().join(format!("ps-import-folder-cap-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let cap = MAX_IMPORT_FOLDER_FILE_BYTES as usize;
    fs::write(dir.join("exact.md"), vec![b'a'; cap]).unwrap();
    fs::write(dir.join("over.md"), vec![b'a'; cap + 1]).unwrap();
    fs::write(dir.join("bad.md"), [0xffu8, 0xfe, 0x41]).unwrap();
    assert_eq!(read_import_folder_file(&dir.join("exact.md")).map(|t| t.len()), Ok(cap));
    assert_eq!(read_import_folder_file(&dir.join("over.md")), Err("too-large"));
    assert_eq!(read_import_folder_file(&dir.join("bad.md")), Err("bad-encoding"));
    assert_eq!(read_import_folder_file(&dir.join("missing.md")), Err("read-error"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_backup_list_runs_off_the_runtime() {
    let src = source!("../backups.rs");
    let body = fn_body(&src, "async fn list_backups(");
    let spawn = body.find("spawn_blocking").expect("list_backups spawns a blocking worker");
    let list = body.find("list_backups_impl(").expect("list_backups lists the folder");
    assert!(spawn < list, "the folder listing must run on a blocking worker");
}

#[test]
fn a_backup_import_counts_the_network_links_it_removes() {
    let mut a = test_prompt("a");
    a.file_path = r"\\nas\share\a.mp4".into();
    a.icon_path = "//nas/share/i.png".into();
    let mut b = test_prompt("b");
    b.file_path = "C:/local/b.mp4".into();
    assert_eq!(count_network_links(&[a.clone(), b.clone()]), 2);
    assert_eq!(clear_network_paths(&mut a), 2, "the clearing reports how many links it cut");
    assert_eq!(clear_network_paths(&mut b), 0);
    assert_eq!(count_network_links(&[a, b]), 0);
}

#[test]
fn only_the_reserved_names_are_self_filling() {
    assert!(is_dyn_var_name("@date"));
    assert!(is_dyn_var_name("@uuid"));
    assert!(!is_dyn_var_name("@kunde"), "@ plus an unreserved word is an ordinary variable");
    assert!(!is_dyn_var_name("date"));
    assert!(!is_dyn_var_name("@"));
    let none = HashMap::new();
    assert_eq!(resolve_static_vars("{?@kunde=Meier} {?@date}", &none), "Meier {?@date}");
    // The list the frontend uses must be the one used here.
    let js = include_str!("../../../ui/promptVars.js");
    let start = js.find("export const DYN_VARS = [").expect("DYN_VARS in promptVars.js");
    let body = &js[start..js[start..].find("];").map(|i| start + i).unwrap()];
    let mut js_names: Vec<String> = body.split('"').skip(1).step_by(2).map(|s| s.to_string()).collect();
    js_names.sort();
    let mut rust_names: Vec<String> = DYN_NAMES.iter().map(|s| s.to_string()).collect();
    rust_names.sort();
    assert_eq!(js_names, rust_names, "DYN_VARS (ui/promptVars.js) and DYN_NAMES (store_upgrade.rs) must list the same names");
}

#[test]
fn a_new_empty_snapshot_gets_its_names_cache_at_creation() {
    let dir = scratch_dir("stream", "empty-names");
    {
        let conn = Connection::open(dir.join("data.db")).unwrap();
        conn.execute_batch("CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);").unwrap();
    }
    let root = dir.join("backups");
    let guard_src = std::sync::Mutex::new(0u8);
    let name = backup_released(guard_src.lock().unwrap(), &dir, &root, 5, None, true, || {}).unwrap();
    assert!(root.join(&name).join(BACKUP_NAMES_FILE).exists(), "written when the snapshot is made, not at the first listing");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn backup_names_cache_is_written_for_an_empty_snapshot() {
    let _g = DdlockGuard::capture();
    let dir = scratch_dir("fmt-misc", "empty-names-cache");
    let folder = dir.join("20260101-000000");
    std::fs::create_dir_all(&folder).unwrap();
    let raw = dir.join("raw.db");
    drop(full_schema_db(&raw, "e"));
    gzip_to(&raw, &folder.join("data.db.gz")).unwrap();
    let _ = std::fs::remove_file(&raw);

    assert!(backup_prompt_names(&folder).is_empty());
    assert!(folder.join(BACKUP_NAMES_FILE).exists(), "an empty snapshot is cached too, not unpacked on every listing");

    // A snapshot that cannot be read at all must not get a cached empty list.
    let bad = dir.join("20260102-000000");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::write(bad.join("data.db.gz"), b"not gzip").unwrap();
    assert!(backup_prompt_names(&bad).is_empty());
    assert!(!bad.join(BACKUP_NAMES_FILE).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn folder_import_upgrades_the_retired_placeholder_spelling() {
    let item = folder_file_item("Note".to_string(), vec![], "Title\nHi {#{name}#} on {#{date}#}");
    assert_eq!(item.text, "Hi {?name} on {?@date}");
    let item = folder_file_item("Note".to_string(), vec![], &format!("one{}Dear {{#{{name}}#}}", VARIANT_SEP));
    assert_eq!(item.variants, vec!["Dear {?name}".to_string()]);
}

#[test]
fn folder_import_splits_rotation_entries_of_a_crlf_file() {
    let item = folder_file_item("Note".to_string(), vec![], "Title\r\none\r\n<!-- next -->\r\ntwo\r\n");
    assert_eq!(item.text, "one");
    assert_eq!(item.variants, vec!["two\n".to_string()]);
}

#[test]
fn an_import_with_edited_rotation_entries_is_not_an_exact_duplicate() {
    let note = |variant: &str| folder_file_item("Note".to_string(), vec![], &format!("Title\nbody{VARIANT_SEP}{variant}"));
    let mut store = bare_import_store();
    let first = crate::import_export::append_imported_counted(&mut store, vec![note("one")], &[]);
    assert_eq!(first.count, 1);
    let edited = crate::import_export::append_imported_counted(&mut store, vec![note("two")], &[]);
    assert_eq!(edited.count, 1, "changed entries are a new prompt");
    let same = crate::import_export::append_imported_counted(&mut store, vec![note("two")], &[]);
    assert_eq!(same.count, 0, "identical entries are still a duplicate");
}

#[test]
fn import_ignores_a_secret_flag_on_text_that_is_not_sealed() {
    let json = r#"[{"name":"Fake","text":"plain words","secret":true}]"#;
    let data = parse_json_data(json).unwrap();
    let mut store = bare_import_store();
    append_imported_prompts(&mut store, data.prompts, &[]);
    assert!(!store.prompts[0].secret, "plain text with the flag set is imported as a plain entry");
}

#[test]
fn the_own_export_of_a_confidential_prompt_with_a_picture_is_a_duplicate() {
    let (_, mut p, _) = vault_fixture();
    p.image = "data:image/png;base64,AAAA".into();
    let data = parse_json_data(&to_json(std::slice::from_ref(&p))).unwrap();
    assert!(data.prompts[0].image.is_empty(), "the export leaves the picture out");
    let mut store = bare_import_store();
    store.prompts.push(p);
    assert_eq!(append_imported_prompts(&mut store, data.prompts, &[]), 0);
}

#[test]
fn csv_and_txt_exports_never_carry_confidential_entries() {
    assert!(secrets_exportable("json", true));
    assert!(!secrets_exportable("json", false));
    assert!(!secrets_exportable("csv", true));
    assert!(!secrets_exportable("txt", true));
}

#[test]
fn import_drops_only_the_invalid_tags() {
    let known = HashMap::new();
    let long = "x".repeat(MAX_TAG_LEN + 1);
    let tags = lenient_import_tags(vec!["Clients, 2025".into(), "Work".into(), long, "work".into(), "  ".into(), "Home".into()], &known);
    assert_eq!(tags, vec!["Work".to_string(), "Home".to_string()], "good tags survive, bad and duplicate ones go");
}

#[test]
fn import_truncates_an_over_long_note_on_a_char_boundary() {
    let note = "\u{e4}".repeat(MAX_NOTES_LEN + 25);
    let kept = lenient_import_note(&note);
    assert_eq!(kept.chars().count(), MAX_NOTES_LEN);
    assert!(kept.chars().all(|c| c == '\u{e4}'));
    assert_eq!(lenient_import_note("short note"), "short note");
}

#[test]
fn backup_export_writers_use_the_strict_replace() {
    let src = vault_source();
    assert!(!src.contains("write_bytes_atomic(&path"), "a backup export must not fall back to an in-place write");
    // The two backup exports; the recovery key file goes through its own temp-and-rename step.
    assert_eq!(src.matches("write_bytes_atomic_strict(&path").count(), 2);
    assert!(include_str!("../vault_keys.rs").contains("write_bytes_atomic_strict(&temp"));
}

#[test]
fn user_picked_exports_never_write_in_place() {
    for (name, src) in [
        ("import_export.rs", import_export_source().as_str()),
        ("vault.rs", vault_source().as_str()),
        ("stats.rs", include_str!("../stats.rs")),
    ] {
        assert!(!src.contains("fs::write(&path"), "{name} writes a user-picked file in place instead of through write_bytes_atomic");
    }
}

#[test]
fn the_import_folder_scan_survives_an_unbounded_limit() {
    let dir = std::env::temp_dir().join(format!("ps-scanmax-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.md"), "x").unwrap();
    let (entries, truncated) = scan_import_folder(&dir, 3, usize::MAX);
    assert_eq!(entries.len(), 1);
    assert!(!truncated);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_folder_confirm_step_only_takes_paths_the_scan_lists() {
    let dir = std::env::temp_dir().join(format!("ps-listed-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let deep = dir.join("a").join("b");
    fs::create_dir_all(&deep).unwrap();
    fs::write(dir.join("one.md"), "x").unwrap();
    fs::write(dir.join("two.md"), "x").unwrap();
    fs::write(dir.join("a").join("shallow.txt"), "x").unwrap();
    fs::write(deep.join("deep.txt"), "x").unwrap();
    let ask = |max_depth: u32, max_files: usize| {
        let rels = ["one.md", "two.md", "a/shallow.txt", "a/b/deep.txt", "missing.md", "../x.md", "a/skip.png"];
        listed_folder_rel_paths(&dir, max_depth, max_files, rels.iter().map(|s| s.to_string()).collect())
    };
    // Depth 2 leaves "a/b" out: a made-up deep path is dropped like an unsafe or unlisted one.
    assert_eq!(ask(2, 500), vec!["one.md", "two.md", "a/shallow.txt"]);
    assert_eq!(ask(5, 500), vec!["one.md", "two.md", "a/shallow.txt", "a/b/deep.txt"]);
    // The file limit applies the same way: walk order is a/b/deep, a/shallow, one, two.
    assert_eq!(ask(5, 2), vec!["a/shallow.txt", "a/b/deep.txt"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_oversized_plain_snapshot_is_refused_before_any_copy() {
    let dir = std::env::temp_dir().join(format!("ps-bigplain-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("data.db");
    let f = fs::File::create(&fake).unwrap();
    f.set_len(MAX_INFLATED + 1).unwrap();
    drop(f);
    let err = stage_and_validate_backup(&fake, &dir).unwrap_err();
    assert_eq!(err, "backup expands to more than 512 MB");
    let leftovers: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(STAGED_RESTORE_PREFIX))
        .collect();
    assert!(leftovers.is_empty(), "no staged file remains: {leftovers:?}");
    let _ = fs::remove_dir_all(&dir);
}

// An editor that re-saves an export with a byte-order mark must not cost the first prompt (TXT)
// or the whole file (JSON).
#[test]
fn an_import_file_with_a_byte_order_mark_still_parses() {
    let txt = "\u{feff}### First\nHello\n\n---\n\n### Second\nWorld";
    let data = parse_import_bytes(txt.as_bytes(), std::path::Path::new("x.txt")).unwrap();
    assert_eq!(data.prompts.len(), 2, "the first prompt is not dropped");
    assert_eq!(data.prompts[0].name, "First");
    let json = "\u{feff}[{\"name\":\"A\",\"text\":\"t\"}]";
    let data = parse_import_bytes(json.as_bytes(), std::path::Path::new("x.json")).unwrap();
    assert_eq!(data.prompts[0].name, "A");
    let csv = "\u{feff}name;text\nA;body\n";
    let data = parse_import_bytes(csv.as_bytes(), std::path::Path::new("x.csv")).unwrap();
    assert_eq!(data.prompts[0].name, "A");
}

#[test]
fn restore_copy_history_keeps_a_copy_made_after_the_clear_as_the_newest() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);").unwrap();
    // A copy written between the clear and the Undo click.
    db_append_copy(&conn, &CopyEntry { id: "mid".into(), ts: 30 }, 3, None).unwrap();
    let rows = vec![
        CopyLogRow { ts: 20, id: "b".into() },
        CopyLogRow { ts: 10, id: "a".into() },
    ];
    db_restore_copy_log(&conn, &rows).unwrap();
    let order: Vec<String> = db_recent_copies(&conn, 10, false).into_iter().map(|e| e.id).collect();
    assert_eq!(order, ["mid", "b", "a"]);
    // The next copy trims against a full history: the oldest restored row goes, not "mid".
    db_append_copy(&conn, &CopyEntry { id: "next".into(), ts: 40 }, 3, None).unwrap();
    let order: Vec<String> = db_recent_copies(&conn, 10, false).into_iter().map(|e| e.id).collect();
    assert_eq!(order, ["next", "mid", "b"]);
}

#[test]
fn a_read_only_data_folder_unpacks_snapshots_into_the_local_temp_folder() {
    let home = std::path::Path::new("shared-folder");
    assert_eq!(unpack_dir(home, false), home);
    assert_eq!(unpack_dir(home, true), std::env::temp_dir());
}

// The colour history is a process-wide mirror that the import reloads from the backup's settings;
// a refused import has to put the previous settings' history back with them.
#[test]
fn a_refused_import_reloads_the_pick_history_from_the_restored_settings() {
    let src = vault_source();
    let run = &src[src.find("pub(crate) fn run_import(").unwrap()..];
    let rollback = &run[run.find("if !persist(store").unwrap()..];
    let rollback = &rollback[..rollback.find("return Err(\"save-failed\"").unwrap()];
    let restore = rollback.find("store.settings = original_settings;").unwrap();
    let reload = rollback.find("load_pick_history(&store.settings)").expect("the rollback must reload the pick history");
    assert!(reload > restore, "the reload reads the restored settings");
}

#[test]
fn the_export_format_follows_the_picked_extension() {
    let f = |p: &str| export_format_for_path(Path::new(p));
    assert_eq!(f("C:\\out\\prompts.json"), Some("json"));
    assert_eq!(f("C:\\out\\prompts.csv"), Some("csv"));
    assert_eq!(f("C:\\out\\prompts.txt"), Some("txt"));
    assert_eq!(f("prompts.CSV"), Some("csv"), "letter case does not matter");
    assert_eq!(f("prompts.Txt"), Some("txt"));
    assert_eq!(f("a.b.json"), Some("json"), "only the last extension counts");
    assert_eq!(f("prompts"), None);
    assert_eq!(f("prompts.md"), None);
    assert_eq!(f("prompts."), None);
    assert_eq!(f(".json"), None, "a bare dot name has no extension");
}

// The import resolves attachment paths before it takes the store lock; applying the result
// must not look at a file again.
#[test]
fn an_import_with_a_precomputed_trust_set_marks_only_the_paths_outside_it() {
    let item = |name: &str, file: &str, icon: &str| {
        let mut it = folder_file_item(name.to_string(), vec![], "Title\nbody");
        it.file_path = file.to_string();
        it.icon_path = icon.to_string();
        it
    };
    let trusted_file = r"Q:\no-such-drive\own\a.mp4";
    let foreign_file = r"Q:\no-such-drive\foreign\b.mp4";
    let mut store = bare_import_store();
    let trusted: std::collections::HashSet<String> = [trusted_file.to_string()].into_iter().collect();
    let out = crate::import_export::append_imported_counted_with(
        &mut store,
        vec![item("One", trusted_file, ""), item("Two", foreign_file, "")],
        &trusted,
    );
    assert_eq!(out.count, 2);
    let marks = &store.settings.untrusted_paths;
    assert!(marks.contains(&crate::asset_scope::stored_key(foreign_file)), "{marks:?}");
    assert!(!marks.contains(&crate::asset_scope::stored_key(trusted_file)), "{marks:?}");
    assert_eq!(marks.len(), 1);
}

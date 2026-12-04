use super::*;
use super::timer_common::*;

#[test]
fn parse_release_notes_splits_on_each_version_heading() {
    let sections = wn_notes();
    assert_eq!(sections.len(), 3);
    assert_eq!(sections[0].version, "1.0.0");
    assert!(sections[0].markdown.starts_with("## Prompt Saver 1.0.0"));
    assert!(sections[0].markdown.contains("first"));
    assert_eq!(sections[2].version, "2.0.0");
}

#[test]
fn sections_for_update_same_version_shows_nothing() {
    let all = wn_notes();
    assert!(sections_for_update(&all, Some("2.0.0"), "2.0.0").is_empty());
}

#[test]
fn sections_for_update_jump_shows_every_section_in_between() {
    // Stored version is the oldest, current is the newest, expect both
    // later sections, oldest excluded.
    let all = wn_notes();
    let shown = sections_for_update(&all, Some("1.0.0"), "2.0.0");
    assert_eq!(shown.iter().map(|s| s.version.as_str()).collect::<Vec<_>>(), vec!["1.1.0", "2.0.0"]);
}

#[test]
fn sections_for_update_unknown_stored_version_shows_only_current() {
    let all = wn_notes();
    let shown = sections_for_update(&all, None, "1.1.0");
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].version, "1.1.0");
}

#[test]
fn parse_release_notes_ignores_a_heading_without_a_version() {
    let sections = parse_release_notes("## Prompt Saver 1.0.0\nbody\n\n## Downloads\nnot a release\n");
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].version, "1.0.0");
    // The non-version heading's text is swallowed, not attached to the
    // previous section or promoted to one of its own.
    assert!(!sections[0].markdown.contains("Downloads"));
}

#[test]
fn whats_new_check_impl_treats_an_empty_stored_version_as_fresh_install() {
    let all = wn_notes();
    let shown = whats_new_check_impl(&all, "", "1.0.0");
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].version, "1.0.0");
}

#[test]
fn whats_new_check_impl_passes_a_non_empty_stored_version_through() {
    let all = wn_notes();
    let shown = whats_new_check_impl(&all, "1.0.0", "2.0.0");
    assert_eq!(shown.iter().map(|s| s.version.as_str()).collect::<Vec<_>>(), vec!["1.1.0", "2.0.0"]);
}

// A store adopted from another folder mid-session must still get its schema:
// the one-time init used to be remembered per process, not per folder.
#[test]
fn schema_init_runs_for_every_data_folder() {
    let base = std::env::temp_dir().join(format!("{}-test-schema-per-dir-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir_a = base.join("a");
    let dir_b = base.join("b");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();
    assert!(db_conn_at(&dir_a).is_some());
    {
        let old = Connection::open(dir_b.join("data.db")).unwrap();
        old.execute_batch(
            "CREATE TABLE prompt_versions(id INTEGER PRIMARY KEY AUTOINCREMENT, prompt_id TEXT NOT NULL, ts INTEGER NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL);",
        )
        .unwrap();
    }
    let conn = db_conn_at(&dir_b).expect("the second folder opens");
    conn.execute(
        "INSERT INTO prompt_versions(prompt_id, ts, name, text, variants) VALUES('p', 1, 'n', 't', 'v')",
        [],
    )
    .expect("the variants column exists after the open");
    drop(conn);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn startup_sweep_drops_version_history_of_vanished_prompts() {
    let conn = Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&conn));
    conn.execute_batch(
        "INSERT INTO prompts(id, ord, data) VALUES('live', 0, 'x');
             INSERT INTO trash(id, ord, data) VALUES('binned', 0, 'x');
             INSERT INTO prompt_versions(prompt_id, ts, name, text) VALUES('gone', 1, 'n', 'secret');
             INSERT INTO prompt_versions(prompt_id, ts, name, text) VALUES('gone', 2, 'n', 'secret2');
             INSERT INTO prompt_versions(prompt_id, ts, name, text) VALUES('live', 1, 'n', 't');
             INSERT INTO prompt_versions(prompt_id, ts, name, text) VALUES('binned', 1, 'n', 't');",
    )
    .unwrap();
    assert_eq!(db_sweep_orphan_versions(&conn), 2);
    let count = |id: &str| -> i64 {
        conn.query_row("SELECT COUNT(*) FROM prompt_versions WHERE prompt_id = ?1", [id], |r| r.get(0)).unwrap()
    };
    assert_eq!(count("gone"), 0);
    assert_eq!(count("live"), 1);
    assert_eq!(count("binned"), 1);
}

// sweep_orphan_files locks the store itself, so a caller that still holds a
// store guard deadlocks the whole app. Every call site must sit outside a live
// `lock(&state)` guard of its own function.
#[test]
fn sweep_orphan_files_is_never_called_under_the_store_guard() {
    let (defs, checked) = calls_under_store_guard("sweep_orphan_files");
    assert_eq!(defs, 1, "sweep_orphan_files must be defined exactly once in the crate sources");
    assert!(checked >= 5, "the scan found only {checked} call sites");
}

// load_store runs the startup sweeps, which lock the store themselves: a caller holding the
// guard must use load_store_without_sweeps.
#[test]
fn load_store_is_never_called_under_the_store_guard() {
    let (defs, checked) = calls_under_store_guard("load_store");
    assert_eq!(defs, 1, "load_store must be defined exactly once in the crate sources");
    assert!(checked >= 3, "the scan found only {checked} call sites");
}

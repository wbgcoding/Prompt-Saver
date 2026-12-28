use super::*;

// ---- standalone round trip: a real store on disk, via run_standalone ----

// Exercises exactly what run_standalone() does around exec(): load,
// run, persist by writing straight to the database: against an explicit
// temp directory instead of run_standalone() itself, which resolves its
// folder from APPDATA/portable detection. Those touch process-global state
// (env vars, the exe's own folder) that a parallel test run must not poke,
// so the directory is passed in here rather than faked through them.
// db_conn_at() migrates the file on open, so a fresh TempDir per test would get
// its tables anyway; creating them here first keeps the tests that open the
// file directly independent of that.
pub(super) fn ensure_test_schema(dir: &Path) {
    let conn = rusqlite::Connection::open(dir.join("data.db")).expect("open db for test schema");
    assert!(crate::db_conn_init_schema(&conn), "schema init failed for test directory");
}

fn standalone_roundtrip(dir: &Path, items: &[&str]) -> (i32, String) {
    ensure_test_schema(dir);
    let store = load_store_headless(dir);
    let parsed = parse(&args(items)).unwrap();
    let cmd = match parsed {
        Parsed::Run(c) => c,
        Parsed::Help(t) => return (0, t),
    };
    let mut store = store;
    let outcome = exec(&mut store, dir, &cmd, Path::new("."));
    if outcome.mutated_prompts || outcome.mutated_trash || outcome.mutated_settings {
        let mut conn = db_conn_at(dir).expect("open store");
        // store.written, not a fresh map: see the matching comment in
        // run_standalone(). A fresh map here silently turned every delete
        // into a no-op on disk, caught by
        // standalone_delete_then_restore_round_trips_through_the_trash_table.
        if outcome.mutated_trash {
            db_write_prompts_and_trash(&mut conn, &store.prompts, &store.trash, &mut store.written.borrow_mut()).unwrap();
        } else if outcome.mutated_prompts {
            db_write_prompts(&mut conn, &store.prompts, &mut store.written.borrow_mut()).unwrap();
        }
        if outcome.mutated_settings {
            db_write_settings(&conn, &store.settings).unwrap();
        }
    }
    (outcome.code, outcome.stdout)
}

#[test]
fn standalone_add_persists_to_disk_for_the_next_load() {
    let tmp = TempDir::new("standalone-add");
    let (code, stdout) = standalone_roundtrip(tmp.path(), &["add", "--name", "Solo", "--text", "hi", "--yes"]);
    assert_eq!(code, 0);
    let new_id = stdout.trim().to_string();

    // A fresh load_store_headless() call re-opens the same data.db --
    // proving the write really reached disk, not just this run's Store.
    let reloaded = load_store_headless(tmp.path());
    assert!(reloaded.prompts.iter().any(|p| p.id == new_id && p.name == "Solo"));
}

#[test]
fn standalone_delete_then_restore_round_trips_through_the_trash_table() {
    let tmp = TempDir::new("standalone-delete");
    let (add_code, stdout) = standalone_roundtrip(tmp.path(), &["add", "--name", "Solo", "--text", "hi", "--yes"]);
    assert_eq!(add_code, 0);
    let id = stdout.trim().to_string();

    let (del_code, _) = standalone_roundtrip(tmp.path(), &["delete", &id, "--yes"]);
    assert_eq!(del_code, 0);
    let after_delete = load_store_headless(tmp.path());
    assert!(!after_delete.prompts.iter().any(|p| p.id == id));
    assert!(after_delete.trash.iter().any(|p| p.id == id));

    let (restore_code, _) = standalone_roundtrip(tmp.path(), &["restore", &id, "--yes"]);
    assert_eq!(restore_code, 0);
    let after_restore = load_store_headless(tmp.path());
    assert!(after_restore.prompts.iter().any(|p| p.id == id));
    assert!(!after_restore.trash.iter().any(|p| p.id == id));
}

#[test]
fn standalone_restore_clears_picture_text_when_the_index_ended_up_off() {
    let tmp = TempDir::new("standalone-ocr-off");
    let (code, stdout) = standalone_roundtrip(tmp.path(), &["add", "--name", "Solo", "--text", "hi", "--yes"]);
    assert_eq!(code, 0);
    let id = stdout.trim().to_string();
    let store = load_store_headless(tmp.path());
    let mut prompts = store.prompts.clone();
    prompts.iter_mut().find(|p| p.id == id).unwrap().image_text = "read from a picture".into();
    {
        let mut conn = db_conn_at(tmp.path()).unwrap();
        db_write_prompts(&mut conn, &prompts, &mut store.written.borrow_mut()).unwrap();
    }
    // The restored settings have the index off (the default).
    clear_ocr_text_after_restore(tmp.path(), false).unwrap();
    let kept = load_store_headless(tmp.path());
    assert_eq!(kept.prompts.iter().find(|p| p.id == id).unwrap().image_text, "read from a picture");
    clear_ocr_text_after_restore(tmp.path(), true).unwrap();
    let cleared = load_store_headless(tmp.path());
    assert!(cleared.prompts.iter().all(|p| p.image_text.is_empty()));
}

#[test]
fn run_standalone_reports_bad_invocation_as_exit_one() {
    let code = run_standalone(&args(&["not-a-command"]), Path::new("."), || None);
    assert_eq!(code, 1);
}

#[test]
fn run_standalone_prints_help_and_exits_zero() {
    let code = run_standalone(&args(&["--help"]), Path::new("."), || None);
    assert_eq!(code, 0);
}

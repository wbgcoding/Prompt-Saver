use super::*;
use std::cell::{Cell, RefCell};

// ---- A failed database write is retried and reported, never written to a file ----

// The failure state is process-wide, so the tests that read or change it take turns.
fn persist_guard() -> std::sync::MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    let guard = TURN.lock().unwrap_or_else(|e| e.into_inner());
    persist_failures_reset();
    guard
}

fn persist_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("{}-test-persist-{tag}-{}", brand::SLUG, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

// A second connection that holds the write lock, so the writer under test is refused at once.
fn lock_writes(dir: &Path) -> Connection {
    let blocker = Connection::open(dir.join("data.db")).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    blocker
}

fn write_two_prompts(conn: &mut Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(Duration::ZERO)?;
    db_write_prompts(conn, &numbered_prompts(2), &mut WrittenRows::new())
}

fn names_in(dir: &Path) -> Vec<String> {
    fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()
}

#[test]
fn a_locked_database_is_retried_then_reported_and_nothing_goes_to_json() {
    let _turn = persist_guard();
    let dir = persist_dir("locked");
    drop(db_conn_at(&dir).expect("a fresh folder opens"));
    let blocker = lock_writes(&dir);

    let attempts = Cell::new(0usize);
    let result = persist_with_retry(&[0, 0, 0], || db_conn_at(&dir), |conn| {
        attempts.set(attempts.get() + 1);
        write_two_prompts(conn)
    });
    assert!(result.is_err(), "a database that stays locked never takes the write");
    assert_eq!(attempts.get(), 4, "one try plus one retry per pause");

    let events = RefCell::new(Vec::new());
    persist_report("prompts", result.as_ref().map(|_| ()).map_err(String::as_str), &|event, kind| {
        events.borrow_mut().push((event.to_string(), kind.to_string()));
    });
    assert_eq!(*events.borrow(), vec![("persist-failed".to_string(), "prompts".to_string())]);
    assert_eq!(persist_failures_now(), vec!["prompts".to_string()], "the window can ask for the state at startup");

    let names = names_in(&dir);
    assert!(
        !names.iter().any(|n| n.starts_with("prompts.json") || n.starts_with("settings.json")),
        "no fallback file may appear next to the database: {names:?}"
    );
    drop(blocker);
    let conn = db_conn_at(&dir).unwrap();
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 0, "the refused write left no rows behind");
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_write_that_succeeds_on_a_retry_is_not_reported() {
    let _turn = persist_guard();
    let dir = persist_dir("retry-wins");
    drop(db_conn_at(&dir).expect("a fresh folder opens"));
    let blocker = RefCell::new(Some(lock_writes(&dir)));

    let attempts = Cell::new(0usize);
    let result = persist_with_retry(&[0, 0, 0], || db_conn_at(&dir), |conn| {
        attempts.set(attempts.get() + 1);
        if attempts.get() == 3 {
            blocker.borrow_mut().take(); // the other program lets go before the second retry
        }
        write_two_prompts(conn)
    });
    assert!(result.is_ok());
    assert_eq!(attempts.get(), 3, "the first try and the first retry failed, the second retry won");

    let events = RefCell::new(Vec::new());
    persist_report("prompts", Ok(()), &|event, kind| events.borrow_mut().push((event.to_string(), kind.to_string())));
    assert!(events.borrow().is_empty(), "nothing was wrong, so nothing is announced");
    assert!(persist_failures_now().is_empty());
    let conn = db_conn_at(&dir).unwrap();
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 2);
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_database_that_cannot_be_opened_is_retried_like_a_locked_one() {
    let _turn = persist_guard();
    let opens = Cell::new(0usize);
    let result = persist_with_retry(&[0, 0, 0], || {
        opens.set(opens.get() + 1);
        None
    }, |_| Ok(()));
    assert_eq!(result.unwrap_err(), "the database could not be opened");
    assert_eq!(opens.get(), 4);
}

#[test]
fn the_failure_is_announced_per_write_and_the_recovery_once_per_kind() {
    let _turn = persist_guard();
    let events = RefCell::new(Vec::new());
    let emit = |event: &str, kind: &str| events.borrow_mut().push(format!("{event}:{kind}"));

    persist_report("prompts", Err("disk full"), &emit);
    persist_report("prompts", Err("disk full"), &emit);
    persist_report("settings", Err("disk full"), &emit);
    assert_eq!(*events.borrow(), ["persist-failed:prompts", "persist-failed:prompts", "persist-failed:settings"]);
    assert_eq!(persist_failures_now(), ["prompts", "settings"], "a kind is listed once however often it failed");

    events.borrow_mut().clear();
    persist_report("prompts", Ok(()), &emit);
    persist_report("prompts", Ok(()), &emit);
    assert_eq!(*events.borrow(), ["persist-recovered:prompts"], "the second success has nothing left to recover");
    assert_eq!(persist_failures_now(), ["settings"], "one kind recovering does not hide the other");
    persist_report("settings", Ok(()), &emit);
    assert!(persist_failures_now().is_empty());
}

#[test]
fn the_window_command_reports_what_failed_so_far() {
    let _turn = persist_guard();
    assert!(persist_failures().is_empty());
    persist_report("trash", Err("disk full"), &|_, _| {});
    assert_eq!(persist_failures(), ["trash"]);
}

#[test]
fn the_retry_schedule_pauses_longer_each_time() {
    assert_eq!(DB_WRITE_BACKOFF_MS.len(), 3, "three retries after the first try");
    assert!(DB_WRITE_BACKOFF_MS.windows(2).all(|pair| pair[0] < pair[1]));
}

// A launch that could not open the database shows an empty library. Saving that emptiness would
// replace the rows that are really there, so the store is locked and a write cannot delete rows
// it never read.
#[test]
fn the_store_of_an_unreadable_database_is_locked_and_deletes_nothing() {
    let dir = persist_dir("unavailable");
    {
        let mut conn = db_conn_at(&dir).unwrap();
        db_write_prompts(&mut conn, &numbered_prompts(3), &mut WrittenRows::new()).unwrap();
    }
    let store = unavailable_store();
    assert!(store.prompts.is_empty() && store.prompts_locked);

    let mut conn = db_conn_at(&dir).unwrap();
    db_write_prompts(&mut conn, &store.prompts, &mut store.written.borrow_mut()).unwrap();
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 3, "a write that never learned about the rows must not delete them, even with the lock bypassed");
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

// The sources of the save and load paths must not bring the file fallback back.
#[test]
fn the_save_and_load_paths_know_no_json_fallback() {
    let save = include_str!("../store_save.rs");
    let load = include_str!("../store_load.rs");
    assert!(!save.contains("write_sealed_json") && !save.contains("prompts.json") && !save.contains("settings.json"));
    assert!(!load.contains("write_sealed_json") && !load.contains("load_store_from_json"), "the load path only imports the legacy files once");
    assert!(save.contains("persist(app, \"prompts\"") && save.contains("persist(app, \"settings\""));
}

// A move between prompts and trash is one write; when it fails, both tables are behind.
#[test]
fn a_failed_move_flags_prompts_and_trash_with_one_announcement() {
    let _turn = persist_guard();
    let events = RefCell::new(Vec::new());
    let emit = |event: &str, kind: &str| events.borrow_mut().push(format!("{event}:{kind}"));

    persist_report_all(&["prompts", "trash"], Err("disk full"), &emit);
    assert_eq!(persist_failures_now(), ["prompts", "trash"]);
    assert_eq!(*events.borrow(), ["persist-failed:prompts"], "one failed write is one toast");
    assert!(persist_pending("trash") && persist_pending("prompts"));

    events.borrow_mut().clear();
    persist_report_all(&["prompts", "trash"], Ok(()), &emit);
    assert!(persist_failures_now().is_empty(), "both kinds clear together");
    assert_eq!(*events.borrow(), ["persist-recovered:prompts", "persist-recovered:trash"]);
}

// While the trash table is behind, a prompts-only write would delete the moved prompt's row
// from `prompts` and leave it in neither table. The two tables are written together then.
#[test]
fn a_prompts_write_while_trash_is_behind_commits_both_tables() {
    let _turn = persist_guard();
    assert!(!prompts_write_needs_trash(), "nothing pending: prompts alone");
    persist_report("prompts", Err("disk full"), &|_, _| {});
    assert!(!prompts_write_needs_trash(), "a prompts-only failure is retried by prompts alone");
    persist_report("trash", Err("disk full"), &|_, _| {});
    assert!(prompts_write_needs_trash());

    let src = include_str!("../store_save.rs");
    let body = &src[src.find("pub(crate) fn save_prompts(").unwrap()..src.find("pub(crate) fn save_trash(").unwrap()];
    assert!(body.contains("prompts_write_needs_trash()") && body.contains("save_prompts_and_trash"));
    let both = &src[src.find("pub(crate) fn save_prompts_and_trash(").unwrap()..src.find("pub(crate) fn save_settings(").unwrap()];
    assert!(both.contains("persist_all(app, &[\"prompts\", \"trash\"]"), "a failed move reports both tables");
}

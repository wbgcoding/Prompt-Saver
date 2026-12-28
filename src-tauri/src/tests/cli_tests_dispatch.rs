use super::*;
use super::standalone::ensure_test_schema;

// ---- a read of a store that could not be read never reports an empty library ----

fn garbage_store_dir(tag: &str) -> TempDir {
    let tmp = TempDir::new(tag);
    std::fs::write(tmp.path().join("data.db"), vec![b'x'; 4096]).unwrap();
    tmp
}

#[test]
fn a_standalone_read_of_a_database_that_will_not_open_exits_three() {
    let tmp = garbage_store_dir("f2-open");
    for items in [&["list"][..], &["search", "x"], &["tag", "list"], &["view", "list"], &["get", "p1"], &["settings", "get", "theme"]] {
        let dir = tmp.path().to_path_buf();
        let code = run_standalone_with(move || dir, &args(items), Path::new("."));
        assert_eq!(code, 3, "{items:?} must not read an unopened store as empty");
    }
}

#[test]
fn a_read_that_does_not_touch_the_store_still_works_when_the_database_will_not_open() {
    let tmp = garbage_store_dir("f2-dirread");
    let dir = tmp.path().to_path_buf();
    assert_eq!(run_standalone_with(move || dir, &args(&["backup", "list"]), Path::new(".")), 0);
}

#[test]
fn a_read_waits_on_the_store_only_for_what_it_reads() {
    let list = Cmd::List { tag: None, favorite: false, trash: false, json: false };
    let get_setting = Cmd::SettingsGet { key: "theme".into(), json: false };
    // Rows that failed to decrypt spoil a library read, not a setting read.
    assert!(unreadable_store_message(&list, true, true).is_some());
    assert!(unreadable_store_message(&get_setting, true, true).is_none());
    assert!(unreadable_store_message(&get_setting, false, false).is_some());
    assert!(unreadable_store_message(&list, false, true).is_none());
    // The view list is read from the settings row.
    let views = Cmd::ViewList { json: false };
    assert!(unreadable_store_message(&views, false, false).is_some());
    assert!(unreadable_store_message(&views, true, true).is_some());
    assert!(unreadable_store_message(&views, false, true).is_none());
}

#[test]
fn a_standalone_library_read_ignores_an_unreadable_settings_row() {
    let tmp = TempDir::new("f2-settings-row");
    ensure_test_schema(tmp.path());
    let conn = db_conn_at(tmp.path()).unwrap();
    conn.execute("INSERT INTO meta(key, value) VALUES('settings', 'not a settings value') ON CONFLICT(key) DO UPDATE SET value = excluded.value", []).unwrap();
    drop(conn);
    // The same answers the running app gives: prompt reads work, only the setting read is refused.
    let dir = tmp.path().to_path_buf();
    assert_eq!(run_standalone_with(move || dir, &args(&["list"]), Path::new(".")), 0);
    let dir = tmp.path().to_path_buf();
    assert_eq!(run_standalone_with(move || dir, &args(&["settings", "get", "theme"]), Path::new(".")), 3);
}

// ---- a standalone run does not leave the data folder claimed ----

#[test]
fn a_standalone_read_leaves_no_claim_on_the_data_folder() {
    let tmp = TempDir::new("f3-read");
    ensure_test_schema(tmp.path());
    let dir = tmp.path().to_path_buf();
    let code = run_standalone_with(move || dir, &args(&["list"]), Path::new("."));
    assert_eq!(code, 0);
    assert!(!crate::store::data_dir_lock_path(tmp.path()).exists(), "a read must not write a lock naming a process that is gone");
}

#[test]
fn a_standalone_write_gives_the_data_folder_back_when_it_is_done() {
    let tmp = TempDir::new("f3-write");
    ensure_test_schema(tmp.path());
    let dir = tmp.path().to_path_buf();
    let code = run_standalone_with(move || dir, &args(&["add", "--name", "n", "--text", "t", "--yes"]), Path::new("."));
    assert_eq!(code, 0);
    assert!(!crate::store::data_dir_lock_path(tmp.path()).exists(), "the claim made for the write must be released");
    let again = tmp.path().to_path_buf();
    assert_eq!(run_standalone_with(move || again, &args(&["list"]), Path::new(".")), 0);
}

#[test]
fn a_standalone_write_clears_the_takeover_markers_it_leaves_behind() {
    let tmp = TempDir::new("f3-markers");
    ensure_test_schema(tmp.path());
    let lock = crate::store::data_dir_lock_path(tmp.path());
    let marker = crate::store::takeover_marker_path(&lock, "dead lock content");
    std::fs::write(&marker, b"").unwrap();
    let dir = tmp.path().to_path_buf();
    let code = run_standalone_with(move || dir, &args(&["add", "--name", "n", "--text", "t", "--yes"]), Path::new("."));
    assert_eq!(code, 0);
    assert!(!marker.exists(), "the claim marker of a finished one-shot run must not stay in the data folder");
}

// ---- which launches are commands ----

#[test]
fn a_typo_or_a_leading_flag_is_a_command_not_a_gui_start() {
    for argv in [&["lsit"][..], &["help"], &["--json", "list"], &["--yes", "delete", "p1"], &["-x"], &["--help"], &["-h"], &["--version"]] {
        assert!(looks_like_cli(&args(argv)), "{argv:?} must be answered by the command line");
    }
    assert!(parse(&args(&["lsit"])).is_err());
    assert_eq!(run_standalone_with(|| PathBuf::from("."), &args(&["lsit"]), Path::new(".")), 1);
}

#[test]
fn nothing_a_start_flag_or_a_file_path_is_a_gui_start() {
    for argv in [&[][..], &["--minimized"], &["--demo"], &["--demo-off"], &["C:\\Users\\Public\\example\\a.txt"], &["a.txt"], &["./a"], &["D:\\x"]] {
        assert!(!looks_like_cli(&args(argv)), "{argv:?} must start the window");
    }
}

#[cfg(windows)]
#[test]
fn a_non_unicode_argument_never_panics_the_launch() {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    let bad = OsString::from_wide(&[0x61, 0xD800, 0x62]);
    assert_eq!(read_launch_args(vec![bad.clone()]), LaunchArgs::Gui);
    assert_eq!(read_launch_args(vec![OsString::from("list"), bad.clone()]), LaunchArgs::BadArgument);
    assert_eq!(
        read_launch_args(vec![OsString::from("list"), OsString::from("--json")]),
        LaunchArgs::Cli(args(&["list", "--json"]))
    );
    assert_eq!(read_launch_args(Vec::<OsString>::new()), LaunchArgs::Gui);
}

// ---- second-launch liveness proof ----

#[test]
fn a_show_ping_answer_counts_only_when_the_main_thread_was_reached() {
    let ok = serde_json::to_vec(&show_ping_response(true, false, false)).unwrap();
    let not_reached = serde_json::to_vec(&show_ping_response(false, false, false)).unwrap();
    assert!(show_ping_proves_life(&ok));
    assert!(!show_ping_proves_life(&not_reached), "a failed liveness proof must not end the new launch");
    assert!(!show_ping_proves_life(b"not json"));
    assert!(!show_ping_proves_life(b""));
}

#[test]
fn an_exiting_instance_answers_with_its_own_code_and_is_no_proof_of_life() {
    assert_eq!(show_ping_response(false, true, false).code, 2);
    assert_eq!(show_ping_response(true, true, false).code, 2, "an exit under way wins over a reached main thread");
    let exiting = serde_json::to_vec(&show_ping_response(false, true, false)).unwrap();
    let hung = serde_json::to_vec(&show_ping_response(false, false, false)).unwrap();
    let ok = serde_json::to_vec(&show_ping_response(true, false, false)).unwrap();
    assert!(!show_ping_proves_life(&exiting), "an exiting instance shows no window");
    assert!(show_ping_says_exiting(&exiting));
    assert!(!show_ping_says_exiting(&hung) && !show_ping_says_exiting(&ok));
    assert!(!show_ping_says_exiting(b"not json") && !show_ping_says_exiting(b""));
}

#[test]
fn a_second_launch_waits_for_an_exiting_instance_and_ends_only_a_silent_one() {
    assert!(wait_instead_of_terminate(true));
    assert!(!wait_instead_of_terminate(false));
}

#[test]
fn waiting_for_a_process_that_cannot_be_opened_reports_not_gone() {
    // pid 0 is the idle process: it cannot be opened for waiting.
    assert!(!wait_for_process_exit(0, 10));
}

// ---- output to a reader that has gone ----

struct GoneReader(i32);

impl std::io::Write for GoneReader {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::from_raw_os_error(self.0))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::Error::from_raw_os_error(self.0))
    }
}

#[test]
fn output_to_a_closed_pipe_is_dropped_instead_of_panicking() {
    // 232 = ERROR_NO_DATA (the pipe is being closed), 109 = ERROR_BROKEN_PIPE
    for code in [232, 109] {
        write_ignoring_closed_pipe(&mut GoneReader(code), format_args!("a prompt\n"));
    }
}

#[test]
fn output_to_a_working_writer_arrives_whole() {
    let mut buf: Vec<u8> = Vec::new();
    write_ignoring_closed_pipe(&mut buf, format_args!("{} {}", "a", 1));
    assert_eq!(buf, b"a 1");
}

// ---- drive-relative paths ----

#[test]
fn a_drive_relative_path_is_refused_not_resolved_in_another_directory() {
    let cwd = Path::new("C:\\work");
    assert!(resolve_path_arg(cwd, "C:out.json").is_err());
    assert!(resolve_path_arg(cwd, "D:list.csv").is_err());
    assert_eq!(resolve_path_arg(cwd, "out.json").unwrap(), cwd.join("out.json"));
    assert_eq!(resolve_path_arg(cwd, "D:\\x\\out.json").unwrap(), PathBuf::from("D:\\x\\out.json"));

    let tmp = TempDir::new("drive-rel");
    let mut store = fixture_store();
    let out = run_cmd(&mut store, tmp.path(), &["export", "C:out.json", "--yes"]);
    assert_eq!(out.code, 1, "{}", out.stderr);
    let out = run_cmd(&mut store, tmp.path(), &["import", "C:in.json", "--yes"]);
    assert_eq!(out.code, 1, "{}", out.stderr);
}

// ---- delete while the Markdown folder sync is on ----

#[test]
fn delete_owes_the_sync_folder_a_marker_only_while_sync_is_on() {
    let tmp = TempDir::new("delete-sync");
    let mut store = fixture_store();
    let id = store.prompts[0].id.clone();
    let other = store.prompts[1].id.clone();
    let out = run_cmd(&mut store, tmp.path(), &["delete", &other, "--yes"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(store.settings.sync_trash_marks.is_empty(), "no marker with the feature off");

    store.settings.ui_flags.insert("promptSync".to_string(), true);
    let out = run_cmd(&mut store, tmp.path(), &["delete", &id, "--yes"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        store.settings.sync_trash_marks.get(&id),
        Some(&0),
        "a delete run without the app must leave the debt that stops the next start bringing the prompt back"
    );
}

// ---- a failed row write leaves the settings row alone ----

#[test]
fn a_standalone_delete_whose_row_write_fails_does_not_write_the_settings_row() {
    let tmp = TempDir::new("f1-pair-write");
    ensure_test_schema(tmp.path());
    let dir = tmp.path().to_path_buf();
    let added = run_standalone_with(move || dir, &args(&["add", "--name", "n", "--text", "t", "--yes"]), Path::new("."));
    assert_eq!(added, 0);
    let id = load_store_headless(tmp.path()).prompts[0].id.clone();
    let conn = db_conn_at(tmp.path()).unwrap();
    // The trash insert of the delete fails, as a busy or broken database would.
    conn.execute_batch("CREATE TRIGGER no_trash BEFORE INSERT ON trash BEGIN SELECT RAISE(ABORT, 'x'); END;").unwrap();
    let settings_row = |conn: &rusqlite::Connection| -> Option<String> {
        conn.query_row("SELECT value FROM meta WHERE key = 'settings'", [], |r| r.get(0)).ok()
    };
    let before = settings_row(&conn);
    drop(conn);
    let dir = tmp.path().to_path_buf();
    let code = run_standalone_with(move || dir, &args(&["delete", &id, "--yes"]), Path::new("."));
    assert_eq!(code, 3, "the failed row write is reported");
    let conn = db_conn_at(tmp.path()).unwrap();
    assert_eq!(settings_row(&conn), before, "the settings half of the change must not reach the disk alone");
    assert!(load_store_headless(tmp.path()).prompts.iter().any(|p| p.id == id), "the prompt stays");
}

// Two writing commands must not both load the store before either has written it.
#[test]
fn a_writing_command_waits_for_the_turn_of_another_one() {
    let tmp = TempDir::new("write-turn");
    ensure_test_schema(tmp.path());
    let turn = take_write_turn(tmp.path(), std::time::Duration::ZERO).expect("free folder");
    let dir = tmp.path().to_path_buf();
    let second = std::thread::spawn(move || {
        run_standalone_with(move || dir, &args(&["settings", "set", "theme", "dark", "--yes"]), Path::new("."))
    });
    std::thread::sleep(std::time::Duration::from_millis(700));
    assert!(!second.is_finished(), "the command ran beside the one holding the turn");
    drop(turn);
    assert_eq!(second.join().unwrap(), 0);
}

// A message that brings its own line break is written as it is, so stderr is the same as the
// running app's answer.
#[test]
fn a_standalone_refusal_ends_in_exactly_one_line_break() {
    let src = include_str!("../cli_callers.rs");
    for line in src.lines().filter(|l| l.contains("errln(")) {
        assert!(!line.contains("\\n\""), "{line}");
        assert!(!line.contains("locked_write_message(") && !line.contains("LEFTOVER_FILES_MESSAGE"), "{line}");
    }
}

// A file on a share that does not answer must not be waited for with the store locked.
#[test]
fn a_forwarded_command_touches_its_file_without_the_store_lock() {
    let src = include_str!("../cli_callers.rs");
    let live = &src[src.find("async fn run_in_process_inner").unwrap()..];
    let tail = &live[live.find("// The store lock, the command and its save").unwrap()..];
    let lock_at = tail.find("lock(&state)").unwrap();
    assert!(tail[..lock_at].contains("read_import("), "the import file is read before the lock");
    for file_work in ["cmd_backup_list_at(", "cmd_export_file("] {
        let call = tail.find(file_work).expect(file_work);
        let branch = &tail[tail[..call].rfind("if let Cmd::").unwrap()..call];
        assert!(branch.contains("drop(store);"), "{file_work} runs after the lock is released");
    }
}

#[test]
fn a_refused_always_on_top_write_is_an_error_and_keeps_the_old_value() {
    let mut settings = crate::Settings::default();
    let before = settings.always_on_top;
    assert!(crate::keep_on_top_setting(&mut settings, !before, |_| false).is_err());
    assert_eq!(settings.always_on_top, before);
    assert!(crate::keep_on_top_setting(&mut settings, !before, |_| true).is_ok());
    assert_eq!(settings.always_on_top, !before);
}

// The app may have been started while the command waited for its turn.
#[test]
fn a_write_is_handed_to_an_app_started_during_the_wait() {
    let tmp = TempDir::new("forward-again");
    ensure_test_schema(tmp.path());
    let _g = crate::tests::DdlockGuard::capture();
    let conn = db_conn_at(tmp.path()).unwrap();
    let settings_row = |conn: &rusqlite::Connection| -> Option<String> {
        conn.query_row("SELECT value FROM meta WHERE key = 'settings'", [], |r| r.get(0)).ok()
    };
    let before = settings_row(&conn);
    let run = |answer: Option<i32>| {
        let argv = args(&["settings", "set", "language", "de", "--yes"]);
        crate::cli::run_standalone_forwarding(|| tmp.path().to_path_buf(), &argv, Path::new("."), move || answer)
    };
    assert_eq!(run(Some(0)), 0);
    assert_eq!(settings_row(&conn), before, "the change belongs to the app");
    assert_eq!(run(None), 0);
    assert_ne!(settings_row(&conn), before);
}

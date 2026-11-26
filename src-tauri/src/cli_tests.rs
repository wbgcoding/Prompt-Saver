use super::*;

// A write command claims the data folder through the process-wide lock state the data-lock
// tests also drive, so every standalone run here holds their serial guard.
fn run_standalone_with(resolve_dir: impl FnOnce() -> PathBuf, argv: &[String], cwd: &Path) -> i32 {
    let _g = crate::tests::DdlockGuard::capture();
    super::run_standalone_with(resolve_dir, argv, cwd)
}

// ---- the pipe server is created inside the runtime, never beside it ----

// Pins the platform fact install_server's shape rests on: a tokio named
// pipe registers with the runtime reactor as it is created, so creating
// the first server instance on the plain setup thread takes the whole
// process down before any window exists. Creating it inside the spawned
// task is what keeps the app startable.
#[test]
fn creating_a_pipe_server_outside_a_runtime_panics_but_works_inside_one() {
    use tokio::net::windows::named_pipe::ServerOptions;
    let name = format!(r"\\.\pipe\prompt-saver-reactor-probe-{}", std::process::id());

    let outside = {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {})); // the panic here is the expected result
        let name = name.clone();
        let result = std::panic::catch_unwind(move || {
            let _ = ServerOptions::new().first_pipe_instance(true).create(&name);
        });
        std::panic::set_hook(previous);
        result
    };
    assert!(outside.is_err(), "a pipe server created off the runtime must panic");

    let rt = tokio::runtime::Builder::new_current_thread().enable_io().build().unwrap();
    rt.block_on(async {
        assert!(
            ServerOptions::new().first_pipe_instance(true).create(&name).is_ok(),
            "inside a runtime the same call must succeed"
        );
    });
}

// ---- a second launch never ends silently ----

#[test]
fn a_running_instance_that_answers_in_time_is_never_taken_over() {
    assert!(!should_take_over_hung_instance(true, true, true));
}

#[test]
fn a_silent_running_instance_is_taken_over_after_the_timeout() {
    assert!(should_take_over_hung_instance(false, true, true));
}

#[test]
fn a_different_executable_path_is_never_taken_over() {
    assert!(!should_take_over_hung_instance(false, true, false));
    assert!(!should_take_over_hung_instance(false, false, false));
}

#[test]
fn a_different_user_is_never_taken_over_even_at_the_same_path() {
    assert!(!should_take_over_hung_instance(false, false, true));
}

// The Win32 half of the same decision, against real processes: without
// this, a failing token or image-name query would silently turn every
// takeover into a no-op while the pure tests above stayed green.
#[test]
fn process_identity_check_recognises_this_process_and_rejects_a_foreign_exe() {
    let (same_user, same_exe) = process_identity_check(std::process::id());
    assert!(same_user, "this process must count as the same user");
    assert!(same_exe, "this process must count as the same executable");

    let mut child = std::process::Command::new("cmd.exe")
        .args(["/c", "ping -n 20 127.0.0.1 >nul"])
        .spawn()
        .expect("a child process to compare against");
    let (child_user, child_exe) = process_identity_check(child.id());
    let _ = child.kill();
    let _ = child.wait();
    assert!(child_user, "a child started by this test runs as the same user");
    assert!(!child_exe, "a different executable must never count as the same one");
}

// A forward goes only to a pipe server that is a live process of this user.
#[test]
fn forwarding_needs_a_known_same_user_pipe_owner() {
    assert!(forward_target_trusted(Some(std::process::id())));
    assert!(!forward_target_trusted(None));
    assert!(!forward_target_trusted(Some(0)));
}

#[test]
fn terminating_a_process_waits_until_it_is_really_gone() {
    let mut child = std::process::Command::new("cmd.exe")
        .args(["/c", "ping -n 60 127.0.0.1 >nul"])
        .spawn()
        .expect("a child process to end");
    let pid = child.id();
    let handle = unsafe {
        windows::Win32::System::Threading::OpenProcess(
            windows::Win32::System::Threading::PROCESS_TERMINATE | windows::Win32::System::Threading::PROCESS_SYNCHRONIZE,
            false,
            pid,
        )
    }
    .expect("a handle to the child");
    let ended = end_process(handle);
    unsafe {
        let _ = windows::Win32::Foundation::CloseHandle(handle);
    }
    assert!(ended, "the child must be reported as ended");
    // A foreign executable is left alone, judged on the handle that would have ended it.
    let mut other = std::process::Command::new("cmd.exe")
        .args(["/c", "ping -n 20 127.0.0.1 >nul"])
        .spawn()
        .expect("a second child process");
    let verdict = take_over_hung_instance(other.id());
    let still_running = other.try_wait().expect("wait").is_none();
    let _ = other.kill();
    let _ = other.wait();
    assert_eq!(verdict, None);
    assert!(still_running, "a process of another executable must survive");
    // Reported gone means gone: the handle is signalled, so a wait here
    // returns at once instead of blocking for the ping's remaining minute.
    assert!(child.try_wait().expect("wait").is_some(), "the process must already be reaped");
}

// A directory under the system temp folder, unique per test, removed on
// drop: the CLI's own store lives in a real folder (portable/APPDATA
// resolution is bypassed entirely by pointing db_conn_at/do_backup_at at
// it directly), so nothing here ever touches the real Prompt Saver data.
struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "prompt-saver-clitest-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn mk_prompt(id: &str, name: &str, text: &str, tags: &[&str], favorite: bool) -> Prompt {
    Prompt {
        id: id.to_string(),
        name: name.to_string(),
        text: text.to_string(),
        color: String::new(),
        image: String::new(),
        show_image: false,
        copy_image: false,
        file_path: String::new(),
        pdf_page: 0,
        icon_path: String::new(),
        caption: String::new(),
        caption_size: 0,
        font: String::new(),
        font_size: 0,
        favorite,
        tags: tags.iter().map(|s| (*s).to_string()).collect(),
        notes: String::new(),
        hotkey: String::new(),
        hotkey_paste: String::new(),
        trashed_at: 0,
        variants: Vec::new(),
        rotate_mode: String::new(),
        rotate_auto: false,
        media_duration_ms: 0,
        media_width: 0,
        media_height: 0,
        media_size_bytes: 0,
        image_text: String::new(),
        secret: false,
    }
}

fn fixture_store() -> Store {
    let mut store = Store {
        prompts: Vec::new(),
        trash: Vec::new(),
        settings: crate::Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: std::cell::RefCell::new(WrittenRows::new()),
    };
    store.settings.views.push(crate::View {
        id: "v1".to_string(),
        name: "Main".to_string(),
        cols: 5,
        rows: 4,
        layouts: std::collections::HashMap::new(),
        color: String::new(),
        members: Vec::new(),
        sync_ids: Vec::new(),
    });
    store.settings.active_view = "v1".to_string();
    store.prompts.push(mk_prompt("p1", "Alpha", "alpha text", &["work"], true));
    store.prompts.push(mk_prompt("p2", "Beta", "beta text", &[], false));
    store
}

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

fn run_cmd(store: &mut Store, dir: &Path, items: &[&str]) -> Outcome {
    let parsed = parse(&args(items)).unwrap_or_else(|e| panic!("expected {items:?} to parse: {e}"));
    let cmd = match parsed {
        Parsed::Run(c) => c,
        Parsed::Help(_) => panic!("expected a command, got help for {items:?}"),
    };
    exec(store, dir, &cmd, Path::new("."))
}

fn parse_err(items: &[&str]) {
    let argv = args(items);
    assert!(parse(&argv).is_err(), "expected {items:?} to fail parsing");
}

// ---- parsing ----

#[test]
fn every_top_level_command_parses_with_its_minimum_arguments() {
    assert!(matches!(parse(&args(&["version"])), Ok(Parsed::Run(Cmd::Version))));
    assert!(matches!(parse(&args(&["list"])), Ok(Parsed::Run(Cmd::List { .. }))));
    assert!(matches!(parse(&args(&["get", "p1"])), Ok(Parsed::Run(Cmd::Get { .. }))));
    assert!(matches!(parse(&args(&["copy", "p1"])), Ok(Parsed::Run(Cmd::Copy { .. }))));
    assert!(matches!(parse(&args(&["add", "--name", "n", "--text", "t"])), Ok(Parsed::Run(Cmd::Add { .. }))));
    assert!(matches!(parse(&args(&["edit", "p1", "--name", "n"])), Ok(Parsed::Run(Cmd::Edit { .. }))));
    assert!(matches!(parse(&args(&["delete", "p1"])), Ok(Parsed::Run(Cmd::Delete { .. }))));
    assert!(matches!(parse(&args(&["restore", "p1"])), Ok(Parsed::Run(Cmd::Restore { .. }))));
    assert!(matches!(parse(&args(&["tag", "list"])), Ok(Parsed::Run(Cmd::TagList { .. }))));
    assert!(matches!(parse(&args(&["tag", "add", "p1", "x"])), Ok(Parsed::Run(Cmd::TagAdd { .. }))));
    assert!(matches!(parse(&args(&["tag", "remove", "p1", "x"])), Ok(Parsed::Run(Cmd::TagRemove { .. }))));
    assert!(matches!(parse(&args(&["view", "list"])), Ok(Parsed::Run(Cmd::ViewList { .. }))));
    assert!(matches!(parse(&args(&["view", "add", "n"])), Ok(Parsed::Run(Cmd::ViewAdd { .. }))));
    assert!(matches!(parse(&args(&["view", "remove", "v1"])), Ok(Parsed::Run(Cmd::ViewRemove { .. }))));
    assert!(matches!(parse(&args(&["search", "q"])), Ok(Parsed::Run(Cmd::Search { .. }))));
    assert!(matches!(parse(&args(&["export", "out.json"])), Ok(Parsed::Run(Cmd::Export { .. }))));
    assert!(matches!(parse(&args(&["import", "in.json"])), Ok(Parsed::Run(Cmd::Import { .. }))));
    assert!(matches!(parse(&args(&["backup", "create"])), Ok(Parsed::Run(Cmd::BackupCreate { .. }))));
    assert!(matches!(parse(&args(&["backup", "list"])), Ok(Parsed::Run(Cmd::BackupList { .. }))));
    assert!(matches!(parse(&args(&["backup", "restore", "2024-01-01_00-00-00"])), Ok(Parsed::Run(Cmd::BackupRestore { .. }))));
    assert!(matches!(parse(&args(&["settings", "get", "theme"])), Ok(Parsed::Run(Cmd::SettingsGet { .. }))));
    assert!(matches!(parse(&args(&["settings", "set", "theme", "dark"])), Ok(Parsed::Run(Cmd::SettingsSet { .. }))));
}

#[test]
fn missing_required_arguments_are_a_bad_invocation() {
    parse_err(&["get"]);
    parse_err(&["copy"]);
    parse_err(&["add", "--name", "n"]); // no --text
    parse_err(&["add", "--text", "t"]); // no --name
    parse_err(&["delete"]);
    parse_err(&["restore"]);
    parse_err(&["tag"]);
    parse_err(&["tag", "add", "p1"]); // no tag name
    parse_err(&["view"]);
    parse_err(&["view", "add"]); // no name
    parse_err(&["search"]);
    parse_err(&["export"]);
    parse_err(&["import"]);
    parse_err(&["backup"]);
    parse_err(&["backup", "restore"]);
    parse_err(&["settings"]);
    parse_err(&["settings", "get"]);
    parse_err(&["settings", "set", "theme"]); // no value
    parse_err(&["nonsense"]);
    parse_err(&["get", "p1", "--extra"]); // unexpected argument
    parse_err(&["edit", "p1"]); // nothing to change
}

#[test]
fn edit_rejects_favorite_and_no_favorite_together() {
    parse_err(&["edit", "p1", "--favorite", "--no-favorite"]);
}

#[test]
fn ids_with_an_invalid_shape_are_rejected_before_any_lookup() {
    parse_err(&["get", "../escape"]);
    parse_err(&["get", "id with spaces"]);
    parse_err(&["get", ""]);
}

#[test]
fn bare_help_never_needs_the_rest_of_the_arguments() {
    assert!(matches!(parse(&args(&["--help"])), Ok(Parsed::Help(_))));
    assert!(matches!(parse(&args(&["get", "--help"])), Ok(Parsed::Help(_))));
    assert!(matches!(parse(&args(&["tag", "--help"])), Ok(Parsed::Help(_))));
    assert!(matches!(parse(&args(&["tag", "add", "--help"])), Ok(Parsed::Help(_))));
    assert!(matches!(parse(&args(&["backup", "restore", "--help"])), Ok(Parsed::Help(_))));
}

// ---- list / get / copy / search: exit codes and both output forms ----

#[test]
fn list_prints_every_prompt_in_text_and_json() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let text = run_cmd(&mut store, &dir, &["list"]);
    assert_eq!(text.code, 0);
    assert!(text.stdout.contains("p1") && text.stdout.contains("p2"));
    let json = run_cmd(&mut store, &dir, &["list", "--json"]);
    assert_eq!(json.code, 0);
    let parsed: Vec<serde_json::Value> = serde_json::from_str(json.stdout.trim()).expect("valid JSON array");
    assert_eq!(parsed.len(), 2);
}

#[test]
fn list_favorite_filters_down_to_the_starred_prompt() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["list", "--favorite"]);
    assert_eq!(out.code, 0);
    assert!(out.stdout.contains("p1"));
    assert!(!out.stdout.contains("p2"));
}

#[test]
fn get_returns_not_found_for_an_unknown_id() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["get", "does-not-exist"]);
    assert_eq!(out.code, 2);
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty());
}

#[test]
fn get_prints_the_full_prompt_in_text_and_json() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let text = run_cmd(&mut store, &dir, &["get", "p1"]);
    assert_eq!(text.code, 0);
    assert!(text.stdout.contains("alpha text"));
    let json = run_cmd(&mut store, &dir, &["get", "p1", "--json"]);
    assert_eq!(json.code, 0);
    let v: serde_json::Value = serde_json::from_str(json.stdout.trim()).expect("valid JSON object");
    assert_eq!(v["id"], "p1");
    assert_eq!(v["text"], "alpha text");
}

#[test]
fn copy_reports_not_found_for_an_unknown_id() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["copy", "does-not-exist"]);
    assert_eq!(out.code, 2);
}

#[test]
fn copy_never_changes_the_store() {
    let mut store = fixture_store();
    let before = store.prompts.len();
    let dir = std::env::temp_dir();
    let _ = run_cmd(&mut store, &dir, &["copy", "p1"]);
    assert_eq!(store.prompts.len(), before);
}

#[test]
fn search_matches_name_text_and_tags_case_insensitively() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let by_name = run_cmd(&mut store, &dir, &["search", "ALPHA"]);
    assert!(by_name.stdout.contains("p1") && !by_name.stdout.contains("p2"));
    let by_tag = run_cmd(&mut store, &dir, &["search", "", "--tag", "work"]);
    assert!(by_tag.stdout.contains("p1") && !by_tag.stdout.contains("p2"));
    let none = run_cmd(&mut store, &dir, &["search", "no-such-word-anywhere"]);
    assert!(none.stdout.is_empty());
}

#[test]
fn search_never_matches_the_ciphertext_of_a_confidential_prompt() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    store.prompts[0].secret = true;
    store.prompts[0].text = "zzsealedblobzz".to_string();
    let name = store.prompts[0].name.to_lowercase();
    let by_text = run_cmd(&mut store, &dir, &["search", "sealedblob"]);
    assert!(by_text.stdout.is_empty(), "the stored text of a confidential prompt is not searchable");
    let by_name = run_cmd(&mut store, &dir, &["search", &name]);
    assert!(by_name.stdout.contains("p1"), "its name still is");
}

// ---- mutating commands: refused without --yes, applied with it ----

#[test]
fn add_is_refused_without_yes_and_leaves_the_store_untouched() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let before = store.prompts.len();
    let out = run_cmd(&mut store, &dir, &["add", "--name", "New", "--text", "hi"]);
    assert_eq!(out.code, 4);
    assert_eq!(store.prompts.len(), before);
}

#[test]
fn add_with_yes_appends_a_new_prompt_and_prints_its_id() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let before = store.prompts.len();
    let out = run_cmd(&mut store, &dir, &["add", "--name", "New", "--text", "hi", "--tags", "a,b", "--yes"]);
    assert_eq!(out.code, 0);
    assert_eq!(store.prompts.len(), before + 1);
    let new_id = out.stdout.trim();
    let added = store.prompts.iter().find(|p| p.id == new_id).expect("new prompt present");
    assert_eq!(added.name, "New");
    assert_eq!(added.tags, vec!["a".to_string(), "b".to_string()]);
    // JSON form reports the same id as an object field, not a bare line.
    let out2 = run_cmd(&mut store, &dir, &["add", "--name", "N2", "--text", "t2", "--yes", "--json"]);
    let v: serde_json::Value = serde_json::from_str(out2.stdout.trim()).unwrap();
    assert!(v["id"].as_str().is_some());
}

#[test]
fn add_rejects_an_over_long_tag_and_changes_nothing() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let before = store.prompts.len();
    let long_tag = "x".repeat(61);
    let out = run_cmd(&mut store, &dir, &["add", "--name", "New", "--text", "hi", "--tags", &long_tag, "--yes"]);
    assert_eq!(out.code, 4);
    assert_eq!(store.prompts.len(), before);
}

#[test]
fn edit_is_refused_without_yes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["edit", "p1", "--name", "Changed"]);
    assert_eq!(out.code, 4);
    assert_eq!(store.prompts[0].name, "Alpha");
}

#[test]
fn edit_with_yes_changes_only_the_given_fields() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["edit", "p1", "--favorite" /* already true */, "--notes", "hello", "--yes"]);
    assert_eq!(out.code, 0);
    let p = store.prompts.iter().find(|p| p.id == "p1").unwrap();
    assert_eq!(p.text, "alpha text"); // untouched
    assert_eq!(p.notes, "hello");
}

#[test]
fn edit_on_an_unknown_id_is_not_found() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["edit", "ghost", "--name", "x", "--yes"]);
    assert_eq!(out.code, 2);
}

#[test]
fn delete_moves_a_prompt_to_the_trash_only_with_yes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let refused = run_cmd(&mut store, &dir, &["delete", "p1"]);
    assert_eq!(refused.code, 4);
    assert_eq!(store.prompts.len(), 2);
    let ok = run_cmd(&mut store, &dir, &["delete", "p1", "--yes"]);
    assert_eq!(ok.code, 0);
    assert_eq!(store.prompts.len(), 1);
    assert_eq!(store.trash.len(), 1);
    assert_eq!(store.trash[0].id, "p1");
}

#[test]
fn delete_of_an_unknown_id_is_not_found() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["delete", "ghost", "--yes"]);
    assert_eq!(out.code, 2);
}

#[test]
fn restore_moves_a_trashed_prompt_back_only_with_yes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let _ = run_cmd(&mut store, &dir, &["delete", "p1", "--yes"]);
    let refused = run_cmd(&mut store, &dir, &["restore", "p1"]);
    assert_eq!(refused.code, 4);
    assert_eq!(store.trash.len(), 1);
    let ok = run_cmd(&mut store, &dir, &["restore", "p1", "--yes"]);
    assert_eq!(ok.code, 0);
    assert_eq!(store.trash.len(), 0);
    assert!(store.prompts.iter().any(|p| p.id == "p1"));
    assert!(ok.mutated_settings, "the view placement is a settings change and must be saved");
    let view = store.settings.active_view_mut();
    assert!(view.members.iter().any(|m| m == "p1"), "a restored prompt belongs to the active view again");
    assert!(view.layouts.values().any(|l| l.contains_key("p1")), "and sits on a free cell");
}

#[test]
fn restore_gives_a_fresh_id_when_a_live_prompt_already_holds_it() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let mut twin = store.prompts.iter().find(|p| p.id == "p1").unwrap().clone();
    twin.trashed_at = 5;
    store.trash.push(twin);
    let live = store.prompts.len();
    let ok = run_cmd(&mut store, &dir, &["restore", "p1", "--yes"]);
    assert_eq!(ok.code, 0);
    assert!(store.trash.is_empty());
    assert_eq!(store.prompts.len(), live + 1);
    let mut ids: Vec<&str> = store.prompts.iter().map(|p| p.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), live + 1, "no two prompts may share an id, the write would refuse them");
}

#[test]
fn tag_add_and_remove_round_trip_only_with_yes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let refused = run_cmd(&mut store, &dir, &["tag", "add", "p2", "urgent"]);
    assert_eq!(refused.code, 4);
    assert!(store.prompts[1].tags.is_empty());
    let ok = run_cmd(&mut store, &dir, &["tag", "add", "p2", "urgent", "--yes"]);
    assert_eq!(ok.code, 0);
    assert_eq!(store.prompts[1].tags, vec!["urgent".to_string()]);
    let missing = run_cmd(&mut store, &dir, &["tag", "remove", "p2", "no-such-tag", "--yes"]);
    assert_eq!(missing.code, 2);
    let removed = run_cmd(&mut store, &dir, &["tag", "remove", "p2", "urgent", "--yes"]);
    assert_eq!(removed.code, 0);
    assert!(store.prompts[1].tags.is_empty());
}

#[test]
fn tag_list_counts_every_distinct_tag() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["tag", "list", "--json"]);
    assert_eq!(out.code, 0);
    let rows: Vec<serde_json::Value> = serde_json::from_str(out.stdout.trim()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["name"], "work");
    assert_eq!(rows[0]["count"], 1);
}

#[test]
fn view_add_and_remove_round_trip_only_with_yes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let refused = run_cmd(&mut store, &dir, &["view", "add", "Second"]);
    assert_eq!(refused.code, 4);
    assert_eq!(store.settings.views.len(), 1);
    let ok = run_cmd(&mut store, &dir, &["view", "add", "Second", "--yes"]);
    assert_eq!(ok.code, 0);
    assert_eq!(store.settings.views.len(), 2);
    let new_id = ok.stdout.trim().to_string();
    let remove_last = run_cmd(&mut store, &dir, &["view", "remove", "v1", "--yes"]);
    assert_eq!(remove_last.code, 0);
    assert_eq!(store.settings.views.len(), 1);
    // The one remaining view can never be removed.
    let refused_last = run_cmd(&mut store, &dir, &["view", "remove", &new_id, "--yes"]);
    assert_eq!(refused_last.code, 4);
    assert_eq!(store.settings.views.len(), 1);
}

#[test]
fn view_remove_dissolves_the_grid_folders_of_that_view() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let ok = run_cmd(&mut store, &dir, &["view", "add", "Second", "--yes"]);
    let new_id = ok.stdout.trim().to_string();
    store.settings.tile_folders.push(crate::TileFolder {
        id: "f1".to_string(),
        name: "Folder".to_string(),
        color: String::new(),
        view_id: new_id.clone(),
        cell: [0, 0],
        members: vec!["p1".to_string(), "p2".to_string()],
    });
    let out = run_cmd(&mut store, &dir, &["view", "remove", &new_id, "--yes"]);
    assert_eq!(out.code, 0);
    assert!(store.settings.tile_folders.is_empty());
}

#[test]
fn view_remove_of_an_unknown_id_is_not_found() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["view", "remove", "ghost", "--yes"]);
    assert_eq!(out.code, 2);
}

// ---- settings ----

#[test]
fn settings_get_reports_not_found_for_an_unknown_key() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["settings", "get", "not-a-real-key"]);
    assert_eq!(out.code, 2);
}

#[test]
fn leftover_receiver_secrets_can_neither_be_read_nor_written_here() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    for key in ["remoteTlsKey", "remoteTlsCert", "remoteTlsCa", "remotePasswordHash"] {
        store.settings.ui_texts.insert(key.to_string(), "sealed".to_string());
        let got = run_cmd(&mut store, &dir, &["settings", "get", key]);
        assert_eq!(got.code, 2, "{key} must not be readable");
        assert!(!got.stdout.contains("sealed"));
        let set = run_cmd(&mut store, &dir, &["settings", "set", key, "planted", "--yes"]);
        assert_ne!(set.code, 0, "{key} must not be writable");
        assert_eq!(store.settings.ui_texts.get(key).map(String::as_str), Some("sealed"));
    }
}

#[test]
fn a_refused_write_leaves_the_live_store_as_it_was() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let id = store.prompts[0].id.clone();
    let before = (serde_json::to_string(&store.prompts).unwrap(), serde_json::to_string(&store.trash).unwrap(), serde_json::to_string(&store.settings).unwrap());
    for items in [vec!["delete", id.as_str(), "--yes"], vec!["settings", "set", "myFlag", "true", "--yes"]] {
        let parsed = match parse(&args(&items)).unwrap() {
            Parsed::Run(c) => c,
            Parsed::Help(_) => panic!("help"),
        };
        let out = exec_persisted(&mut store, &dir, &parsed, Path::new("."), |_, _| false);
        assert_eq!(out.code, 3, "{items:?}");
        let after = (serde_json::to_string(&store.prompts).unwrap(), serde_json::to_string(&store.trash).unwrap(), serde_json::to_string(&store.settings).unwrap());
        assert_eq!(after, before, "{items:?} must not change the live store");
    }
    let ok = match parse(&args(&["settings", "set", "myFlag", "true", "--yes"])).unwrap() {
        Parsed::Run(c) => c,
        Parsed::Help(_) => panic!("help"),
    };
    assert_eq!(exec_persisted(&mut store, &dir, &ok, Path::new("."), |_, _| true).code, 0);
    assert_eq!(store.settings.ui_flags.get("myFlag"), Some(&true));
}

#[test]
fn settings_set_ocr_index_off_erases_the_picture_text() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    store.settings.ui_flags.insert("ocrIndex".into(), true);
    store.prompts[0].image_text = "read from a picture".into();
    let set = run_cmd(&mut store, &dir, &["settings", "set", "ocrIndex", "false", "--yes"]);
    assert_eq!(set.code, 0);
    assert!(set.mutated_settings && set.mutated_prompts && set.mutated_trash);
    assert_eq!(store.settings.ui_flags.get("ocrIndex"), Some(&false));
    assert!(store.prompts.iter().all(|p| p.image_text.is_empty()));
}

#[test]
fn settings_set_refuses_non_finite_numbers_and_clamps_the_rest() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    for value in ["NaN", "nan", "inf", "-inf", "infinity", "1e999"] {
        let set = run_cmd(&mut store, &dir, &["settings", "set", "hoverLift", value, "--yes"]);
        assert_eq!(set.code, 4, "{value} must be refused");
        assert!(!set.mutated_settings);
        assert!(!store.settings.ui_values.contains_key("hoverLift"), "{value} was stored");
    }
    let set = run_cmd(&mut store, &dir, &["settings", "set", "importFolderMax", "1e18", "--yes"]);
    assert_eq!(set.code, 0);
    assert_eq!(store.settings.ui_values["importFolderMax"], 2000.0);
    // Stored settings with a non-finite number would not load again; the load path drops it too.
    let mut s = crate::Settings::default();
    s.ui_values.insert("keyWithoutARange".into(), f64::NAN);
    s.migrate();
    assert!(!s.ui_values.contains_key("keyWithoutARange"));
}

#[test]
fn settings_set_refuses_every_key_with_its_own_dedicated_writer() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    for key in [
        "syncDir", "recordingDir", "screenshotDir", "videoExportDir", "backupDir", "secretVaultSalt", "secretVaultVerify", "secretVaultWrap", "secretVaultRecovery", "secretVaultRecoveryAsked",
        "backupPw", "remoteNetworkFilter", "remoteApi", "remoteAllowedRanges", "remotePort", "remoteRateLimit", "remoteTlsShortLived",
        "clipWatcher", "urlSchemeCopyAllowed", "urlScheme", "demoMode", "promptSync",
        "voiceOnlineOk",
    ] {
        let before = serde_json::to_string(&store.settings).unwrap();
        for value in ["true", "12", "x"] {
            let set = run_cmd(&mut store, &dir, &["settings", "set", key, value, "--yes"]);
            assert_eq!(set.code, 4, "{key} must not be writable here");
            assert!(!set.mutated_settings, "{key} must not flag a settings write");
        }
        assert_eq!(serde_json::to_string(&store.settings).unwrap(), before, "{key} changed the store");
    }
}

#[test]
fn settings_get_and_get_keep_the_vault_material_to_themselves() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    for key in ["secretVaultSalt", "secretVaultVerify", "secretVaultWrap", "secretVaultRecovery", "secretVaultRecoveryAsked", "backupPw"] {
        store.settings.ui_texts.insert(key.to_string(), "sealed-bytes".to_string());
        let got = run_cmd(&mut store, &dir, &["settings", "get", key]);
        assert_ne!(got.code, 0, "{key} must not be readable here");
        assert!(!got.stdout.contains("sealed-bytes"));
    }
    store.prompts[0].secret = true;
    store.prompts[0].text = "CIPHERTEXT".to_string();
    for extra in [&[][..], &["--json"][..]] {
        let mut argv = vec!["get", "p1"];
        argv.extend_from_slice(extra);
        let got = run_cmd(&mut store, &dir, &argv);
        assert_ne!(got.code, 0);
        assert!(!got.stdout.contains("CIPHERTEXT") && !got.stderr.contains("CIPHERTEXT"));
    }
    let plain = run_cmd(&mut store, &dir, &["get", "p2"]);
    assert_eq!(plain.code, 0);
}

#[test]
fn settings_round_trips_a_well_known_and_a_generic_key_only_with_yes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let refused = run_cmd(&mut store, &dir, &["settings", "set", "theme", "dark"]);
    assert_eq!(refused.code, 4);
    assert_ne!(store.settings.theme, "dark");
    let ok = run_cmd(&mut store, &dir, &["settings", "set", "theme", "dark", "--yes"]);
    assert_eq!(ok.code, 0);
    assert_eq!(store.settings.theme, "dark");
    let got = run_cmd(&mut store, &dir, &["settings", "get", "theme"]);
    assert_eq!(got.stdout.trim(), "dark");

    let _ = run_cmd(&mut store, &dir, &["settings", "set", "myFlag", "true", "--yes"]);
    assert_eq!(store.settings.ui_flags.get("myFlag"), Some(&true));
    let _ = run_cmd(&mut store, &dir, &["settings", "set", "myNumber", "12.5", "--yes"]);
    assert_eq!(ui_value_stored(&store.settings, "myNumber"), Some(12.5));
    let _ = run_cmd(&mut store, &dir, &["settings", "set", "myText", "hello", "--yes"]);
    assert_eq!(store.settings.ui_texts.get("myText").map(String::as_str), Some("hello"));
}

// ---- export / import: real files, since export writes and import reads one ----

#[test]
fn export_writes_a_file_and_refuses_to_overwrite_without_yes() {
    let tmp = TempDir::new("export");
    let out_path = tmp.path().join("out.json");
    let out_str = out_path.to_string_lossy().to_string();
    let mut store = fixture_store();
    let export_cmd = |confirmed: bool| Cmd::Export { path: out_str.clone(), format: "json".to_string(), ids: None, confirmed };

    let first = exec(&mut store, tmp.path(), &export_cmd(false), Path::new("."));
    assert_eq!(first.code, 0, "a new file needs no --yes: {}", first.stderr);
    assert!(out_path.exists());

    let refused = exec(&mut store, tmp.path(), &export_cmd(false), Path::new("."));
    assert_eq!(refused.code, 4, "an existing file must not be silently overwritten");

    let overwritten = exec(&mut store, tmp.path(), &export_cmd(true), Path::new("."));
    assert_eq!(overwritten.code, 0);
}

#[test]
fn export_leaves_confidential_entries_out() {
    let tmp = TempDir::new("export-secret");
    let mut store = fixture_store();
    store.prompts[0].secret = true;
    store.prompts[0].text = "SEALED-CIPHERTEXT".to_string();
    let out = exec(&mut store, tmp.path(), &Cmd::Export { path: "s.json".to_string(), format: "json".to_string(), ids: None, confirmed: false }, tmp.path());
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stdout.contains("exported 1 prompt"), "{}", out.stdout);
    let written = std::fs::read_to_string(tmp.path().join("s.json")).unwrap();
    assert!(!written.contains("SEALED-CIPHERTEXT"));
    assert!(written.contains("beta text"));
}

#[test]
fn export_ids_never_widen_or_silently_narrow_the_selection() {
    // A selection that came out empty is a usage error, not "export everything".
    for empty in ["", ",", " , "] {
        assert!(parse(&args(&["export", "o.json", "--ids", empty])).is_err(), "--ids {empty:?} must be refused");
    }
    let tmp = TempDir::new("export-ids");
    let mut store = fixture_store();
    let known = store.prompts[0].id.clone();
    let run = |store: &mut Store, ids: &[&str]| {
        let cmd = Cmd::Export { path: "o.json".to_string(), format: "json".to_string(), ids: Some(ids.iter().map(|s| s.to_string()).collect()), confirmed: true };
        exec(store, tmp.path(), &cmd, tmp.path())
    };
    let out = run(&mut store, &[&known, "p_missing"]);
    assert_eq!(out.code, 2);
    assert!(out.stderr.contains("p_missing"), "{}", out.stderr);
    assert!(!tmp.path().join("o.json").exists(), "nothing is written when an id is unknown");
    let ok = run(&mut store, &[&known]);
    assert_eq!(ok.code, 0, "{}", ok.stderr);
    assert!(ok.stdout.contains("exported 1 prompt"), "{}", ok.stdout);
}

#[test]
fn export_relative_paths_resolve_against_the_callers_cwd_not_this_process() {
    let tmp = TempDir::new("export-cwd");
    let mut store = fixture_store();
    let out = exec(&mut store, tmp.path(), &Cmd::Export { path: "rel.json".to_string(), format: "json".to_string(), ids: None, confirmed: false }, tmp.path());
    assert_eq!(out.code, 0);
    assert!(tmp.path().join("rel.json").exists());
}

#[test]
fn import_requires_yes_and_appends_exported_prompts() {
    let tmp = TempDir::new("import");
    let mut store = fixture_store();
    let export_path = tmp.path().join("dump.json");
    let e = exec(&mut store, tmp.path(), &Cmd::Export { path: export_path.to_string_lossy().to_string(), format: "json".to_string(), ids: None, confirmed: false }, Path::new("."));
    assert_eq!(e.code, 0);

    let mut fresh = Store { prompts: Vec::new(), trash: Vec::new(), settings: crate::Settings::default(), prompts_locked: false, search_index: Default::default(), written: std::cell::RefCell::new(WrittenRows::new()) };
    let refused = run_cmd(&mut fresh, tmp.path(), &["import", export_path.to_str().unwrap()]);
    assert_eq!(refused.code, 4);
    assert_eq!(fresh.prompts.len(), 0);
    let ok = run_cmd(&mut fresh, tmp.path(), &["import", export_path.to_str().unwrap(), "--yes"]);
    assert_eq!(ok.code, 0);
    assert_eq!(fresh.prompts.len(), 2);
}

#[test]
fn import_of_a_missing_file_fails_cleanly() {
    let tmp = TempDir::new("import-missing");
    let mut store = fixture_store();
    let out = run_cmd(&mut store, tmp.path(), &["import", "does-not-exist.json", "--yes"]);
    assert_eq!(out.code, 2, "a missing file is not a locked store");
}

#[test]
fn a_file_problem_is_a_bad_path_not_a_locked_store() {
    let tmp = TempDir::new("file-problems");
    let mut store = fixture_store();
    // A folder where a file is expected exists but cannot be read as one.
    std::fs::create_dir(tmp.path().join("folder.json")).unwrap();
    assert_eq!(run_cmd(&mut store, tmp.path(), &["import", tmp.path().join("folder.json").to_str().unwrap(), "--yes"]).code, 1);
    // An export whose parent is a file cannot be written.
    std::fs::write(tmp.path().join("plain.txt"), "x").unwrap();
    assert_eq!(run_cmd(&mut store, tmp.path(), &["export", tmp.path().join("plain.txt").join("out.json").to_str().unwrap(), "--yes"]).code, 1);
}

// ---- backups: real files under a temp "data dir" ----

#[test]
fn backup_create_then_list_finds_the_new_snapshot() {
    let tmp = TempDir::new("backup");
    // do_backup_at requires a real data.db to snapshot.
    let mut conn = db_conn_at(tmp.path()).expect("open store");
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &[], &mut written).ok();
    let store = fixture_store();
    let created = cmd_backup_create(&store, tmp.path(), Some(1), true);
    assert_eq!(created.code, 0, "stderr: {}", created.stderr);
    let listed = cmd_backup_list(&store, tmp.path(), true);
    assert_eq!(listed.code, 0);
    let rows: Vec<serde_json::Value> = serde_json::from_str(listed.stdout.trim()).unwrap();
    assert_eq!(rows.len(), 1);
}

// A full restore replaces the database, so the old journal files go with it. (A selective
// restore leaves them alone; SQLite itself folds or drops them when it closes the live file.)
#[test]
fn a_full_restore_removes_the_old_journal_files() {
    let tmp = TempDir::new("restore-journal");
    let mut conn = db_conn_at(tmp.path()).expect("open store");
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &[], &mut written).ok();
    drop(conn);
    let store = fixture_store();
    let created = cmd_backup_create(&store, tmp.path(), Some(5), true);
    assert_eq!(created.code, 0, "stderr: {}", created.stderr);
    let name = serde_json::from_str::<serde_json::Value>(created.stdout.trim()).unwrap()["name"].as_str().unwrap().to_string();
    let wal = tmp.path().join("data.db-wal");
    let shm = tmp.path().join("data.db-shm");
    std::fs::write(&wal, b"journal").unwrap();
    std::fs::write(&shm, b"index").unwrap();
    restore_backup_standalone(tmp.path(), &name, 5, "all", &store.settings).unwrap();
    assert!(!wal.exists() && !shm.exists());
}

#[test]
fn backup_restore_is_refused_without_yes_at_the_launch_dispatch_level() {
    // The refusal for backup restore happens before either caller (live or
    // standalone) touches a single file: checked directly on the parsed
    // command here, since exec() itself is never reached for this one.
    let cmd = match parse(&args(&["backup", "restore", "2024-01-01_00-00-00"])).unwrap() {
        Parsed::Run(c) => c,
        Parsed::Help(_) => unreachable!(),
    };
    assert!(!confirmed_of(&cmd));
    assert!(is_mutating(&cmd));
}

#[test]
fn backup_create_counts_as_a_data_folder_write_without_needing_confirmation() {
    let cmd = match parse(&args(&["backup", "create"])) {
        Ok(Parsed::Run(c)) => c,
        _ => unreachable!(),
    };
    assert!(writes_data_folder(&cmd), "a read-only instance must refuse a backup create");
    assert!(!is_mutating(&cmd), "it still needs no --yes");
    let list = match parse(&args(&["list"])) {
        Ok(Parsed::Run(c)) => c,
        _ => unreachable!(),
    };
    assert!(!writes_data_folder(&list));
}

// ---- housekeeping commands: sweep-recordings, backfill-media-meta ----

fn parsed_cmd(items: &[&str]) -> Cmd {
    match parse(&args(items)) {
        Ok(Parsed::Run(c)) => c,
        _ => panic!("expected {items:?} to parse as a command"),
    }
}

#[test]
fn housekeeping_commands_parse_need_yes_and_take_no_other_arguments() {
    for name in ["sweep-recordings", "backfill-media-meta"] {
        let bare = parsed_cmd(&[name]);
        assert!(is_mutating(&bare) && !confirmed_of(&bare), "{name} is refused without --yes");
        assert!(writes_data_folder(&bare), "{name} must be refused by a read-only instance");
        assert!(dry_run_description(&bare).starts_with("would "));
        assert!(confirmed_of(&parsed_cmd(&[name, "--yes"])));
        assert!(matches!(
            parsed_cmd(&[name, "--yes", "--json"]),
            Cmd::SweepRecordings { json: true, .. } | Cmd::BackfillMediaMeta { json: true, .. }
        ));
        parse_err(&[name, "--yes", "extra"]);
        parse_err(&[name, "--bogus"]);
    }
}

#[test]
fn sweep_recordings_removes_only_what_nobody_keeps() {
    let tmp = TempDir::new("sweep");
    let rec = tmp.path().join("recordings");
    std::fs::create_dir_all(&rec).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(400 * 86_400);
    let make = |name: &str, age: Option<std::time::SystemTime>| {
        let p = rec.join(name);
        std::fs::write(&p, b"0123456789").unwrap();
        if let Some(t) = age {
            std::fs::OpenOptions::new().write(true).open(&p).unwrap().set_modified(t).unwrap();
        }
        p
    };
    let stale = make("stale.webm", Some(old));
    let kept = make("kept.webm", Some(old));
    let fresh = make("fresh.webm", None);
    let mut store = fixture_store();
    // The discard trash lives under the user's own folders: switched off so a test never reaches them.
    store.settings.ui_values.insert("recDiscardKeepH".to_string(), 0.0);
    store.prompts[0].file_path = kept.to_string_lossy().to_string();
    let out = run_cmd(&mut store, tmp.path(), &["sweep-recordings", "--yes"]);
    assert_eq!(out.code, 0);
    assert_eq!(out.stdout, "removed 1 file(s), 10 bytes\n");
    assert!(!stale.exists() && kept.exists() && fresh.exists());
    let again = run_cmd(&mut store, tmp.path(), &["sweep-recordings", "--yes", "--json"]);
    assert_eq!(again.stdout, "{\"removed\":0,\"bytes\":0}\n");
}

#[test]
fn backfill_media_meta_measures_unmeasured_attachments_only() {
    let mut store = fixture_store();
    store.prompts[0].file_path = "C:\\clips\\a.mp4".to_string();
    store.prompts[1].file_path = "C:\\clips\\b.mp4".to_string();
    store.prompts[1].media_size_bytes = 5; // already measured
    let seen = std::cell::RefCell::new(Vec::new());
    let probe = |p: &Path| {
        seen.borrow_mut().push(p.to_string_lossy().to_string());
        (1500u64, 640u32, 480u32, 2048u64)
    };
    let out = cmd_backfill_media_meta(&mut store, &probe, false);
    assert_eq!(out.stdout, "updated 1 prompt(s)\n");
    assert_eq!(seen.borrow().as_slice(), ["C:\\clips\\a.mp4"]);
    assert_eq!((store.prompts[0].media_duration_ms, store.prompts[0].media_width, store.prompts[0].media_size_bytes), (1500, 640, 2048));
    assert_eq!(store.prompts[1].media_size_bytes, 5);
    // Nothing left to measure: a second run reports zero.
    let again = cmd_backfill_media_meta(&mut store, &probe, true);
    assert_eq!(again.stdout, "{\"updated\":0}\n");
    // An unreadable file (all zeros) stays unmeasured for a later run.
    store.prompts[0].media_duration_ms = 0;
    store.prompts[0].media_width = 0;
    store.prompts[0].media_size_bytes = 0;
    let unreadable = cmd_backfill_media_meta(&mut store, &|_: &Path| (0, 0, 0, 0), false);
    assert_eq!(unreadable.stdout, "updated 0 prompt(s)\n");
    assert_eq!(store.prompts[0].media_size_bytes, 0);
}

// ---- standalone round trip: a real store on disk, via run_standalone ----

// Exercises exactly what run_standalone() does around exec(): load,
// run, persist by writing straight to the database: against an explicit
// temp directory instead of run_standalone() itself, which resolves its
// folder from APPDATA/portable detection. Those touch process-global state
// (env vars, the exe's own folder) that a parallel test run must not poke,
// so the directory is passed in here rather than faked through them.
// db_conn_at() runs the schema batch once per data folder, so a fresh TempDir
// per test would get its tables anyway; creating them here first keeps the
// tests that open the file directly independent of that.
fn ensure_test_schema(dir: &Path) {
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
    let code = run_standalone(&args(&["not-a-command"]), Path::new("."));
    assert_eq!(code, 1);
}

#[test]
fn run_standalone_prints_help_and_exits_zero() {
    let code = run_standalone(&args(&["--help"]), Path::new("."));
    assert_eq!(code, 0);
}

// ---- pipe framing ----

#[test]
fn frame_round_trips_through_an_in_memory_duplex_pipe() {
    let rt = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build().unwrap();
    rt.block_on(async {
        let (mut a, mut b) = tokio::io::duplex(4096);
        let payload = b"{\"argv\":[\"list\"],\"cwd\":\"C:/\"}".to_vec();
        write_frame(&mut a, &payload).await.unwrap();
        let got = read_frame(&mut b, MAX_FRAME_BYTES).await.unwrap();
        assert_eq!(got, payload);
    });
}

#[test]
fn oversized_frame_is_rejected_instead_of_allocated() {
    use tokio::io::AsyncWriteExt;
    let rt = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build().unwrap();
    rt.block_on(async {
        let (mut a, mut b) = tokio::io::duplex(64);
        // Only the length header is written, never the claimed 100-byte body --
        // proving read_frame rejects on the header alone instead of waiting on
        // (or allocating for) bytes that were never sent.
        a.write_all(&100u32.to_le_bytes()).await.unwrap();
        let err = read_frame(&mut b, 10).await.unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    });
}

// ---- forwarded request: hand-off versus waiting for the result ----

fn time_rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build().unwrap()
}

#[test]
fn forwarded_wait_limits_are_five_seconds_and_ten_minutes() {
    assert_eq!(FORWARD_HANDOFF, std::time::Duration::from_secs(5));
    assert_eq!(FORWARD_RESULT_WAIT, std::time::Duration::from_secs(600));
}

#[test]
fn forwarded_request_waits_past_the_handoff_limit_for_a_slow_result() {
    use std::time::Duration;
    let rt = time_rt();
    rt.block_on(async {
        let (mut client, mut server) = tokio::io::duplex(4096);
        let srv = tokio::spawn(async move {
            let req = read_frame(&mut server, MAX_FRAME_BYTES).await.unwrap();
            assert!(!req.is_empty());
            // Longer than the hand-off limit used below, shorter than the result wait.
            tokio::time::sleep(Duration::from_millis(400)).await;
            let resp = PipeResponse { code: 0, stdout: "done
".into(), stderr: String::new() };
            write_frame(&mut server, &serde_json::to_vec(&resp).unwrap()).await.unwrap();
        });
        match exchange(&mut client, b"{}", Duration::from_millis(100), Duration::from_secs(10)).await {
            Forwarded::Answer(r) => {
                assert_eq!(r.code, 0);
                assert_eq!(r.stdout, "done
");
            }
            _ => panic!("a result slower than the hand-off limit must still be returned"),
        }
        srv.await.unwrap();
    });
}

#[test]
fn forwarded_request_gives_up_only_after_the_result_wait() {
    use std::time::Duration;
    let rt = time_rt();
    rt.block_on(async {
        // The server end stays open and silent: the request is handed over, no answer comes.
        let (mut client, _server) = tokio::io::duplex(4096);
        let started = std::time::Instant::now();
        let out = exchange(&mut client, b"{}", Duration::from_secs(5), Duration::from_millis(300)).await;
        assert!(matches!(out, Forwarded::TimedOut));
        assert!(started.elapsed() >= Duration::from_millis(300));
    });
}

#[test]
fn forwarded_request_the_instance_never_reads_is_not_handed_over() {
    use std::time::Duration;
    let rt = time_rt();
    rt.block_on(async {
        // A pipe buffer far smaller than the request and nobody reading it: the write stalls.
        let (mut client, _server) = tokio::io::duplex(8);
        let big = vec![b'x'; 4096];
        let out = exchange(&mut client, &big, Duration::from_millis(200), Duration::from_secs(10)).await;
        assert!(matches!(out, Forwarded::NotHandedOver));
    });
}

#[test]
fn forwarded_request_reports_a_dropped_connection() {
    use std::time::Duration;
    let rt = time_rt();
    rt.block_on(async {
        let (mut client, mut server) = tokio::io::duplex(4096);
        let srv = tokio::spawn(async move {
            let _ = read_frame(&mut server, MAX_FRAME_BYTES).await;
            // dropped here without an answer
        });
        let out = exchange(&mut client, b"{}", Duration::from_secs(5), Duration::from_secs(10)).await;
        assert!(matches!(out, Forwarded::Closed));
        srv.await.unwrap();
    });
}

// ---- the launch never runs beside a live instance it could not reach ----

fn probe_pipe_name(tag: &str) -> String {
    format!(r"\\.\pipe\prompt-saver-clitest-{tag}-{}", std::process::id())
}

#[test]
fn only_a_missing_or_foreign_pipe_lets_a_launch_run_standalone() {
    assert_eq!(classify_open_failure(Some(ERROR_FILE_NOT_FOUND)), OpenFailure::NoInstance);
    assert_eq!(classify_open_failure(Some(ERROR_ACCESS_DENIED)), OpenFailure::NoInstance);
    assert_eq!(classify_open_failure(Some(ERROR_PIPE_BUSY)), OpenFailure::Busy);
    assert_eq!(classify_open_failure(Some(53)), OpenFailure::Unreachable);
    assert_eq!(classify_open_failure(None), OpenFailure::Unreachable);
}

#[test]
fn a_launch_finding_no_pipe_runs_standalone() {
    let rt = time_rt();
    rt.block_on(async {
        let out = try_forward_at(&probe_pipe_name("none"), std::time::Duration::from_millis(100), &args(&["list"]), Path::new(".")).await;
        assert_eq!(out, None);
    });
}

#[test]
fn a_launch_finding_the_pipe_busy_past_its_wait_exits_three_instead_of_running_beside_the_app() {
    use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};
    let rt = time_rt();
    rt.block_on(async {
        let name = probe_pipe_name("busy");
        let server = ServerOptions::new().first_pipe_instance(true).create(&name).unwrap();
        // One instance, already taken by a client that never lets go: every further open is busy.
        let holder = ClientOptions::new().open(&name).unwrap();
        server.connect().await.unwrap();
        let out = try_forward_at(&name, std::time::Duration::from_millis(150), &args(&["list"]), Path::new(".")).await;
        assert_eq!(out, Some(3));
        drop(holder);
    });
}

#[test]
fn a_second_server_takes_over_the_pipe_once_the_first_is_gone() {
    use tokio::net::windows::named_pipe::ClientOptions;
    let rt = time_rt();
    rt.block_on(async {
        let name = probe_pipe_name("takeover");
        let retry = std::time::Duration::from_millis(30);
        let first = tokio::spawn({
            let name = name.clone();
            async move { serve_pipe(&name, retry, |_| {}).await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let (served_tx, mut served_rx) = tokio::sync::mpsc::unbounded_channel();
        // The pipe name is taken, so this one has to keep trying instead of giving up for good.
        let second = tokio::spawn({
            let name = name.clone();
            async move {
                serve_pipe(&name, retry, move |_| {
                    let _ = served_tx.send(());
                })
                .await
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        first.abort();
        let _ = first.await;
        let mut got = false;
        for _ in 0..40 {
            if let Ok(client) = ClientOptions::new().open(&name) {
                drop(client);
                if tokio::time::timeout(std::time::Duration::from_millis(500), served_rx.recv()).await.is_ok() {
                    got = true;
                    break;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        second.abort();
        assert!(got, "the second server must start answering once the first is gone");
    });
}

#[test]
fn a_client_that_hangs_up_before_it_is_accepted_does_not_end_the_server() {
    use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};
    let rt = time_rt();
    rt.block_on(async {
        let name = probe_pipe_name("hangup");
        let retry = std::time::Duration::from_millis(30);
        let server = ServerOptions::new().first_pipe_instance(true).create(&name).unwrap();
        // The client connects and goes away while nobody is in connect() yet.
        drop(ClientOptions::new().open(&name).unwrap());
        // Whether the vanished client counts as connected is up to the OS; either way the
        // loop must get a fresh instance back instead of ending.
        let (_connected, next) = accept_next(server, &name, retry).await;
        // The instance it hands back is a working one: a real client reaches it.
        let accepting = tokio::spawn(async move {
            let next = next;
            next.connect().await.map(|_| next)
        });
        let client = ClientOptions::new().open(&name).unwrap();
        assert!(accepting.await.unwrap().is_ok());
        drop(client);
    });
}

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
    for argv in [&[][..], &["--minimized"], &["--demo"], &["--demo-off"], &["C:\\Users\\x\\a.txt"], &["a.txt"], &["./a"], &["D:\\x"]] {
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
    let ok = serde_json::to_vec(&show_ping_response(true, false)).unwrap();
    let not_reached = serde_json::to_vec(&show_ping_response(false, false)).unwrap();
    assert!(show_ping_proves_life(&ok));
    assert!(!show_ping_proves_life(&not_reached), "a failed liveness proof must not end the new launch");
    assert!(!show_ping_proves_life(b"not json"));
    assert!(!show_ping_proves_life(b""));
}

#[test]
fn an_exiting_instance_answers_with_its_own_code_and_is_no_proof_of_life() {
    assert_eq!(show_ping_response(false, true).code, 2);
    assert_eq!(show_ping_response(true, true).code, 2, "an exit under way wins over a reached main thread");
    let exiting = serde_json::to_vec(&show_ping_response(false, true)).unwrap();
    let hung = serde_json::to_vec(&show_ping_response(false, false)).unwrap();
    let ok = serde_json::to_vec(&show_ping_response(true, false)).unwrap();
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

// ---- `describe` / docs/automation-manifest.json ----

#[test]
fn describe_is_recognized_as_cli_and_parses_with_no_arguments() {
    assert!(looks_like_cli(&args(&["describe"])));
    assert!(matches!(parse(&args(&["describe"])), Ok(Parsed::Run(Cmd::Describe))));
}

#[test]
fn describe_json_is_valid_json_listing_every_manifest_entry_once() {
    let parsed: serde_json::Value = serde_json::from_str(&describe_json()).expect("describe output must be valid JSON");
    let commands = parsed["commands"].as_array().expect("commands must be an array");
    assert_eq!(commands.len(), MANIFEST_ENTRIES.len());
    assert_eq!(parsed["commands"][0]["name"], "list");
    assert!(parsed["exit_codes"]["4"].as_str().unwrap().contains("refused"));
}

// MUTATING_COMMAND_NAMES feeds the manifest and is_mutating() decides the refusal at run time:
// the two lists must agree for every command the manifest names.
#[test]
fn the_manifest_mutating_flag_matches_is_mutating_for_every_entry() {
    for (name, sub) in MANIFEST_ENTRIES {
        let full = match sub {
            Some(s) => format!("{name} {s}"),
            None => (*name).to_string(),
        };
        let extra: &[&str] = match full.as_str() {
            "list" | "version" | "screenshot" | "tag list" | "view list" | "backup create" | "backup list" | "sweep-recordings" | "backfill-media-meta" => &[],
            "get" | "copy" | "delete" | "restore" | "view remove" | "search" | "export" | "import" | "view add" | "edit-image" => &["x"],
            "add" => &["--name", "n", "--text", "t"],
            "edit" => &["x", "--name", "n"],
            "tag add" | "tag remove" => &["x", "t"],
            "backup restore" => &["2024-01-01_00-00-00"],
            "settings get" => &["theme"],
            "settings set" => &["theme", "dark"],
            other => panic!("add sample arguments for the new manifest entry {other:?}"),
        };
        let mut argv = vec![(*name).to_string()];
        if let Some(s) = sub {
            argv.push((*s).to_string());
        }
        argv.extend(extra.iter().map(|s| (*s).to_string()));
        let cmd = match parse(&argv) {
            Ok(Parsed::Run(c)) => c,
            _ => panic!("{argv:?} must parse as a command"),
        };
        let listed = command_manifest().into_iter().find(|c| c.name == full).unwrap().mutating;
        assert_eq!(listed, is_mutating(&cmd), "manifest flag for {full:?} disagrees with is_mutating");
    }
}

// The path docs/gen_automation_doc.py and docs/automation_doc_check.py
// also read (relative to the crate root, two levels up from src-tauri).
fn manifest_fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("docs").join("automation-manifest.json")
}

// A command added to MANIFEST_ENTRIES without regenerating
// docs/automation-manifest.json (and, downstream, docs/automation.md)
// makes this fail immediately, inside the ordinary `cargo test --lib`
// run: nobody has to remember to run the doc check separately.
#[test]
fn automation_manifest_json_matches_the_generated_source() {
    let expected = serde_json::to_value(command_manifest()).unwrap();
    let on_disk = std::fs::read_to_string(manifest_fixture_path()).expect("docs/automation-manifest.json must exist");
    let on_disk: serde_json::Value = serde_json::from_str(&on_disk).expect("docs/automation-manifest.json must be valid JSON");
    assert_eq!(
        on_disk, expected,
        "docs/automation-manifest.json is stale -- regenerate it with \
         `cargo test --lib -- --ignored regenerate_automation_manifest_json`, then rerun \
         `python tests/gen_automation_doc.py`"
    );
}

// Not run by the ordinary suite (`cargo test --lib` skips `#[ignore]`d
// tests): this is the "kleines Werkzeug" half that writes the fixture;
// `tests/gen_automation_doc.py` is the half that turns it into markdown.
#[test]
#[ignore]
fn regenerate_automation_manifest_json() {
    let json = serde_json::to_string_pretty(&command_manifest()).unwrap();
    std::fs::write(manifest_fixture_path(), format!("{json}\n")).expect("failed to write docs/automation-manifest.json");
}

// ---- docs/automation.md's four "Examples" really run, at this same
// cargo-test level, and their shape matches what the doc claims. Each
// test's name matches the doc's own numbered heading. ----

#[test]
fn docs_example_1_add_matches_the_manual() {
    let dir = TempDir::new("docs-ex1");
    let mut store = fixture_store();
    let out = run_cmd(&mut store, dir.path(), &["add", "--name", "Release checklist", "--text", "1. Bump version...", "--tags", "work,release", "--yes", "--json"]);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let body: serde_json::Value = serde_json::from_str(out.stdout.trim()).expect("add --json must print JSON");
    assert!(body["id"].as_str().is_some_and(|id| !id.is_empty()), "add --json must print {{\"id\": \"...\"}} as documented");
    assert_eq!(body.as_object().unwrap().len(), 1, "add --json's object has exactly one field, id");
}

#[test]
fn docs_example_2_search_matches_the_manual() {
    let dir = TempDir::new("docs-ex2");
    let mut store = fixture_store();
    let added = run_cmd(&mut store, dir.path(), &["add", "--name", "Release checklist", "--text", "1. Bump version...", "--tags", "work,release", "--yes", "--json"]);
    let id: String = serde_json::from_str::<serde_json::Value>(added.stdout.trim()).unwrap()["id"].as_str().unwrap().to_string();
    let out = run_cmd(&mut store, dir.path(), &["search", "release", "--tag", "work", "--json"]);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let rows: Vec<serde_json::Value> = serde_json::from_str(out.stdout.trim()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], id);
    assert_eq!(rows[0]["name"], "Release checklist");
    assert_eq!(rows[0]["tags"], serde_json::json!(["work", "release"]));
}

#[test]
fn docs_example_3_fill_a_placeholder_leaves_the_stored_prompt_alone() {
    let dir = TempDir::new("docs-ex3");
    let mut store = fixture_store();
    let added = run_cmd(&mut store, dir.path(), &["add", "--name", "Release checklist", "--text", "Version: {?version}", "--tags", "work", "--yes", "--json"]);
    let id: String = serde_json::from_str::<serde_json::Value>(added.stdout.trim()).unwrap()["id"].as_str().unwrap().to_string();
    let got = run_cmd(&mut store, dir.path(), &["get", &id, "--json"]);
    assert_eq!(got.code, 0);
    let detail: serde_json::Value = serde_json::from_str(got.stdout.trim()).unwrap();
    assert_eq!(detail["text"], "Version: {?version}", "get --json returns the template with its placeholder, as the manual shows");
    let copied = run_cmd(&mut store, dir.path(), &["copy", &id]);
    assert_eq!(copied.code, 0, "stderr: {}", copied.stderr);
    let again = run_cmd(&mut store, dir.path(), &["get", &id, "--json"]);
    let detail2: serde_json::Value = serde_json::from_str(again.stdout.trim()).unwrap();
    assert_eq!(detail2["text"], "Version: {?version}", "copy leaves the stored text as it was");
}

#[test]
fn docs_example_4_backup_create_matches_the_manual() {
    let dir = TempDir::new("docs-ex4");
    let mut conn = db_conn_at(dir.path()).expect("open store");
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &[], &mut written).ok();
    let store = fixture_store();
    let out = cmd_backup_create(&store, dir.path(), Some(10), true);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let body: serde_json::Value = serde_json::from_str(out.stdout.trim()).expect("backup create --json must print JSON");
    assert!(body["name"].as_str().is_some_and(|n| !n.is_empty()), "backup create --json must print {{\"name\": \"...\"}} as documented");
    assert_eq!(body.as_object().unwrap().len(), 1, "backup create --json's object has exactly one field, name");
}

// Taking a flag out of the argument list must not leak a copy of the rest: the
// running app parses a command for every pipe and receiver request. No red
// exists for this as a behaviour (a counting allocator is flaky under parallel
// tests), so the test pins the shape: Args owns a Vec and the leak is gone.
#[test]
fn taking_a_flag_does_not_leak_the_remaining_arguments() {
    let source = include_str!("cli.rs");
    let needle = ["Box", "::", "leak"].concat();
    assert!(!source.contains(&needle), "cli.rs must not leak argument lists");
    let a = Args::new(&args(&["list", "--json", "--tag", "x"]));
    let _owned: &Vec<String> = &a.items;
    let mut a = Args::new(&args(&["--json", "--tag", "x", "rest"]));
    assert!(take_flag(&mut a, "--json"));
    assert_eq!(take_flag_value(&mut a, "--tag").unwrap().as_deref(), Some("x"));
    assert_eq!(a.items, vec!["rest".to_string()]);
}
// ---- a theme or language set from the command line repaints the open windows ----

#[test]
fn only_theme_and_language_settings_repaint_open_windows() {
    assert_eq!(setting_repaint("theme"), Some(SettingRepaint::Theme));
    assert_eq!(setting_repaint("language"), Some(SettingRepaint::Language));
    for other in ["autostart", "alwaysOnTop", "smartSort", "Theme", ""] {
        assert_eq!(setting_repaint(other), None, "{other} needs no repaint");
    }
}

#[test]
fn the_cli_theme_and_language_repaint_reuses_the_apps_own_push() {
    let callers = include_str!("cli_callers.rs");
    assert!(callers.contains("crate::theme::push_theme("), "theme goes through the app's own theme push");
    assert!(callers.contains("crate::trash::announce_language("), "language goes through the app's own announce");
    let trash = include_str!("trash.rs");
    let set_language = &trash[trash.find("pub(crate) fn set_language").unwrap()..];
    assert!(set_language.contains("announce_language(&app, resolved)"), "the settings dialog uses the same announce");
}

// ---- a flag name inside another flag's value, and the `--` end-of-flags marker ----

fn parsed_add(items: &[&str]) -> (String, String, Vec<String>) {
    match parse(&args(items)).unwrap_or_else(|e| panic!("expected {items:?} to parse: {e}")) {
        Parsed::Run(Cmd::Add { name, text, tags, .. }) => (name, text, tags),
        _ => panic!("expected an add command"),
    }
}

#[test]
fn a_flag_name_inside_another_flags_value_is_not_taken_as_a_flag() {
    let (name, text, _) = parsed_add(&["add", "--text", "--name", "--name", "X"]);
    assert_eq!((name.as_str(), text.as_str()), ("X", "--name"));
    let (name, text, tags) = parsed_add(&["add", "--tags", "--text", "--text", "T", "--name", "N"]);
    assert_eq!((name.as_str(), text.as_str(), tags.as_slice()), ("N", "T", &["--text".to_string()][..]));
    // A boolean flag spelled as a value stays a value.
    match parse(&args(&["list", "--tag", "--json"])).unwrap() {
        Parsed::Run(Cmd::List { tag, json, .. }) => assert_eq!((tag.as_deref(), json), (Some("--json"), false)),
        _ => panic!("expected list"),
    }
}

#[test]
fn a_bare_double_dash_ends_the_flags() {
    match parse(&args(&["search", "--json", "--", "--json"])).unwrap() {
        Parsed::Run(Cmd::Search { query, json, .. }) => assert_eq!((query.as_str(), json), ("--json", true)),
        _ => panic!("expected search"),
    }
    match parse(&args(&["search", "--", "--tag"])).unwrap() {
        Parsed::Run(Cmd::Search { query, tag, .. }) => assert_eq!((query.as_str(), tag), ("--tag", None)),
        _ => panic!("expected search"),
    }
    match parse(&args(&["settings", "set", "--yes", "k", "--", "--v"])).unwrap() {
        Parsed::Run(Cmd::SettingsSet { key, value, confirmed }) => assert_eq!((key.as_str(), value.as_str(), confirmed), ("k", "--v", true)),
        _ => panic!("expected settings set"),
    }
    // Without the marker a flag-shaped query is still refused, and a marker with nothing behind it
    // or with a stray extra argument keeps its meaning.
    parse_err(&["search", "--json"]);
    parse_err(&["search", "--"]);
    parse_err(&["search", "q", "--", "extra"]);
    assert!(parse(&args(&["search", "q", "--"])).is_ok());
}

// ---- an old placeholder spelling is upgraded on write ----

#[test]
fn add_and_edit_store_the_new_placeholder_spelling() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["add", "--name", "Old", "--text", "Hi {#{name}#} on {#{/date\\}#}", "--yes", "--json"]);
    assert_eq!(out.code, 0);
    let added = store.prompts.last().unwrap();
    assert_eq!(added.text, "Hi {?name} on {?@date}");
    let out = run_cmd(&mut store, &dir, &["edit", "p1", "--text", "Dear {#{who=you}#}", "--yes"]);
    assert_eq!(out.code, 0);
    let edited = store.prompts.iter().find(|p| p.id == "p1").unwrap();
    assert_eq!(edited.text, "Dear {?who=you}");
}

#[test]
fn copy_refuses_a_confidential_prompt_like_get() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    store.prompts[0].secret = true;
    store.prompts[0].text = "CIPHERTEXT".to_string();
    let id = store.prompts[0].id.clone();
    let out = run_cmd(&mut store, &dir, &["copy", &id]);
    assert_eq!(out.code, 4);
    assert_eq!(run_cmd(&mut store, &dir, &["get", &id]).code, 4);
}

#[test]
fn edit_refuses_new_text_for_a_confidential_prompt() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    store.prompts[0].secret = true;
    store.prompts[0].text = "CIPHERTEXT".to_string();
    let id = store.prompts[0].id.clone();
    let out = run_cmd(&mut store, &dir, &["edit", &id, "--text", "plain", "--yes"]);
    assert_eq!(out.code, 4);
    assert_eq!(store.prompts[0].text, "CIPHERTEXT");
    let out = run_cmd(&mut store, &dir, &["edit", &id, "--name", "Renamed", "--yes"]);
    assert_eq!(out.code, 0);
    assert_eq!(store.prompts[0].name, "Renamed");
}

#[test]
fn edit_refuses_new_notes_for_a_confidential_prompt_and_search_skips_its_sealed_notes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    store.prompts[0].secret = true;
    store.prompts[0].notes = "zzsealednotezz".to_string();
    let id = store.prompts[0].id.clone();
    let out = run_cmd(&mut store, &dir, &["edit", &id, "--notes", "plain note", "--yes"]);
    assert_eq!(out.code, 4, "a note typed here would sit on disk unsealed");
    assert_eq!(store.prompts[0].notes, "zzsealednotezz");
    let by_notes = run_cmd(&mut store, &dir, &["search", "sealednote"]);
    assert!(by_notes.stdout.is_empty(), "the stored notes of a confidential prompt are not searchable");
}

#[test]
fn autostart_and_always_on_top_are_routed_to_the_app_handlers() {
    let set = |key: &str, value: &str, confirmed: bool| Cmd::SettingsSet { key: key.to_string(), value: value.to_string(), confirmed };
    assert_eq!(os_backed_toggle(&set("autostart", "false", true)), Some(("autostart", Ok(false))));
    assert_eq!(os_backed_toggle(&set("alwaysOnTop", "true", true)), Some(("alwaysOnTop", Ok(true))));
    assert_eq!(os_backed_toggle(&set("autostart", "maybe", true)), Some(("autostart", Err(()))));
    // A dry run (no --yes) and every other key take the ordinary path.
    assert_eq!(os_backed_toggle(&set("autostart", "false", false)), None);
    assert_eq!(os_backed_toggle(&set("theme", "dark", true)), None);
}

#[test]
fn settings_set_keeps_the_kind_a_key_already_has() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    store.settings.ui_texts.insert("myText".to_string(), "hello".to_string());
    store.settings.ui_values.insert("myNumber".to_string(), 3.0);
    store.settings.ui_flags.insert("myFlag".to_string(), true);
    // A number-looking or switch-looking value stays text for a text key.
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "myText", "2024", "--yes"]).code, 0);
    assert_eq!(store.settings.ui_texts.get("myText").map(String::as_str), Some("2024"));
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "myText", "true", "--yes"]).code, 0);
    assert_eq!(store.settings.ui_texts.get("myText").map(String::as_str), Some("true"));
    assert!(!store.settings.ui_flags.contains_key("myText") && !store.settings.ui_values.contains_key("myText"));
    // A mismatch is refused and leaves every map alone.
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "myNumber", "true", "--yes"]).code, 4);
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "myFlag", "5", "--yes"]).code, 4);
    assert_eq!(ui_value_stored(&store.settings, "myNumber"), Some(3.0));
    assert_eq!(store.settings.ui_flags.get("myFlag"), Some(&true));
    assert!(!store.settings.ui_flags.contains_key("myNumber") && !store.settings.ui_values.contains_key("myFlag"));
    // The matching kinds still work.
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "myNumber", "4", "--yes"]).code, 0);
    assert_eq!(ui_value_stored(&store.settings, "myNumber"), Some(4.0));
}

// The scope list the help prints, the one the parse error prints and the one valid_scope
// accepts must be the same three words.
#[test]
fn the_backup_restore_scope_texts_match_what_the_parser_accepts() {
    let listed = |text: &str| -> Vec<String> {
        let from = text.find("--scope ").expect("help names the scope flag") + "--scope ".len();
        let to = from + text[from..].find(']').expect("scope list is closed");
        text[from..to].trim_start_matches('[').split('|').map(str::to_string).collect()
    };
    for help in [command_help("backup", None), command_help("backup", Some("restore"))] {
        let scopes = listed(&help);
        assert_eq!(scopes.len(), 3, "{help}");
        for s in &scopes {
            assert!(valid_scope(s).is_ok(), "help lists {s:?}, which the parser refuses");
        }
    }
    let err = parse(&args(&["backup", "restore", "20260101-120000", "--scope", "prompts", "--yes"])).err().expect("prompts is not a scope");
    let advised = err.split("must be ").nth(1).and_then(|r| r.lines().next()).unwrap_or("");
    for word in advised.split([',', ' ']).filter(|w| !w.is_empty() && *w != "or") {
        assert!(valid_scope(word).is_ok(), "the error advises {word:?}, which the parser refuses");
    }
    assert!(parse(&args(&["backup", "restore", "20260101-120000", "--scope", "data", "--yes"])).is_ok());
}

// ---- the pipe name is per account ----

#[test]
fn the_pipe_name_carries_the_account_sid() {
    let a = pipe_name_for(Some("S-1-5-21-1-2-3-1001"));
    let b = pipe_name_for(Some("S-1-5-21-1-2-3-1002"));
    assert_ne!(a, b, "two accounts never share a pipe name");
    assert!(a.starts_with(r"\\.\pipe\") && a.contains("S-1-5-21-1-2-3-1001") && a.ends_with("-cli"));
    assert_ne!(pipe_name_for(None), a);
    // Client and server both read the one derivation, and it is stable within a process.
    assert_eq!(pipe_name(), pipe_name());
    let sid = current_user_sid_string().expect("the test account has a SID");
    assert!(sid.starts_with("S-1-5-"), "{sid}");
    assert_eq!(pipe_name(), pipe_name_for(Some(&sid)));
}

#[test]
fn a_binary_sid_is_written_in_its_textual_form() {
    // S-1-5-21-1-2-3-1001: authority 5, five sub-authorities.
    let mut sid = vec![1u8, 5, 0, 0, 0, 0, 0, 5];
    for sub in [21u32, 1, 2, 3, 1001] {
        sid.extend_from_slice(&sub.to_le_bytes());
    }
    assert_eq!(sid_to_string(&sid).as_deref(), Some("S-1-5-21-1-2-3-1001"));
    assert_eq!(sid_to_string(&sid[..sid.len() - 1]), None, "a truncated SID is refused");
    assert_eq!(sid_to_string(&[]), None);
    let mut bad = sid.clone();
    bad[0] = 2;
    assert_eq!(sid_to_string(&bad), None, "an unknown revision is refused");
}

#[test]
fn a_write_refusal_names_the_unreadable_part() {
    assert!(locked_write_message(true).contains("failed to decrypt"));
    assert!(locked_write_message(false).contains("settings"));
    assert!(!locked_write_message(false).contains("decrypt"));
}

// ---- `screenshot` ----

#[test]
fn screenshot_is_a_command_without_arguments() {
    assert!(looks_like_cli(&args(&["screenshot"])));
    assert!(matches!(parse(&args(&["screenshot"])), Ok(Parsed::Run(Cmd::Screenshot))));
    parse_err(&["screenshot", "now"]);
    parse_err(&["screenshot", "--json"]);
}

#[test]
fn screenshot_help_names_the_command() {
    match parse(&args(&["screenshot", "--help"])) {
        Ok(Parsed::Help(text)) => {
            assert!(text.starts_with("prompt-saver screenshot"), "{text}");
            assert!(text.contains("region"), "{text}");
        }
        _ => panic!("screenshot --help must print its help"),
    }
}

#[test]
fn describe_lists_screenshot_as_a_command_that_changes_nothing() {
    let parsed: serde_json::Value = serde_json::from_str(&describe_json()).unwrap();
    let entry = parsed["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "screenshot")
        .expect("describe must list screenshot");
    assert_eq!(entry["mutating"], false);
    assert!(!entry["description"].as_str().unwrap().is_empty());
    assert!(!top_level_help().is_empty() && top_level_help().contains("screenshot"));
}

#[test]
fn a_screenshot_launch_with_no_instance_starts_the_app_instead_of_running_alone() {
    assert!(starts_app_for(&args(&["screenshot"])));
    for argv in [&["version"][..], &["list"], &["screenshot", "--help"], &["screenshot", "x"], &["lsit"], &[]] {
        assert!(!starts_app_for(&args(argv)), "{argv:?} must not start the app for a capture");
    }
}

#[test]
fn a_failed_capture_start_is_one_stderr_line_and_a_non_zero_exit() {
    assert_eq!(screenshot_answer(Ok(())), (0, String::new(), String::new()));
    let (code, stdout, stderr) = screenshot_answer(Err("could not freeze the screen".to_string()));
    assert_eq!(code, 3);
    assert!(stdout.is_empty());
    assert_eq!(stderr.lines().count(), 1);
    assert!(stderr.ends_with('\n'));
}

// ---- `edit-image <path>` ----

fn edit_image_scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ps-edit-image-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn edit_image_takes_exactly_one_path() {
    assert!(looks_like_cli(&args(&["edit-image", "a.png"])));
    match parse(&args(&["edit-image", "a.png"])) {
        Ok(Parsed::Run(Cmd::EditImage { path })) => assert_eq!(path, "a.png"),
        _ => panic!("edit-image <path> must parse"),
    }
    parse_err(&["edit-image"]);
    parse_err(&["edit-image", "a.png", "b.png"]);
    parse_err(&["edit-image", "a.png", "--json"]);
}

#[test]
fn edit_image_help_names_the_command_and_the_cold_start() {
    match parse(&args(&["edit-image", "--help"])) {
        Ok(Parsed::Help(text)) => {
            assert!(text.starts_with("prompt-saver edit-image <path>"), "{text}");
            assert!(text.contains("screenshot editor"), "{text}");
            assert!(text.contains("becomes the app and keeps running"), "{text}");
        }
        _ => panic!("edit-image --help must print its help"),
    }
}

#[test]
fn describe_lists_edit_image_as_a_command_that_changes_nothing() {
    let parsed: serde_json::Value = serde_json::from_str(&describe_json()).unwrap();
    let entry = parsed["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "edit-image")
        .expect("describe must list edit-image");
    assert_eq!(entry["mutating"], false);
    assert!(entry["usage"].as_str().unwrap().contains("<path>"));
    assert!(top_level_help().contains("edit-image"));
    assert!(describe_json().contains("edit-image"));
}

#[test]
fn a_missing_image_is_exit_2_with_one_stderr_line() {
    let dir = edit_image_scratch("missing");
    let (code, line) = check_image_arg(&dir, "nope.png").unwrap_err();
    assert_eq!(code, 2);
    assert!(line.contains("nope.png"), "{line}");
    assert!(!line.trim_end().contains('\n'), "{line}");
    // A folder is no image either, even with an image extension.
    std::fs::create_dir_all(dir.join("folder.png")).unwrap();
    assert_eq!(check_image_arg(&dir, "folder.png").unwrap_err().0, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_image_with_another_extension_is_refused_before_any_window() {
    let dir = edit_image_scratch("ext");
    std::fs::write(dir.join("notes.txt"), b"x").unwrap();
    std::fs::write(dir.join("noext"), b"x").unwrap();
    for name in ["notes.txt", "noext"] {
        let (code, line) = check_image_arg(&dir, name).unwrap_err();
        assert_eq!(code, 1, "{name}");
        assert!(line.contains("png"), "{line}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_supported_extension_resolves_against_the_callers_directory() {
    let dir = edit_image_scratch("ok");
    for ext in ["png", "jpg", "jpeg", "bmp", "webp", "gif", "PNG", "Jpeg"] {
        let name = format!("pic.{ext}");
        std::fs::write(dir.join(&name), b"x").unwrap();
        assert_eq!(check_image_arg(&dir, &name).unwrap(), dir.join(&name), "{ext}");
    }
    let abs = dir.join("pic.png");
    assert_eq!(check_image_arg(Path::new("Z:\\elsewhere"), &abs.to_string_lossy()).unwrap(), abs);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_network_path_is_refused_without_touching_the_host() {
    let (code, _) = check_image_arg(Path::new("C:\\"), "\\\\host.invalid\\share\\a.png").unwrap_err();
    assert_eq!(code, 4);
}

#[test]
fn an_edit_image_launch_with_no_instance_starts_the_app_instead_of_running_alone() {
    assert!(starts_app_for(&args(&["edit-image", "a.png"])));
    assert!(!starts_app_for(&args(&["edit-image"])));
    assert!(!starts_app_for(&args(&["edit-image", "--help"])));
    assert!(matches!(
        exec(&mut fixture_store(), Path::new("."), &Cmd::EditImage { path: "a.png".into() }, Path::new(".")).code,
        3
    ));
}

#[test]
fn the_pending_image_is_taken_once() {
    set_pending_edit_image("C:\\a.png".to_string());
    assert_eq!(take_pending_edit_image_path().as_deref(), Some("C:\\a.png"));
    assert_eq!(take_pending_edit_image_path(), None);
}

#[test]
fn a_client_that_never_writes_does_not_hold_the_request_read() {
    let rt = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build().unwrap();
    rt.block_on(async {
        let (_silent, mut server_side) = tokio::io::duplex(64);
        let got = read_request_frame(&mut server_side, std::time::Duration::from_millis(50)).await;
        assert!(got.is_none());
        let (mut client, mut server_side) = tokio::io::duplex(64);
        write_frame(&mut client, b"{}").await.unwrap();
        assert_eq!(read_request_frame(&mut server_side, std::time::Duration::from_millis(500)).await.as_deref(), Some(&b"{}"[..]));
    });
}

#[test]
fn a_non_unicode_argument_does_not_panic_the_tray_check() {
    use std::os::windows::ffi::OsStringExt;
    let odd = std::ffi::OsString::from_wide(&[0x66, 0xD800, 0x67]);
    assert!(!has_minimized_flag([odd.clone()]));
    assert!(has_minimized_flag([odd, std::ffi::OsString::from("--minimized")]));
    assert!(!has_minimized_flag(Vec::<std::ffi::OsString>::new()));
}

// The show-ping is only trusted from a pipe server that is a live process of this user.
#[test]
fn the_second_launch_ping_checks_the_pipe_owner_before_trusting_an_answer() {
    let src = include_str!("cli.rs").replace("\r\n", "\n");
    let body = &src[src.find("async fn resolve_second_launch_async").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let trust = body.find("forward_target_trusted(server_pid)").expect("the owner is checked");
    assert!(trust < body.find("write_frame(&mut client").unwrap(), "before the ping is sent");
    assert!(trust < body.find("show_ping_proves_life").unwrap(), "before the answer counts");
}

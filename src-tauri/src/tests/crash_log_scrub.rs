use super::*;
use super::diff_writes_common::*;

// A cargo test run must never touch the real error.log: dozens of call
// sites fire during entirely unrelated tests, not just the ones that test
// logging directly, so this has to hold for the redirect mechanism itself.
#[test]
fn append_crash_log_never_writes_the_real_appdata_file() {
    let real_path = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(DATA_FOLDER)
        .join("error.log");
    let before = fs::metadata(&real_path).ok().map(|m| (m.len(), m.modified().ok()));

    assert_ne!(crash_log_path(), real_path, "a test build must redirect away from the real file");
    const MARKER: &str = "PROBE-crash-log-redirect-never-writes-the-real-appdata-file";
    append_crash_log(MARKER);

    let after = fs::metadata(&real_path).ok().map(|m| (m.len(), m.modified().ok()));
    assert_eq!(before, after, "the real error.log must be untouched by a test run");

    let redirected = fs::read_to_string(crash_log_path()).unwrap_or_default();
    assert!(redirected.contains(MARKER), "the message must land in the redirected file instead");
}

// Every writer the unit tests reach (the error log, the data folder fallbacks)
// must resolve into a per-run location, never into the owner's real roaming
// folder, and writing through them must leave the real error.log untouched.
#[test]
fn test_runs_never_resolve_into_the_real_data_folder() {
    let real_dir = PathBuf::from(test_env::real_appdata().expect("APPDATA is set on Windows")).join(DATA_FOLDER);
    let real_log = real_dir.join("error.log");
    let stamp = |p: &Path| fs::metadata(p).ok().map(|m| (m.len(), m.modified().ok()));
    let before = stamp(&real_log);
    assert_ne!(std::env::var_os("APPDATA"), test_env::real_appdata(), "the test process must run with a sandboxed APPDATA");

    for (what, path) in [
        ("crash_log_path", crash_log_path()),
        ("default_data_dir_headless", default_data_dir_headless()),
        ("data_dir_headless", data_dir_headless()),
    ] {
        assert!(!path.starts_with(&real_dir), "{what} resolved into the real data folder: {}", path.display());
    }

    // The writers: a plain log line, the startup scrub, and the call sites that
    // fire inside unrelated tests (sealing without DPAPI, a failed conversion).
    append_crash_log("PROBE-guard-plain-line");
    scrub_user_paths_from_crash_log();
    append_crash_log("DPAPI encryption unavailable - probe line from the guard test");
    append_crash_log("recording convert failed (webm): probe line from the guard test");

    assert_eq!(before, stamp(&real_log), "the real error.log must be untouched by the unit tests");
    let redirected = fs::read_to_string(crash_log_path()).unwrap_or_default();
    assert!(redirected.contains("PROBE-guard-plain-line"), "the lines must land in the per-run file");
}

// Tests write fixed-name scratch files straight into the temp folder; two runs
// at once (two checkouts) or a file an earlier run left behind must never meet
// there, so each test process gets a temp folder named after its own pid.
#[test]
fn test_runs_use_a_temp_folder_of_their_own() {
    let temp = std::env::temp_dir();
    let own = format!("ps-testenv-{}", std::process::id());
    assert!(
        temp.components().any(|c| c.as_os_str().to_string_lossy() == own),
        "the temp folder must sit inside this process's sandbox, got {}",
        temp.display()
    );
    assert!(temp.is_dir(), "the sandbox temp folder must exist");
}

// A copy of this test binary started as a child (the instance-registry test does that) inherits
// the sandbox variables. It must leave the parent's sandbox alone: wiping it at start, or
// removing it at exit, deleted every scratch file the other tests had in the temp folder.
#[test]
fn a_child_copy_of_the_test_binary_leaves_the_sandbox_alone() {
    let marker = std::env::temp_dir().join(format!("ps-child-sandbox-marker-{}", std::process::id()));
    fs::write(&marker, b"x").unwrap();
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
    cmd.args(["--list", "--quiet"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let status = cmd.status().unwrap();
    assert!(status.success());
    assert!(marker.is_file(), "the child's start or exit must not touch the parent's temp folder");
    let _ = fs::remove_file(&marker);
}

// A data folder outside the profile (a custom location the user picked, or any
// other drive-rooted path this run never resolved to a known folder) is never
// a folder the named placeholders recognise: the structural catch-all must
// still keep it out of the log, down to just the file name.
#[test]
fn append_crash_log_scrubs_a_path_outside_any_known_folder() {
    const MARKER: &str = "PROBE-crash-log-scrub-outside-profile";
    append_crash_log(&format!(r"{MARKER}: could not read D:\Privat\Kunde\x.png"));

    // Checked as a whole-file substring rather than a reconstructed "line":
    // dozens of other tests append to this same shared redirected file at the
    // same time, so only a contiguous match proves anything here.
    let redirected = fs::read_to_string(crash_log_path()).unwrap_or_default();
    assert!(!redirected.contains(r"D:\Privat\Kunde"), "an unrecognised drive path must never reach the log");
    assert!(
        redirected.contains(&format!("{MARKER}: could not read x.png")),
        "the file name itself may stay, only the folder must go: {redirected}"
    );
}

// The configured sync folder is exactly the kind of user-data folder this
// point exists for: a full path most users will not pick from inside their
// profile. It must come out replaced by its own readable placeholder, not
// merely shortened.
#[test]
fn append_crash_log_scrubs_the_configured_sync_folder() {
    const MARKER: &str = "PROBE-crash-log-scrub-sync-folder";
    let sync_dir = PathBuf::from(r"E:\CloudSync\PromptFolders");
    let prior = LAST_KNOWN_SYNC_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone();
    *LAST_KNOWN_SYNC_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(sync_dir.clone());

    append_crash_log(&format!("{MARKER}: the sync folder could not be created: {}", sync_dir.display()));

    *LAST_KNOWN_SYNC_DIR.lock().unwrap_or_else(|e| e.into_inner()) = prior;

    let redirected = fs::read_to_string(crash_log_path()).unwrap_or_default();
    assert!(
        !redirected.to_ascii_lowercase().contains("cloudsync"),
        "the sync folder path must never reach the log"
    );
    assert!(
        redirected.contains(&format!("{MARKER}: the sync folder could not be created: <sync>")),
        "the named sync placeholder must take its place: {redirected}"
    );
}

// A message that never carried a path must reach the log exactly as written --
// scrubbing must never mangle ordinary text.
#[test]
fn append_crash_log_leaves_a_message_without_any_path_unchanged() {
    const MARKER: &str = "PROBE-crash-log-scrub-no-path";
    let msg = format!("{MARKER}: persist failed, no path involved at all");
    append_crash_log(&msg);

    let redirected = fs::read_to_string(crash_log_path()).unwrap_or_default();
    assert!(redirected.contains(&msg), "a path-free message must reach the log exactly as written: {redirected}");
}

// A folder name with a space in it used to survive scrubbing: splitting on
// spaces before deciding what looks like a path left every space-separated
// piece past the first one (here "Folder\x.mp4") sitting in the log in the
// clear. The whole path, spaces and all, must come out as just the file name.
#[test]
fn shorten_stray_paths_removes_a_folder_name_that_contains_a_space() {
    let out = shorten_stray_paths(r"path=D:\Private Folder\x.mp4");
    assert_eq!(out, "path=x.mp4");
    assert!(!out.contains("Private"), "no fragment of the folder name may remain: {out}");
    assert!(!out.contains("Folder"), "no fragment of the folder name may remain: {out}");
}

// The same path, quoted, must shorten to just the file name inside the
// quotes rather than treating the quote character as part of the path or
// leaving the quotes describing something that is no longer there.
#[test]
fn shorten_stray_paths_removes_a_quoted_path_with_spaces() {
    let out = shorten_stray_paths(r#"could not open "D:\Private Folder\x.mp4" for writing"#);
    assert_eq!(out, r#"could not open "x.mp4" for writing"#);
}

#[test]
fn append_crash_log_scrubs_a_folder_name_with_a_space_in_it() {
    const MARKER: &str = "PROBE-crash-log-scrub-space-in-folder";
    append_crash_log(&format!(r"{MARKER}: path=D:\Private Folder\x.mp4"));

    let redirected = fs::read_to_string(crash_log_path()).unwrap_or_default();
    assert!(!redirected.contains("Private Folder"), "a spaced folder name must never reach the log: {redirected}");
    assert!(
        redirected.contains(&format!("{MARKER}: path=x.mp4")),
        "the file name itself may stay, only the folder must go: {redirected}"
    );
}

#[test]
fn record_error_log_keeps_the_cap_and_drops_the_oldest() {
    let _guard = ERROR_LOG_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    ERROR_LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();
    for i in 0..7 {
        record_error_log(&format!("message {i}"), "test", None, 5);
    }
    let log = ERROR_LOG.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(log.len(), 5, "the buffer must never grow past the configured cap");
    assert_eq!(log.first().unwrap().text, "message 6", "the newest entry must be first");
    assert_eq!(log.last().unwrap().text, "message 2", "the oldest entries beyond the cap must have been dropped");
}

#[test]
fn sanitize_error_log_origin_keeps_the_known_set_and_falls_back_to_other() {
    assert_eq!(sanitize_error_log_origin("settings"), "settings");
    assert_eq!(sanitize_error_log_origin("main"), "main");
    assert_eq!(sanitize_error_log_origin("remoteApi"), "other", "the parked receiver has no origin of its own");
    assert_eq!(sanitize_error_log_origin("urlScheme"), "other");
    assert_eq!(sanitize_error_log_origin("video"), "video", "the video editor reports under its own name");
    assert_eq!(sanitize_error_log_origin("snip"), "snip", "the screenshot overlay reports under its own name");
    // Ids whose dialogs left the markup are no longer allow-listed.
    for gone in ["clip-modal", "hotkeys-modal", "journal", "licenses-modal", "vars-modal", "ve-confirm", "whats-new-modal"] {
        assert_eq!(sanitize_error_log_origin(gone), "other", "{gone}");
    }
    assert_eq!(sanitize_error_log_origin("some prompt text smuggled in as an origin"), "other");
    assert_eq!(sanitize_error_log_origin(""), "other");
}

#[test]
fn every_overlay_id_in_the_main_window_is_an_allowed_error_origin() {
    let html = include_str!("../../../ui/index.html");
    let mut missing = Vec::new();
    for line in html.lines() {
        let line = line.trim_start();
        if !line.starts_with("<div id=\"") || !line.contains("class=\"overlay") {
            continue;
        }
        let id = line["<div id=\"".len()..].split('"').next().unwrap();
        if sanitize_error_log_origin(id) != id {
            missing.push(id.to_string());
        }
    }
    assert!(missing.is_empty(), "overlay ids missing from the error origin list: {missing:?}");
}

#[test]
fn forgetting_the_measurements_empties_both_caches() {
    *STORAGE_CACHE.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(StorageBreakdown { items: Vec::new(), total_bytes: 1, measured_at: 1 });
    *RETENTION_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(RetentionOverview { items: Vec::new(), measured_at: 1 });
    forget_measurements();
    assert!(STORAGE_CACHE.lock().unwrap_or_else(|e| e.into_inner()).is_none());
    assert!(RETENTION_CACHE.lock().unwrap_or_else(|e| e.into_inner()).is_none());
}

#[test]
fn the_stats_caches_survive_a_poisoned_lock() {
    let src = include_str!("../stats.rs");
    for name in ["STORAGE_CACHE", "RETENTION_CACHE"] {
        let bare = format!("{name}.lock().unwrap()");
        assert!(!src.contains(&bare), "{name} must recover a poisoned lock with into_inner");
    }
}

#[test]
fn record_error_log_sanitizes_an_origin_outside_the_known_set() {
    let _guard = ERROR_LOG_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    ERROR_LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();
    record_error_log("message", "not-a-real-modal-id", None, 5);
    let log = ERROR_LOG.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(log.first().unwrap().origin, "other", "an origin outside the fixed set must never reach the stored entry as-is");
}

#[test]
fn scrub_error_log_text_shortens_a_path_to_its_file_name() {
    let msg = r"could not open D:\Projects\ClientData\secret-notes.txt";
    let clean = scrub_error_log_text(msg);
    assert!(clean.contains("secret-notes.txt"), "the file name must survive the scrub: {clean}");
    assert!(!clean.contains(r"D:\Projects\ClientData"), "the folder part of the path must not survive: {clean}");
}

#[test]
fn scrub_error_log_text_never_writes_a_long_text_whole() {
    // Stands in for prompt content that ended up interpolated into a
    // message: no call site does this today, but the scrub must hold even
    // if one someday does.
    let long_text = "a".repeat(400);
    let clean = scrub_error_log_text(&long_text);
    assert!(clean.len() < long_text.len(), "a long text must be collapsed, never written out whole: {clean}");
    assert!(!clean.contains(&long_text), "the original long text must never appear verbatim in the log");
}

// A known folder reaches the scrubber without its closing separator, so the placeholder
// leaves the separator in place instead of gluing itself to the next name.
#[test]
fn a_known_folder_loses_its_trailing_separator_before_scrubbing() {
    assert_eq!(without_trailing_separator(PathBuf::from("C:\\Users\\Public\\example\\Temp\\")), PathBuf::from("C:\\Users\\Public\\example\\Temp"));
    assert_eq!(without_trailing_separator(PathBuf::from("C:/a/b/")), PathBuf::from("C:/a/b"));
    assert_eq!(without_trailing_separator(PathBuf::from("C:\\")), PathBuf::from("C:\\"), "a drive root keeps its separator");
    assert_eq!(without_trailing_separator(PathBuf::from("C:\\a")), PathBuf::from("C:\\a"));
    for (dir, _) in known_path_placeholders() {
        let s = dir.to_string_lossy().into_owned();
        assert!(s.len() < 3 || !s.ends_with(['\\', '/']), "{s}");
    }
    let dirs = [(without_trailing_separator(PathBuf::from("C:\\Users\\Public\\example\\Temp\\")), "<temp>")];
    assert_eq!(replace_known_dirs("open C:\\Users\\Public\\example\\Temp\\name.txt", &dirs), "open <temp>\\name.txt");
}

#[test]
fn a_panic_log_line_never_quotes_the_data_the_panic_choked_on() {
    let secret = "my confidential prompt text";
    let msg = format!("byte index 3 is not a char boundary; it is inside 'é' (bytes 2..4) of `{secret}`");
    let line = panic_log_line(Some(("src/x.rs", 12, 5)), &msg);
    assert!(!line.contains("confidential") && !line.contains(secret), "{line}");
    assert!(line.contains("x.rs:12:5"), "the location must stay: {line}");
    let unwrap = format!("called `Result::unwrap()` on an `Err` value: \"{secret}\"");
    assert!(!panic_log_line(None, &unwrap).contains("confidential"));
    assert!(panic_log_line(None, &"a".repeat(500)).len() < 120);
}

// JSON-serialised ffmpeg stderr carries `\n` escapes as two characters. An unquoted
// path span used to run across them to the last backslash, gluing the cut text together.
#[test]
fn shorten_stray_paths_stops_at_an_escaped_line_break_in_json_text() {
    let out = shorten_stray_paths(r#"{"raw":"C:\Clips\x\a.mp4: No such file\nError opening input files"}"#);
    assert!(out.contains("a.mp4: No such file"), "{out}");
    assert!(out.contains(r"\nError opening input files"), "{out}");
    assert!(!out.contains("Clips"), "{out}");
}

#[test]
fn shorten_stray_paths_stops_at_a_line_joiner() {
    let out = shorten_stray_paths(r"convert failed: C:\Clips\x\a.mp4: No such file | Error opening input files");
    assert_eq!(out, "convert failed: a.mp4: No such file | Error opening input files");
}

// What follows the line break escape is scanned too: a second path there is still shortened.
#[test]
fn shorten_stray_paths_still_scrubs_a_path_after_an_escaped_line_break() {
    let out = shorten_stray_paths(r#"{"raw":"C:\Clips\x\a.mp4: No such file\nError opening 'D:\Private Folder\b.mp4'"}"#);
    assert!(out.contains("a.mp4: No such file") && out.contains("b.mp4"), "{out}");
    assert!(!out.contains("Clips")&& !out.contains("Private"), "{out}");
}

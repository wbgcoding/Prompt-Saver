use super::*;

// A log grown past the cap must keep its newest lines and lose only the
// oldest: deleting the whole file (the old behaviour) would throw away the
// real failure a user just hit along with everything before it. Runs against
// its own private file, never the shared redirected crash log, so nothing
// else appending concurrently can move this test's goalposts.
#[test]
fn rotate_log_file_keeps_the_newest_lines_and_drops_only_the_oldest() {
    let path = std::env::temp_dir().join(format!("ps-crashlog-rotate-test-{}", std::process::id()));
    let lines: Vec<String> = (0..50).map(|i| format!("line {i:03} of the log before rotation")).collect();
    let body = lines.iter().map(|l| format!("{l}\n")).collect::<String>();
    fs::write(&path, &body).unwrap();
    let full_len = body.len();

    // Cap well under the full size but well over one line, so several of the
    // oldest lines must go and several of the newest must survive intact.
    let cap = full_len / 3;
    rotate_log_file(&path, cap);

    let kept = fs::read_to_string(&path).unwrap();
    assert!(kept.len() <= cap, "the kept tail must not exceed the cap: {} > {cap}", kept.len());
    assert!(!kept.is_empty(), "some of the log must survive a rotation");
    assert!(
        kept.starts_with("line "),
        "the tail must start on a whole line, not a fragment of one that was cut: {kept:?}"
    );
    assert!(
        lines.last().map(|l| kept.contains(l.as_str())).unwrap_or(false),
        "the newest line must survive the rotation"
    );
    assert!(
        !lines.first().map(|l| kept.contains(l.as_str())).unwrap_or(false),
        "the oldest line must be the one that gets dropped"
    );

    let _ = fs::remove_file(&path);
}

// A file already under the cap must be left completely alone: rotation is
// only for a log that actually outgrew its budget.
#[test]
fn rotate_log_file_leaves_a_file_under_the_cap_untouched() {
    let path = std::env::temp_dir().join(format!("ps-crashlog-rotate-small-test-{}", std::process::id()));
    fs::write(&path, "short log, well under any reasonable cap\n").unwrap();
    let before = fs::read_to_string(&path).unwrap();

    rotate_log_file(&path, 256 * 1024);

    let after = fs::read_to_string(&path).unwrap();
    assert_eq!(before, after, "a file under the cap must not be rewritten at all");
    let _ = fs::remove_file(&path);
}

// One line longer than the cap has no line break in its tail: the tail is kept as is rather
// than the whole log being emptied.
#[test]
fn rotate_log_file_keeps_the_tail_of_a_single_overlong_line() {
    let path = std::env::temp_dir().join(format!("ps-crashlog-rotate-oneline-test-{}", std::process::id()));
    fs::write(&path, "x".repeat(100) + "END").unwrap();
    rotate_log_file(&path, 10);
    let after = fs::read_to_string(&path).unwrap();
    assert_eq!(after, "xxxxxxxEND");
    let _ = fs::remove_file(&path);
}

// A line appended while a rotation is under way must never be lost. Proven
// with a real second thread rather than a mocked lock: this thread holds the
// crash log's own lock first (standing in for a truncation already in
// progress), a channel confirms the appending thread has started only once
// it is actually about to block on that same lock, and only then does this
// thread finish the truncation and let go: so the append is genuinely
// serialised after it, never racing it.
#[test]
fn a_concurrent_append_during_truncation_is_never_lost() {
    let path = std::env::temp_dir().join(format!("ps-crashlog-lock-test-{}", std::process::id()));
    let lock_path = path.with_extension("log.lock");
    let _ = fs::remove_file(&lock_path);
    let lines: Vec<String> = (0..50).map(|i| format!("line {i:03} of the log before rotation")).collect();
    let body = lines.iter().map(|l| format!("{l}\n")).collect::<String>();
    fs::write(&path, &body).unwrap();
    let cap = body.len() / 3;

    let held = CrashLogLock::acquire(&path);
    assert!(held.held, "the test itself must hold the real lock to stand in for a truncation in progress");

    let (started_tx, started_rx) = std::sync::mpsc::channel::<()>();
    let path2 = path.clone();
    let appender = std::thread::spawn(move || {
        started_tx.send(()).unwrap();
        append_line_locked(&path2, usize::MAX, "line NEW appended during truncation");
    });
    started_rx.recv().unwrap();
    // Give the appending thread a moment to reach the lock and start
    // waiting on it before this thread finishes the "truncation" and lets go.
    std::thread::sleep(Duration::from_millis(100));
    rotate_log_file_locked(&path, cap);
    drop(held);
    appender.join().unwrap();

    let kept = fs::read_to_string(&path).unwrap();
    assert!(
        kept.contains("line NEW appended during truncation"),
        "an append that happened during a truncation must still be in the file: {kept:?}"
    );
    assert!(
        !lines.first().map(|l| kept.contains(l.as_str())).unwrap_or(false),
        "the truncation itself must still have taken effect: {kept:?}"
    );

    let _ = fs::remove_file(&path);
    let _ = fs::remove_file(&lock_path);
}

// The side file rotation writes the kept remainder to before renaming it into
// place must never survive the rotation, win or lose.
#[test]
fn rotate_log_file_leaves_no_side_file_behind() {
    let path = std::env::temp_dir().join(format!("ps-crashlog-rotate-sidefile-test-{}", std::process::id()));
    let side_prefix = format!("{}.tmp-", path.file_name().unwrap().to_string_lossy());
    let body: String = (0..50).map(|i| format!("line {i:03} of the log before rotation\n")).collect();
    fs::write(&path, &body).unwrap();

    rotate_log_file(&path, body.len() / 3);

    // The side file is named `<file>.tmp-<id>`; the file name carries this process id, so no
    // other test can own a match.
    let left: Vec<_> = fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(&side_prefix))
        .collect();
    assert!(left.is_empty(), "the side file used during rotation must not be left behind: {left:?}");
    let _ = fs::remove_file(&path);
}

// A line carrying a Windows user-profile path: exactly what an unremapped
// panic location from a dependency crate bakes in: keeps its other content;
// only the path on it is replaced, the line as a whole is never deleted.
#[test]
fn strip_user_path_lines_replaces_the_path_but_keeps_the_line() {
    let path = std::env::temp_dir().join(format!("ps-crashlog-scrub-test-{}", std::process::id()));
    let contents = "\
[t=1 v1.0] a clean line with no path in it at all\n\
[t=2 v1.0] panicked at C:\\Users\\Public\\example\\.cargo\\registry\\src\\index.crates.io\\somecrate-1.2.3\\src\\lib.rs:42\n\
[t=3 v1.0] another clean line, describing an ordinary failure\n";
    fs::write(&path, contents).unwrap();

    strip_user_path_lines(&path);

    let cleaned = fs::read_to_string(&path).unwrap();
    assert!(!cleaned.to_ascii_lowercase().contains(r"\users\"), "the profile path must be gone: {cleaned:?}");
    assert_eq!(cleaned.lines().count(), 3, "the line must stay, only the path on it is replaced: {cleaned:?}");
    assert!(cleaned.contains("panicked at"), "the rest of the panic line must survive: {cleaned:?}");
    assert!(cleaned.contains("lib.rs:42"), "the file name and line number must survive: {cleaned:?}");
    assert!(cleaned.contains("a clean line with no path in it at all"), "an unrelated line must survive");
    assert!(cleaned.contains("another clean line, describing an ordinary failure"), "an unrelated line must survive");
    let _ = fs::remove_file(&path);
}

// A file with nothing to remove must not be rewritten at all: the healthy,
// common case should cost one read and nothing else.
#[test]
fn strip_user_path_lines_leaves_a_clean_file_untouched() {
    let path = std::env::temp_dir().join(format!("ps-crashlog-scrub-clean-test-{}", std::process::id()));
    fs::write(&path, "nothing here reveals anyone's account name\n").unwrap();
    let before = fs::read_to_string(&path).unwrap();

    strip_user_path_lines(&path);

    let after = fs::read_to_string(&path).unwrap();
    assert_eq!(before, after, "a clean file must not be rewritten");
    let _ = fs::remove_file(&path);
}

// A single invalid UTF-8 byte anywhere in the file (a raw OS error message,
// a rotation cut mid multi-byte character) used to make `fs::read_to_string`
// fail outright, which skipped scrubbing every other line in the file along
// with the broken one. Reading raw bytes and decoding line by line must keep
// scrubbing every well-formed line regardless of what one broken line holds.
#[test]
fn strip_user_path_lines_still_scrubs_other_lines_past_one_invalid_utf8_byte() {
    let path = std::env::temp_dir().join(format!("ps-crashlog-scrub-badutf8-{}", std::process::id()));
    let mut contents = Vec::new();
    contents.extend_from_slice(b"[t=1 v1.0] broken byte follows: \xFF end of line\n");
    contents.extend_from_slice(b"[t=2 v1.0] panicked at C:\\Users\\Public\\example\\lib.rs:42");
    contents.push(b'\n');
    fs::write(&path, &contents).unwrap();

    strip_user_path_lines(&path);

    let cleaned = fs::read(&path).unwrap();
    let cleaned_text = String::from_utf8_lossy(&cleaned);
    assert_eq!(cleaned_text.lines().count(), 2, "both lines must survive, invalid byte and all: {cleaned_text:?}");
    assert!(!cleaned_text.to_ascii_lowercase().contains(r"\users\"), "the profile path on the OTHER line must still be scrubbed: {cleaned_text:?}");
    assert!(cleaned_text.contains("lib.rs:42"), "the rest of the second line must survive: {cleaned_text:?}");
    let _ = fs::remove_file(&path);
}

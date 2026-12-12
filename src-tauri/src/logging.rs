use super::*;

// The error log's rotation cap in bytes.
pub(crate) const ERROR_LOG_KEEP_BYTES: usize = 256 * 1024;

// Name of the env var `crash_log_path` checks before the real %APPDATA% location. Only test
// and debug builds read it, so a release build's log location cannot be moved from outside.
#[cfg(any(test, debug_assertions))]
pub(crate) const CRASH_LOG_DIR_ENV: &str = "PROMPT_SAVER_TEST_CRASH_LOG_DIR";

// Where `append_crash_log` writes: beside the exe in portable mode, else %APPDATA%. `cargo test` must never touch the real file, and dozens
// of call sites fire during unrelated tests, so the first call from a test binary seeds
// `CRASH_LOG_DIR_ENV` to a per-process temp folder (the `ps-<name>test-<pid>` shape the
// recording tests use) and later calls just read it; `Once` keeps the seeding race-free.
pub(crate) fn crash_log_path() -> PathBuf {
    #[cfg(test)]
    {
        static INIT: std::sync::Once = std::sync::Once::new();
        INIT.call_once(|| {
            if std::env::var_os(CRASH_LOG_DIR_ENV).is_none() {
                let dir = std::env::temp_dir().join(format!("ps-crashlogtest-{}", std::process::id()));
                std::env::set_var(CRASH_LOG_DIR_ENV, &dir);
            }
        });
    }
    #[cfg(any(test, debug_assertions))]
    let redirected = std::env::var_os(CRASH_LOG_DIR_ENV);
    #[cfg(not(any(test, debug_assertions)))]
    let redirected: Option<std::ffi::OsString> = None;
    let dir = match redirected {
        Some(dir) => PathBuf::from(dir),
        // A portable run keeps its log beside the exe like the rest of its data, so it leaves
        // nothing behind in the user profile of the machine it ran on.
        None => crate::paths::portable_base_dir().unwrap_or_else(|| {
            std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join(DATA_FOLDER)
        }),
    };
    dir.join("error.log")
}

// A cheap cross-process, cross-thread mutex for the crash log: an exclusively created
// marker file beside it (`create_new` is atomic against another thread and a second
// instance), cheaper than wiring up LockFileEx for a small, rarely rotated file.
// Best-effort like the rest of this module: the marker holds the owner's process id, so one
// left by a crash is recognised (owner gone, or the file too old) and reclaimed at once, and
// acquiring gives up after a short wait and proceeds unlocked rather than freeze the caller.
pub(crate) struct CrashLogLock {
    pub(crate) lock_path: PathBuf,
    pub(crate) held: bool,
}

// A marker older than this is stale whoever owns it: no log write takes that long.
const CRASH_LOCK_STALE_AFTER: Duration = Duration::from_secs(10);
// A marker without a readable process id gets this long to be filled in by its creator.
const CRASH_LOCK_UNPARSABLE_AFTER: Duration = Duration::from_secs(2);

pub(crate) fn process_is_running(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED};
    use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // GetExitCodeProcess reports this while the process still runs.
    const STILL_ACTIVE: u32 = 259;
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(handle) => {
                // An exited process stays openable while anyone holds a handle to it.
                let mut code = 0u32;
                let alive = GetExitCodeProcess(handle, &mut code).is_err() || code == STILL_ACTIVE;
                let _ = CloseHandle(handle);
                alive
            }
            // A process this one may not open is still a process.
            Err(_) => GetLastError() == ERROR_ACCESS_DENIED,
        }
    }
}

// True when the marker exists and nothing alive owns it any more.
pub(crate) fn crash_lock_is_stale(lock_path: &Path) -> bool {
    let Ok(meta) = fs::metadata(lock_path) else { return false };
    let age = meta.modified().ok().and_then(|m| m.elapsed().ok()).unwrap_or(Duration::ZERO);
    if age > CRASH_LOCK_STALE_AFTER {
        return true;
    }
    match fs::read_to_string(lock_path).ok().and_then(|t| t.trim().parse::<u32>().ok()) {
        Some(pid) => !process_is_running(pid),
        None => age > CRASH_LOCK_UNPARSABLE_AFTER,
    }
}

impl CrashLogLock {
    fn try_claim(lock_path: &Path) -> bool {
        use std::io::Write;
        match fs::OpenOptions::new().write(true).create_new(true).open(lock_path) {
            Ok(mut f) => {
                let _ = write!(f, "{}", std::process::id());
                true
            }
            Err(_) => false,
        }
    }

    // Removes a stale marker; the next claim is the caller's to try.
    fn reclaim_if_stale(lock_path: &Path) -> bool {
        crash_lock_is_stale(lock_path) && fs::remove_file(lock_path).is_ok()
    }

    pub(crate) fn acquire(path: &Path) -> Self {
        let lock_path = path.with_extension("log.lock");
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        Self::reclaim_if_stale(&lock_path);
        loop {
            if Self::try_claim(&lock_path) {
                return Self { lock_path, held: true };
            }
            if std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            // Out of time: one last look for a marker that went stale while waiting.
            let held = Self::reclaim_if_stale(&lock_path) && Self::try_claim(&lock_path);
            return Self { lock_path, held };
        }
    }
}

impl Drop for CrashLogLock {
    fn drop(&mut self) {
        if self.held {
            let _ = fs::remove_file(&self.lock_path);
        }
    }
}

pub(crate) fn with_crash_log_lock<T>(path: &Path, f: impl FnOnce() -> T) -> T {
    let _lock = CrashLogLock::acquire(path);
    f()
}

// Trims `path` to its last `cap` bytes, cutting on a line boundary so the kept tail never
// opens on a fragment of a line. The remainder goes to a side file, flushed and synced,
// then swapped in with `fs::rename`, so a crash mid-write leaves the old complete file
// standing, and the rename never overlaps a concurrent append because both take
// `with_crash_log_lock`. This variant runs inside `append_crash_log`'s own lock and must
// not acquire it twice; `rotate_log_file` is the self-locking wrapper.
pub(crate) fn rotate_log_file_locked(path: &Path, cap: usize) {
    // The size comes from the metadata first: a log under the cap is never read into memory,
    // and this runs before every appended line.
    match fs::metadata(path) {
        Ok(m) if m.len() <= cap as u64 => return,
        Ok(_) => {}
        Err(_) => return,
    }
    let Ok(contents) = fs::read(path) else { return };
    if contents.len() <= cap {
        return;
    }
    let cut_from = contents.len() - cap;
    let start = contents[cut_from..]
        .iter()
        .position(|&b| b == b'\n')
        .map(|i| cut_from + i + 1)
        // One line longer than the cap has no break to cut at; keeping its tail beats emptying
        // the log.
        .unwrap_or(cut_from);
    let _ = write_bytes_atomic(path, &contents[start..]);
}

// Self-locking wrapper around the rotation, so a test can prove the trimming against a
// private file; `append_crash_log` uses `append_line_locked`, which shares one lock across
// rotation and append.
#[cfg(test)]
pub(crate) fn rotate_log_file(path: &Path, cap: usize) {
    with_crash_log_lock(path, || rotate_log_file_locked(path, cap));
}

// One line, written under the same lock as the rotation that may precede it. Takes an
// explicit path because unrelated tests append to the redirected crash log concurrently,
// and asserting exact content against that shared target would race. Shared by
// `append_crash_log` and its tests.
pub(crate) fn append_line_locked(path: &Path, cap: usize, line: &str) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    with_crash_log_lock(path, || {
        rotate_log_file_locked(path, cap);
        use std::io::Write;
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{line}");
        }
    });
}

// Append one line to a local crash log so a hard failure on a user's machine leaves
// something diagnosable. Privacy: the message is only the panic location and our own static
// panic text, never prompt content, and the file is never uploaded. Rotates past
// 256 KB by trimming the oldest bytes, so the newest failure is
// never the line thrown away. Best-effort: every step ignores failure.
pub(crate) fn append_crash_log(msg: &str) {
    let path = crash_log_path();
    let cap = ERROR_LOG_KEEP_BYTES;
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let clean = scrub_log_line(msg);
    append_line_locked(&path, cap, &format!("[t={} v{}] {}", secs, env!("CARGO_PKG_VERSION"), clean));
}

// How many lines one `log_err` context may write per window; the rest is counted and named
// in the next line that does get through, so a folder that fails on every file cannot fill
// the log.
pub(crate) const FS_LOG_PER_WINDOW: u32 = 3;
pub(crate) const FS_LOG_WINDOW: Duration = Duration::from_secs(60);

pub(crate) struct FsLogSlot {
    pub(crate) ctx: &'static str,
    pub(crate) start: std::time::Instant,
    pub(crate) logged: u32,
    pub(crate) skipped: u32,
}

static FS_LOG_SLOTS: Mutex<Vec<FsLogSlot>> = Mutex::new(Vec::new());

// Decides whether a failure of `ctx` at `now` is written: `Some(n)` when it is (n = how many
// earlier ones the rate limit swallowed since the last written line), `None` when it is not.
pub(crate) fn fs_log_gate(slots: &mut Vec<FsLogSlot>, ctx: &'static str, now: std::time::Instant) -> Option<u32> {
    let i = match slots.iter().position(|s| s.ctx == ctx) {
        Some(i) => i,
        None => {
            slots.push(FsLogSlot { ctx, start: now, logged: 0, skipped: 0 });
            slots.len() - 1
        }
    };
    let s = &mut slots[i];
    if now.saturating_duration_since(s.start) >= FS_LOG_WINDOW {
        s.start = now;
        s.logged = 0;
    }
    if s.logged >= FS_LOG_PER_WINDOW {
        s.skipped = s.skipped.saturating_add(1);
        return None;
    }
    s.logged += 1;
    Some(std::mem::take(&mut s.skipped))
}

// The one place a best-effort file operation reports its failure (remove, rename, write,
// copy). The operation stays best-effort: the caller carries on either way. A file that is
// already gone is the normal case of a cleanup and is not logged. The line goes to the crash
// log, which scrubs paths, and carries only the context and the OS error text.
pub(crate) fn log_err<T>(ctx: &'static str, result: std::io::Result<T>) {
    let Err(e) = result else { return };
    if e.kind() == std::io::ErrorKind::NotFound {
        return;
    }
    let verdict = {
        let mut slots = FS_LOG_SLOTS.lock().unwrap_or_else(|p| p.into_inner());
        fs_log_gate(&mut slots, ctx, std::time::Instant::now())
    };
    if let Some(skipped) = verdict {
        if skipped > 0 {
            append_crash_log(&format!("{ctx} failed: {e} ({skipped} more suppressed)"));
        } else {
            append_crash_log(&format!("{ctx} failed: {e}"));
        }
    }
}

// The data and sync folders `append_crash_log`'s ~50 call sites have no `AppHandle`
// to resolve on the spot: `data_dir` and `sync_dir_path` record whatever they last
// resolved here instead, as a side effect, so a log line can be scrubbed without
// adding an `AppHandle` parameter to every one of those call sites.
pub(crate) static LAST_KNOWN_DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
pub(crate) static LAST_KNOWN_SYNC_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

// Every folder this build knows the identity of, longest path first so a folder
// nested inside another (the sync folder inside the data folder, the data folder
// inside the user profile) is matched by its own, more specific placeholder before
// the outer one gets a chance to eat part of it.
pub(crate) fn known_path_placeholders() -> Vec<(PathBuf, &'static str)> {
    let mut out: Vec<(PathBuf, &'static str)> = Vec::new();
    if let Some(p) = LAST_KNOWN_SYNC_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        out.push((p, "<sync>"));
    }
    if let Some(p) = LAST_KNOWN_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        out.push((p, "<data>"));
    }
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())) {
        out.push((exe_dir, "<app>"));
    }
    out.push((std::env::temp_dir(), "<temp>"));
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        out.push((home, "<user>"));
    }
    let mut out: Vec<(PathBuf, &'static str)> = out.into_iter().map(|(p, tag)| (without_trailing_separator(p), tag)).collect();
    out.sort_by_key(|(p, _)| std::cmp::Reverse(p.as_os_str().len()));
    out
}

// The temp folder comes back from the OS with a closing backslash. Left on, the placeholder
// would swallow the separator and glue itself to the next name ("<temp>name"). A bare drive
// root keeps its separator: "C:" alone would match every "C:" in a line.
pub(crate) fn without_trailing_separator(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    let trimmed = s.trim_end_matches(['\\', '/']);
    if trimmed.len() == s.len() || trimmed.len() < 3 {
        return p;
    }
    PathBuf::from(trimmed)
}

// Case-insensitive substring replace that keeps byte offsets valid across the
// swap: ASCII-only lowercasing never changes a string's byte length, so the
// indices found against the lowercased copy still cut the original in the right
// place.
pub(crate) fn replace_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let lower_needle = needle.to_ascii_lowercase();
    let mut lower_rest = haystack.to_ascii_lowercase();
    let mut rest = haystack;
    let mut out = String::with_capacity(haystack.len());
    while let Some(idx) = lower_rest.find(&lower_needle) {
        out.push_str(&rest[..idx]);
        out.push_str(replacement);
        rest = &rest[idx + needle.len()..];
        lower_rest = lower_rest[idx + needle.len()..].to_string();
    }
    out.push_str(rest);
    out
}

// Swaps every folder this build recognises for its placeholder, tried both with
// backslashes and with the forward slashes a cross-platform crate's own error text
// sometimes uses in place of them.
pub(crate) fn replace_known_dirs(line: &str, dirs: &[(PathBuf, &'static str)]) -> String {
    let mut out = line.to_string();
    for (dir, placeholder) in dirs {
        let win = dir.to_string_lossy().into_owned();
        if win.is_empty() {
            continue;
        }
        out = replace_case_insensitive(&out, &win, placeholder);
        let alt = win.replace('\\', "/");
        if alt != win {
            out = replace_case_insensitive(&out, &alt, placeholder);
        }
    }
    out
}

// Whether `s` is shaped like a filesystem path worth shortening: drive-rooted
// (`D:\...`), a UNC share (`\\server\...`), or Unix-style with at least two
// segments (`/mnt/data/...`), and it actually carries a separator beyond that
// root so a bare `C:` or `/` is left alone.
pub(crate) fn looks_like_a_path(s: &str) -> bool {
    let bytes = s.as_bytes();
    let drive_rooted = bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/');
    let unc = s.starts_with(r"\\") && s.len() > 2;
    let unix_like = s.starts_with('/') && s.matches('/').count() >= 2;
    drive_rooted || unc || unix_like
}

// Whether `line[at..]` starts a path, and if it is preceded by an ASCII
// letter or digit (so a bare "D:\" is only ever recognised at a real word
// boundary, never mid-word).
pub(crate) fn path_starts_at(line: &str, at: usize) -> bool {
    if at > 0 {
        let prev = line[..at].chars().next_back().unwrap_or(' ');
        if prev.is_ascii_alphanumeric() {
            return false;
        }
    }
    looks_like_a_path(&line[at..])
}

// Where a path span in `s` (which starts at the path) stops short of its enclosing quote or
// line end: a line break escape written out as text (`\n`, `\r`, `\t` followed by an uppercase
// letter, as in JSON-serialised ffmpeg output) or a ` | ` line joiner. Without this, the span
// would run across such an escape and swallow the text after it.
fn path_span_break(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let escape = (0..bytes.len().saturating_sub(2))
        .find(|&k| bytes[k] == b'\\' && matches!(bytes[k + 1], b'n' | b'r' | b't') && bytes[k + 2].is_ascii_uppercase());
    match (escape, s.find(" | ")) {
        (Some(e), Some(j)) => Some(e.min(j)),
        (e, j) => e.or(j),
    }
}

// Where an unquoted path span in `rest` (which starts at the path) stops: the next quote
// character or `path_span_break`.
fn unquoted_path_end(rest: &str) -> Option<usize> {
    match (rest.find(['"', '\'']), path_span_break(rest)) {
        (Some(q), Some(b)) => Some(q.min(b)),
        (q, b) => q.or(b),
    }
}

// Last, structural line of defence for `append_crash_log`: any drive-rooted, UNC or
// Unix-style path that slipped past the named placeholders (e.g. a data or sync folder this
// run never resolved) is cut down to its file name. A path can contain spaces ("D:\Private
// Folder\x.mp4"), so this scans the line once instead of splitting on whitespace: a path
// inside matching quotes runs to the closing quote, an unquoted one to the next quote
// character or the end of the line.
pub(crate) fn shorten_stray_paths(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        let ch = rest.chars().next().unwrap();
        if ch == '"' || ch == '\'' {
            let after_quote = i + ch.len_utf8();
            if let Some(rel_end) = line[after_quote..].find(ch) {
                let whole = &line[after_quote..after_quote + rel_end];
                // A quoted JSON string can hold more than the path: only the part up to a
                // line break escape or joiner is the path.
                let (inner, tail) = whole.split_at(path_span_break(whole).unwrap_or(whole.len()));
                if looks_like_a_path(inner) {
                    let name = inner.rsplit(['\\', '/']).find(|s| !s.is_empty()).unwrap_or(inner);
                    out.push(ch);
                    out.push_str(name);
                    out.push_str(&shorten_stray_paths(tail));
                    out.push(ch);
                    i = after_quote + rel_end + ch.len_utf8();
                    continue;
                }
            }
        } else if path_starts_at(line, i) {
            let end = unquoted_path_end(rest).map(|e| i + e).unwrap_or(line.len());
            let raw = &line[i..end];
            let trimmed = raw.trim_end_matches(|c: char| " .,;:)]}".contains(c));
            let suffix = &raw[trimmed.len()..];
            let name = trimmed.rsplit(['\\', '/']).find(|s| !s.is_empty()).unwrap_or(trimmed);
            out.push_str(name);
            out.push_str(suffix);
            i = end;
            continue;
        }
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

// One line's worth of cleanup for the crash log: named folders first (readable
// placeholders for the ones this build actually knows), then a structural
// catch-all for anything shaped like a path that is not one of them. Shared by
// `append_crash_log`, which scrubs as it writes, and `strip_user_path_lines`,
// which re-applies it once to whatever an older build already wrote.
pub(crate) fn scrub_log_line(line: &str) -> String {
    shorten_stray_paths(&replace_known_dirs(line, &known_path_placeholders()))
}

// Rewrites `path` with every line run through `scrub_log_line`, replacing a path in place
// rather than deleting the line (the rest is still a useful diagnostic). Takes an explicit
// path for the same testability reason as `rotate_log_file`. It reads raw bytes and decodes
// each line lossily: an older crash log can carry a stray non-UTF-8 byte (a raw OS error
// message, a multi-byte character cut by an old rotation), and a whole-file read_to_string
// would fail on it and skip scrubbing every other line. Rewritten atomically (temp file +
// rename) under the lock `append_crash_log` uses, so it never interleaves with a concurrent
// append.
pub(crate) fn strip_user_path_lines(path: &Path) {
    // Read, transform and swap all under the one lock: an append landing between a
    // read outside it and the rename would be overwritten by the older copy.
    with_crash_log_lock(path, || {
        let Ok(bytes) = fs::read(path) else { return };
        let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
        let mut changed = false;
        for raw_line in bytes.split_inclusive(|&b| b == b'\n') {
            let (body, had_newline) = match raw_line.strip_suffix(b"\n") {
                Some(b) => (b, true),
                None => (raw_line, false),
            };
            let text = String::from_utf8_lossy(body);
            let cleaned = scrub_log_line(&text);
            if cleaned != text {
                changed = true;
            }
            out.extend_from_slice(cleaned.as_bytes());
            if had_newline {
                out.push(b'\n');
            }
        }
        if !changed {
            return;
        }
        let _ = write_bytes_atomic(path, &out);
    });
}

// One-time cleanup: an older build's crash log can carry the build machine's user-profile
// path in a panic location from outside this workspace (a dependency compiles with its full
// source path); `build.bat`'s `--remap-path-prefix` only keeps it out of entries logged by
// later builds. Rewrites the file without those paths. That path belongs to the machine
// that built the exe, essentially never the one running it, so this checks the structural
// shape of a user path rather than today's account name. Best-effort; runs once at startup.
pub(crate) fn scrub_user_paths_from_crash_log() {
    strip_user_path_lines(&crash_log_path());
}

// ---------- Recent messages ----------
// A ring buffer of the errors shown to the user, so one that flashed by in a toast can be
// found afterwards. Filled from `errToast` on the frontend (where every failed command and
// background event ends up), never from the crash log, or a line would show twice.
#[derive(Clone, serde::Serialize)]
pub(crate) struct ErrorLogEntry {
    pub(crate) ts: u64,
    pub(crate) text: String,
    pub(crate) origin: String,
    pub(crate) raw: Option<String>,
}

// How many recent error messages the in-app list keeps.
pub(crate) const ERROR_LOG_MAX: usize = 100;
pub(crate) static ERROR_LOG: Mutex<Vec<ErrorLogEntry>> = Mutex::new(Vec::new());

// Longest error text kept whole; see `scrub_error_log_text`.
pub(crate) const ERROR_LOG_TEXT_MAX_CHARS: usize = 160;

// The crash-log line for a panic. A panic message can carry user data, quoted or not (a slice on
// a char boundary quotes the string, an unwrap prints the error's Debug, a formatted message
// holds whatever was interpolated), so only the location and the message length are kept.
pub(crate) fn panic_log_line(location: Option<(&str, u32, u32)>, payload: &str) -> String {
    let len = payload.chars().count();
    match location {
        Some((file, line, col)) => scrub_log_line(&format!("panicked at {file}:{line}:{col} (message of {len} chars)")),
        None => format!("panicked (message of {len} chars)"),
    }
}

// Same privacy bar as the crash log (`scrub_log_line`): a path collapses to its file name.
// No caller passes prompt content, but a stray long string is collapsed to a short stand-in
// so a future call site cannot leak one by accident.
pub(crate) fn scrub_error_log_text(s: &str) -> String {
    let path_clean = scrub_log_line(s);
    if path_clean.chars().count() > ERROR_LOG_TEXT_MAX_CHARS {
        let id: String = path_clean.chars().take(8).collect();
        format!("<{id}...>")
    } else {
        path_clean
    }
}

// Every value `origin` may carry: every overlay/modal id `currentErrorOrigin()` (core.js)
// can read off the open dialog, the two non-modal screens it falls back to, and the
// backend-only origin (`test`, used by this file's tests). `log_error` is an IPC command, so its `origin` is as untrusted as any
// caller string; an allow-list with a fixed "other" fallback keeps it from becoming a
// free-text field, as `scrub_error_log_text` does for `text`/`raw`.
pub(crate) const ERROR_LOG_ORIGINS: [&str; 32] = [
    "about-modal", "batch-export-modal", "compare-modal", "confirm-modal",
    "dupes-modal", "error-log-modal", "global-search", "help", "import-folder-modal",
    "import-preview-modal", "library", "lightbox", "modal", "ocr-langs-modal", "ocr-modal",
    "rec-modal", "settings", "shortcuts-modal", "snip-edit", "tag-modal",
    "theme-modal", "tour-modal", "trash-modal", "update-modal", "ve-overlay-live",
    "view-modal", "whisper-models-modal", "settings-expert", "main", "video", "snip", "manager",
];

pub(crate) fn sanitize_error_log_origin(origin: &str) -> &'static str {
    if let Some(&known) = ERROR_LOG_ORIGINS.iter().find(|&&known| known == origin) {
        return known;
    }
    match origin {
        "test" => "test",
        _ => "other",
    }
}

// Newest first; anything past `max` is dropped from the old end.
pub(crate) fn record_error_log(text: &str, origin: &str, raw: Option<&str>, max: usize) {
    let mut log = ERROR_LOG.lock().unwrap_or_else(|e| e.into_inner());
    let ts = crate::copy::now_secs();
    log.insert(
        0,
        ErrorLogEntry {
            ts,
            text: scrub_error_log_text(text),
            origin: sanitize_error_log_origin(origin).to_string(),
            raw: raw.map(scrub_error_log_text),
        },
    );
    log.truncate(max);
}

// Called from `errToast` for every error message shown to the user.
#[tauri::command(async)]
pub(crate) fn log_error(text: String, origin: String, raw: Option<String>) {
    record_error_log(&text, &origin, raw.as_deref(), ERROR_LOG_MAX);
}

#[tauri::command]
pub(crate) fn list_error_log() -> Vec<ErrorLogEntry> {
    ERROR_LOG.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tauri::command]
pub(crate) fn clear_error_log() {
    ERROR_LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

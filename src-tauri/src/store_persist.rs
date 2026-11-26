use super::*;

// The database is the only place data is stored. A write that fails is tried again a few times
// with growing pauses (a sync client or a virus scanner holding the file usually lets go within
// a second), and only then does the change count as lost for this session: the data stays in
// memory, the window shows a persistent banner, and nothing is written anywhere else.
pub(crate) const DB_WRITE_BACKOFF_MS: [u64; 3] = [200, 500, 1200];

// What a failed write belonged to, as the window gets it: "prompts", "trash", "settings", or
// "database" when the file could not be opened at launch at all.
type FailedKinds = Mutex<Vec<&'static str>>;

fn failed_kinds() -> &'static FailedKinds {
    static FAILED: FailedKinds = Mutex::new(Vec::new());
    &FAILED
}

fn kinds_guard() -> std::sync::MutexGuard<'static, Vec<&'static str>> {
    failed_kinds().lock().unwrap_or_else(|e| e.into_inner())
}

// Runs `write` on a fresh connection, and again after each pause in `backoff_ms` while it keeps
// failing. A new connection per attempt, so a file that could not be opened at first is opened
// again. Returns the reason of the last failure when every attempt failed.
pub(crate) fn persist_with_retry<T>(
    backoff_ms: &[u64],
    open: impl Fn() -> Option<Connection>,
    mut write: impl FnMut(&mut Connection) -> rusqlite::Result<T>,
) -> Result<T, String> {
    let mut pauses = backoff_ms.iter();
    loop {
        let reason = match open() {
            Some(mut conn) => match write(&mut conn) {
                Ok(v) => return Ok(v),
                Err(e) => e.to_string(),
            },
            None => "the database could not be opened".to_string(),
        };
        match pauses.next() {
            Some(ms) => std::thread::sleep(Duration::from_millis(*ms)),
            None => return Err(reason),
        }
    }
}

// The one place a persist outcome becomes a log line, window state and event, so every writer
// reports the same way. `emit(event, kind)` carries the event to the window. A failure is
// announced on every failed write (the window toasts it), a recovery once per kind.
pub(crate) fn persist_report(kind: &'static str, outcome: Result<(), &str>, emit: &dyn Fn(&str, &str)) {
    match outcome {
        Err(reason) => {
            append_crash_log(&format!("persist failed ({kind}): {reason}"));
            let mut kinds = kinds_guard();
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
            drop(kinds);
            emit("persist-failed", kind);
        }
        Ok(()) => {
            let mut kinds = kinds_guard();
            let before = kinds.len();
            kinds.retain(|k| *k != kind);
            let cleared = kinds.len() != before;
            drop(kinds);
            if cleared {
                emit("persist-recovered", kind);
            }
        }
    }
}

// Writes through the app's database connection with the retry above and reports the outcome.
pub(crate) fn persist<T>(
    app: &AppHandle,
    kind: &'static str,
    write: impl FnMut(&mut Connection) -> rusqlite::Result<T>,
) -> Option<T> {
    let result = persist_with_retry(&DB_WRITE_BACKOFF_MS, || db_conn(app), write);
    persist_report(kind, result.as_ref().map(|_| ()).map_err(String::as_str), &|event, k| {
        let _ = app.emit(event, k);
    });
    result.ok()
}

// A successful write that did not go through `persist` (an import's own transaction) still
// ends the failure state of what it replaced.
pub(crate) fn persist_report_ok(app: &AppHandle, kind: &'static str) {
    persist_report(kind, Ok(()), &|event, k| {
        let _ = app.emit(event, k);
    });
}

pub(crate) fn persist_failures_now() -> Vec<String> {
    kinds_guard().iter().map(|k| k.to_string()).collect()
}

#[cfg(test)]
pub(crate) fn persist_failures_reset() {
    kinds_guard().clear();
}

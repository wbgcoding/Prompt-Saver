use super::*;

// The database is the only place data is stored. A write that fails is tried again a few times
// with growing pauses (a sync client or a virus scanner holding the file usually lets go within
// a second), and only then does the change count as lost for this session: the data stays in
// memory, the window shows a persistent banner, and nothing is written anywhere else.
pub(crate) const DB_WRITE_BACKOFF_MS: [u64; 3] = [200, 500, 1200];

// How often the background tick tries again while prompt or trash rows are still owed.
pub(crate) const PENDING_SAVE_RETRY_SECS: u64 = 15;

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
#[cfg(test)]
pub(crate) fn persist_with_retry<T>(
    backoff_ms: &[u64],
    open: impl Fn() -> Option<Connection>,
    write: impl FnMut(&mut Connection) -> rusqlite::Result<T>,
) -> Result<T, String> {
    persist_with_retry_then(backoff_ms, open, write, drop)
}

// The same, handing the connection of the write that went through to `finish` instead of closing
// it here. Closing the last connection of a WAL database checkpoints the log into the database
// file and syncs it, which at a large library takes as long as the write itself.
pub(crate) fn persist_with_retry_then<T>(
    backoff_ms: &[u64],
    open: impl Fn() -> Option<Connection>,
    mut write: impl FnMut(&mut Connection) -> rusqlite::Result<T>,
    finish: impl FnOnce(Connection),
) -> Result<T, String> {
    let mut pauses = backoff_ms.iter();
    loop {
        let reason = match open() {
            Some(mut conn) => match write(&mut conn) {
                Ok(v) => {
                    finish(conn);
                    return Ok(v);
                }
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

// One write that spans several kinds (a prompt moved between the library and the trash is a
// single transaction): every kind is flagged on a failure and cleared on a success, so a later
// write of one table alone cannot hide that the other is behind. The window hears of a failure
// once, under the first kind.
pub(crate) fn persist_report_all(kinds: &[&'static str], outcome: Result<(), &str>, emit: &dyn Fn(&str, &str)) {
    match outcome {
        Err(reason) => {
            for (i, kind) in kinds.iter().enumerate() {
                if i == 0 {
                    persist_report(kind, Err(reason), emit);
                } else {
                    persist_report(kind, Err(reason), &|_, _| {});
                }
            }
        }
        Ok(()) => {
            for kind in kinds {
                persist_report(kind, Ok(()), emit);
            }
        }
    }
}

// Reports an outcome the way `persist_report_all` does, except that a failure is announced only
// when `announce` is set. A background retry that fails again stays quiet: the window already
// shows the banner, and a toast every few seconds would only be noise.
pub(crate) fn persist_outcome(kinds: &[&'static str], outcome: Result<(), &str>, announce: bool, emit: &dyn Fn(&str, &str)) {
    if outcome.is_ok() || announce {
        persist_report_all(kinds, outcome, emit);
    }
}

// Closes a connection on a thread of its own, so the command that wrote through it does not wait
// for the checkpoint the close runs. The data is durable at the commit; a process that ends
// before the close finishes leaves a log the next open replays. A thread that cannot be started
// drops the connection (and so closes it) right there.
//
// Until the close is done the connection still holds the database file, so what renames, removes
// or copies the file calls wait_for_closes first, and so does the exit.
pub(crate) fn close_in_background(conn: Connection) {
    close_with(move || drop(conn));
}

// The closes that have been handed to a thread and are not done yet.
static CLOSES_OPEN: Mutex<usize> = Mutex::new(0);
static CLOSES_DONE: std::sync::Condvar = std::sync::Condvar::new();

fn closes_open() -> std::sync::MutexGuard<'static, usize> {
    CLOSES_OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn close_with(close: impl FnOnce() + Send + 'static) {
    *closes_open() += 1;
    let finish = || {
        *closes_open() -= 1;
        CLOSES_DONE.notify_all();
    };
    let slot = std::sync::Arc::new(Mutex::new(Some(close)));
    let handed = slot.clone();
    let started = std::thread::Builder::new().name("db-close".into()).spawn(move || {
        let close = handed.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(close) = close {
            close();
        }
        *closes_open() -= 1;
        CLOSES_DONE.notify_all();
    });
    if started.is_err() {
        let close = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(close) = close {
            close();
        }
        finish();
    }
}

// Counts a connection a background job keeps open among those closes, from before it is opened
// until the job is done with it. Declared before the connection, so it is dropped after it.
pub(crate) struct ConnectionHold;

impl ConnectionHold {
    pub(crate) fn new() -> Self {
        *closes_open() += 1;
        ConnectionHold
    }
}

impl Drop for ConnectionHold {
    fn drop(&mut self) {
        *closes_open() -= 1;
        CLOSES_DONE.notify_all();
    }
}

static CLOSE_WAITERS: AtomicUsize = AtomicUsize::new(0);

// True while something waits for the file to be free: a long background job stops at its next step.
pub(crate) fn closes_awaited() -> bool {
    CLOSE_WAITERS.load(Ordering::SeqCst) > 0
}

struct CloseWaiter;

impl CloseWaiter {
    fn new() -> Self {
        CLOSE_WAITERS.fetch_add(1, Ordering::SeqCst);
        CloseWaiter
    }
}

impl Drop for CloseWaiter {
    fn drop(&mut self) {
        CLOSE_WAITERS.fetch_sub(1, Ordering::SeqCst);
    }
}

// Waits, at most `limit`, until every close handed to close_in_background is done and no
// background job holds a connection. True when none is left.
pub(crate) fn wait_for_closes(limit: Duration) -> bool {
    let _waiting = CloseWaiter::new();
    let deadline = std::time::Instant::now() + limit;
    let mut open = closes_open();
    while *open > 0 {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return false;
        }
        open = CLOSES_DONE.wait_timeout(open, left).unwrap_or_else(|e| e.into_inner()).0;
    }
    true
}

// How long a rename, a remove or the exit gives the closes to finish.
pub(crate) const CLOSE_WAIT: Duration = Duration::from_secs(5);

// Writes through the app's database connection with the retry above and reports the outcome.
pub(crate) fn persist<T>(
    app: &AppHandle,
    kind: &'static str,
    write: impl FnMut(&mut Connection) -> rusqlite::Result<T>,
) -> Option<T> {
    persist_all(app, &[kind], write)
}

// `persist` for a write that belongs to several kinds at once.
pub(crate) fn persist_all<T>(
    app: &AppHandle,
    kinds: &[&'static str],
    write: impl FnMut(&mut Connection) -> rusqlite::Result<T>,
) -> Option<T> {
    persist_all_with(app, kinds, &DB_WRITE_BACKOFF_MS, true, write)
}

// The same with an own back-off and a say in whether a failure is announced. `&[]` is one
// attempt with no pause, for the paths that must not stall (the background tick, the exit).
pub(crate) fn persist_all_with<T>(
    app: &AppHandle,
    kinds: &[&'static str],
    backoff_ms: &[u64],
    announce: bool,
    write: impl FnMut(&mut Connection) -> rusqlite::Result<T>,
) -> Option<T> {
    let result = persist_with_retry_then(backoff_ms, || db_conn_write(app), write, close_in_background);
    persist_outcome(kinds, result.as_ref().map(|_| ()).map_err(String::as_str), announce, &|event, k| {
        let _ = app.emit(event, k);
    });
    if result.is_ok() {
        drop_saved_leftovers(&data_dir(app), kinds);
    }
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

pub(crate) fn persist_pending(kind: &'static str) -> bool {
    kinds_guard().contains(&kind)
}

// Prompt or trash rows the database has not taken yet (settings have their own retry).
pub(crate) fn persist_pending_prompt_data() -> bool {
    persist_pending("prompts") || persist_pending("trash")
}

// True while the trash table is behind: a write of `prompts` alone would then drop a moved
// prompt from both tables, so the two are committed together.
pub(crate) fn prompts_write_needs_trash() -> bool {
    persist_pending("trash")
}

#[cfg(test)]
pub(crate) fn persist_failures_reset() {
    kinds_guard().clear();
}

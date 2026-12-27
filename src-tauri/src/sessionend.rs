use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;
use tauri::AppHandle;

const GWLP_WNDPROC: i32 = -4;
const WM_QUERYENDSESSION: u32 = 0x0011;
const WM_ENDSESSION: u32 = 0x0016;
const WM_DISPLAYCHANGE: u32 = 0x007E;

type WndProc = unsafe extern "system" fn(isize, u32, usize, isize) -> isize;

#[link(name = "user32")]
extern "system" {
    fn SetWindowLongPtrW(hwnd: isize, index: i32, new: isize) -> isize;
    fn CallWindowProcW(prev: isize, hwnd: isize, msg: u32, w: usize, l: isize) -> isize;
    fn ShutdownBlockReasonCreate(hwnd: isize, reason: *const u16) -> i32;
    fn ShutdownBlockReasonDestroy(hwnd: isize) -> i32;
}

// The procedure we displaced; also the "already chained" marker.
static PREV_PROC: AtomicIsize = AtomicIsize::new(0);
static APP: Mutex<Option<AppHandle>> = Mutex::new(None);

// How long the session-ending message waits for a running take to be closed. Without a block
// reason Windows gives the app only a few seconds before it ends the process, so the stop
// starts by marking the take "keep" (a file left in staging is moved to the recordings folder
// by the next start, even when this stop never finishes) and saves the take before the key
// overlay's slow stop. While a recording runs, the shutdown screen also names the app and the
// reason (block_shutdown), which is what makes Windows wait for the flush at all.
const SHUTDOWN_STOP_WAIT: Duration = Duration::from_secs(12);
// The window the shutdown block reason was registered for; 0 when none is set.
static BLOCK_HWND: AtomicIsize = AtomicIsize::new(0);
static STOP_STARTED: AtomicBool = AtomicBool::new(false);
static STOP_DONE: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

// What a session message asks of us. WM_QUERYENDSESSION only asks whether the session may end
// (another app can still veto it), so a running take must not be stopped for it. Only a
// WM_ENDSESSION with a non-zero wParam means the session really ends; a zero wParam is the
// shutdown being cancelled.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum SessionAction {
    None,
    FlushOnly,
    StopAndFlush,
}

pub(crate) fn session_action(msg: u32, w: usize) -> SessionAction {
    match msg {
        WM_QUERYENDSESSION => SessionAction::FlushOnly,
        WM_ENDSESSION if w != 0 => SessionAction::StopAndFlush,
        _ => SessionAction::None,
    }
}

// Tells Windows why the app is not ready to end: a take is being closed. Best effort; the keep
// marker written by the stop is what protects the file when Windows ends the process anyway.
#[cfg(windows)]
fn block_shutdown(app: &AppHandle, hwnd: isize) {
    use tauri::Manager;
    let lang = app
        .try_state::<super::Db>()
        .map(|state| super::lock(&state).settings.language.clone())
        .unwrap_or_else(|| "auto".to_string());
    let reason: Vec<u16> = super::shutdown_block_reason(super::resolve_lang(&lang)).encode_utf16().chain(std::iter::once(0)).collect();
    if unsafe { ShutdownBlockReasonCreate(hwnd, reason.as_ptr()) } != 0 {
        BLOCK_HWND.store(hwnd, Ordering::Release);
    }
}

// Releases the block reason once the take is closed (or the shutdown was cancelled). Windows
// accepts this only from the thread that owns the window.
fn unblock_shutdown() {
    let hwnd = BLOCK_HWND.swap(0, Ordering::AcqRel);
    if hwnd != 0 {
        unsafe { ShutdownBlockReasonDestroy(hwnd) };
    }
}

fn take_closed() {
    *STOP_DONE.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
    STOP_DONE.1.notify_all();
}

// A stop whose file is closed has nothing left the session end has to wait for: its window
// work needs the window thread, which the wait would hold.
pub(crate) fn take_still_open(recording: bool, claimed: bool, file_closed: bool) -> bool {
    recording || (claimed && !file_closed)
}

// Whether a take is still open. "Finish and continue" holds the session out of the state with
// only the start claim set; the state is read twice because a start publishes its session
// before it drops that claim.
#[cfg(windows)]
fn take_open(app: &AppHandle) -> bool {
    take_still_open(
        super::recording_active(app),
        super::REC_STARTING.load(Ordering::SeqCst),
        super::REC_FILE_CLOSED.load(Ordering::SeqCst),
    ) || super::recording_active(app)
}

// The stop runs on a worker thread (the window thread must not sit in an encoder flush);
// a repeated call only waits for it again. The wait ends with the saved take: the window work
// that follows on the worker needs this very thread.
#[cfg(windows)]
pub(crate) fn finish_recording(app: &AppHandle) {
    let starting = !STOP_STARTED.load(Ordering::Acquire);
    if starting {
        if !take_open(app) {
            return;
        }
        STOP_STARTED.store(true, Ordering::Release);
        *STOP_DONE.0.lock().unwrap_or_else(|e| e.into_inner()) = false;
        let app = app.clone();
        std::thread::spawn(move || {
            // The stop saves the take itself, ahead of any window work (see stop_plan). A
            // restart between two parts refuses it for a moment, so it is tried again until
            // the next part is there: 60 tries of 200 ms span SHUTDOWN_STOP_WAIT.
            super::stop_until_settled(
                60,
                || super::stop_recording_for_session_end(&app, &take_closed).is_ok(),
                || {
                    // The claim first: it is dropped only after the session is published.
                    let claimed = super::REC_STARTING.load(Ordering::SeqCst);
                    let open = claimed && !super::REC_FILE_CLOSED.load(Ordering::SeqCst);
                    (super::recording_active(&app), open)
                },
                || std::thread::sleep(Duration::from_millis(200)),
            );
            // A stop that failed never reached the plan's own signal.
            take_closed();
            STOP_STARTED.store(false, Ordering::Release);
        });
    }
    let done = STOP_DONE.0.lock().unwrap_or_else(|e| e.into_inner());
    let closed = match STOP_DONE.1.wait_timeout_while(done, SHUTDOWN_STOP_WAIT, |done| !*done) {
        Ok((done, _)) => *done,
        Err(e) => *e.into_inner().0,
    };
    if closed {
        unblock_shutdown();
    }
}

unsafe extern "system" fn wndproc(hwnd: isize, msg: u32, w: usize, l: isize) -> isize {
    let action = session_action(msg, w);
    if action != SessionAction::None {
        // A panic must not unwind across this extern "system" boundary (→ abort).
        let _ = std::panic::catch_unwind(|| {
            let app = APP.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Some(app) = app {
                #[cfg(windows)]
                {
                    if action == SessionAction::FlushOnly && take_open(&app) {
                        block_shutdown(&app, hwnd);
                    }
                    if action == SessionAction::StopAndFlush {
                        // Ahead of the stop, which can take up the time Windows grants.
                        super::keep_undecided_takes(&super::data_dir(&app).join("recordings"));
                        finish_recording(&app);
                    }
                }
                super::flush_settings_for_session_end(&app);
            }
        });
    }
    if msg == WM_DISPLAYCHANGE {
        let _ = std::panic::catch_unwind(|| {
            let app = APP.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Some(app) = app {
                super::screens_changed(&app);
            }
        });
    }
    // A cancelled shutdown (wParam zero) no longer needs the block reason.
    if msg == WM_ENDSESSION && w == 0 {
        unblock_shutdown();
    }
    let prev = PREV_PROC.load(Ordering::Acquire);
    if prev == 0 {
        return 0;
    }
    // Everything else, including the session messages, is answered by the
    // original procedure: this hook only listens.
    CallWindowProcW(prev, hwnd, msg, w, l)
}

// Chains onto the main window once; a second call is a no-op. Called from the
// thread that owns the window, so no message can be dispatched between the
// swap and PREV_PROC being published.
pub fn hook(app: &AppHandle, hwnd: isize) {
    if hwnd == 0 || PREV_PROC.load(Ordering::Acquire) != 0 {
        return;
    }
    *APP.lock().unwrap_or_else(|e| e.into_inner()) = Some(app.clone());
    // SetWindowLongPtrW wants the callback's address as a plain isize: that is
    // the whole point of this cast, not an accident.
    #[allow(clippy::fn_to_numeric_cast)]
    let ours = wndproc as WndProc as isize;
    let prev = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, ours) };
    // A failed swap returns 0 and leaves the original in place: nothing to undo.
    PREV_PROC.store(prev, Ordering::Release);
}

use super::*;

// ---------- Background operations: one source for the taskbar icon AND
// the running-jobs list in the main window's header ----------
//
// Export, recording conversion, the ffmpeg download, a backup and an import can each run
// for a while with the window in the background. Each reports its state into this small
// registry instead of touching the taskbar icon directly, so two running at once, or one
// finishing while another starts, combine into one reading instead of overwriting each
// other. The same registry backs the header popover's job list, so the two views cannot
// disagree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum OpPhase {
    Running(u8), // a percent value, never above 100
    Indeterminate,
    Error,
    // Kept around (not removed) for BG_DONE_KEEP_MIN minutes so a finished job
    // still shows in the header popover after it completes.
    Done,
    // Stopped by the user: listed like Done for the icon, but never announced as finished.
    Cancelled,
}

#[derive(Clone, Debug)]
pub(crate) struct BgOp {
    // Feature grouping ("export", "convert", "ffmpeg-download", ...) the frontend uses for its
    // label/icon/cancel-command lookup. Distinct from the registry key (see bg_ops() below),
    // which is unique per job so a batch of same-kind jobs gets one row each.
    pub(crate) kind: String,
    pub(crate) phase: OpPhase,
    pub(crate) target: Option<String>, // destination file/folder, for the popover's "open folder"
    pub(crate) started_at_ms: u64,
    pub(crate) finished_at_ms: Option<u64>,
}

impl BgOp {
    pub(crate) fn fresh(kind: &str) -> Self {
        Self { kind: kind.to_string(), phase: OpPhase::Indeterminate, target: None, started_at_ms: now_ms(), finished_at_ms: None }
    }
    pub(crate) fn state_str(&self) -> &'static str {
        match self.phase {
            OpPhase::Running(_) => "running",
            OpPhase::Indeterminate => "indeterminate",
            OpPhase::Error => "error",
            OpPhase::Done | OpPhase::Cancelled => "done",
        }
    }
    pub(crate) fn pct(&self) -> Option<u8> {
        match self.phase {
            OpPhase::Running(v) => Some(v),
            _ => None,
        }
    }
}

// What the frontend reads (`list_bg_ops`): OpPhase has no serde impl, so this is the
// flattened JSON shape. `id` is the registry's unique key (see bg_ops() below); `kind` is
// the feature grouping.
#[derive(Clone, Debug, serde::Serialize)]
pub(crate) struct BgOpInfo {
    pub(crate) id: String,
    pub(crate) kind: String,
    pub(crate) target: Option<String>,
    pub(crate) state: String,
    pub(crate) pct: Option<u8>,
    pub(crate) started_at_ms: u64,
    pub(crate) finished_at_ms: Option<u64>,
    pub(crate) cancelled: bool,
}

pub(crate) fn bg_ops() -> &'static Mutex<HashMap<String, BgOp>> {
    use std::sync::OnceLock;
    static OPS: OnceLock<Mutex<HashMap<String, BgOp>>> = OnceLock::new();
    OPS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// Waits for a thread to end, but never longer than `bound`. Polls is_finished() rather than
// join(), which has no timeout. On timeout the handle is dropped, which detaches the thread,
// and the result is None. Free of Windows APIs so the bound is testable with an ordinary thread.
pub(crate) fn join_bounded<T: Send + 'static>(handle: std::thread::JoinHandle<T>, bound: std::time::Duration) -> Option<T> {
    let deadline = std::time::Instant::now() + bound;
    while !handle.is_finished() {
        if std::time::Instant::now() >= deadline {
            append_crash_log("a thread did not end within its time limit and was left behind");
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    handle.join().ok()
}

// Pure and window-free so the state machine (several operations at once, one erroring, all
// finishing) is unit-testable without an HWND. A finished job stays in the map for the
// popover but never affects the icon. With no job running the icon shows a failure still
// listed, else "off"; a running job wins over an earlier failure: any indeterminate one
// shows as such, otherwise the percentage is the average across the running ones.
pub(crate) fn aggregate_taskbar_state(ops: &HashMap<String, BgOp>) -> (&'static str, Option<u8>) {
    let active: Vec<&BgOp> = ops.values().filter(|o| matches!(o.phase, OpPhase::Running(_) | OpPhase::Indeterminate)).collect();
    if active.is_empty() {
        let failed = ops.values().any(|o| o.phase == OpPhase::Error);
        return (if failed { "error" } else { "off" }, None);
    }
    if active.iter().any(|o| o.phase == OpPhase::Indeterminate) {
        return ("indeterminate", None);
    }
    let sum: u32 = active.iter().map(|o| o.pct().unwrap_or(0) as u32).sum();
    ("normal", Some((sum / active.len() as u32) as u8))
}

// A finished job survives for `keep_min` minutes so the header popover still
// shows it, then is swept away on the next read or write.
pub(crate) fn prune_finished_ops(ops: &mut HashMap<String, BgOp>, keep_min: f64) {
    let cutoff = now_ms().saturating_sub((keep_min.max(0.0) * 60_000.0) as u64);
    ops.retain(|_, o| o.finished_at_ms.is_none_or(|f| f >= cutoff));
}

pub(crate) fn bg_ops_running_count() -> usize {
    bg_ops_running_besides("")
}

// The running jobs without those of one kind: a command that is listed as a job itself must not
// wait for its own entry.
pub(crate) fn bg_ops_running_besides(kind: &str) -> usize {
    bg_ops()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .filter(|o| o.kind != kind && matches!(o.phase, OpPhase::Running(_) | OpPhase::Indeterminate))
        .count()
}

// How long a finished job stays listed in the header popover.
pub(crate) const BG_DONE_KEEP_MIN: f64 = 10.0;

// Whether a progress tick may also draw on the taskbar icon.
pub(crate) fn bg_taskbar_progress(settings: &Settings) -> bool {
    settings.ui_flags.get("taskbarProgress").copied().unwrap_or(true)
}

// The same for a progress tick, never waiting on the store: a busy store gives the default.
pub(crate) fn bg_taskbar_progress_if_free(db: &Db) -> bool {
    try_lock_ignoring_poison(db).map(|s| bg_taskbar_progress(&s.settings)).unwrap_or(true)
}

// The entry a progress or start report writes to. The ids are fixed ("backup", "import"),
// so a second run finds the first one's finished entry and replaces it with a fresh one;
// otherwise the new run would keep the old start time (which the UI keys its once-per-run
// "done" toast on) and finish silently.
pub(crate) fn entry_for_run<'a>(ops: &'a mut std::collections::HashMap<String, BgOp>, id: &str, kind: &str) -> &'a mut BgOp {
    if ops.get(id).is_some_and(|o| o.finished_at_ms.is_some()) {
        ops.insert(id.to_string(), BgOp::fresh(kind));
    }
    ops.entry(id.to_string()).or_insert_with(|| BgOp::fresh(kind))
}

// The one place `bg_ops()` is written. Free of any AppHandle/window dependency: an export's
// progress closure calls it directly (see export_video_blocking's caller), so a job keeps
// reporting after the window that started it is gone (proved by
// export_progress_survives_a_closed_window).
pub(crate) fn record_bg_op(id: &str, kind: &str, state: &str, value: Option<u32>, target: Option<String>, keep_min: f64) -> (&'static str, Option<u8>) {
    let mut ops = bg_ops().lock().unwrap_or_else(|e| e.into_inner());
    match state {
        "done" | "cancelled" => {
            if let Some(existing) = ops.get_mut(id) {
                existing.phase = if state == "cancelled" { OpPhase::Cancelled } else { OpPhase::Done };
                existing.finished_at_ms = Some(now_ms());
            }
        }
        "error" => {
            let entry = entry_for_run(&mut ops, id, kind);
            entry.phase = OpPhase::Error;
            entry.finished_at_ms = Some(now_ms());
            if target.is_some() {
                entry.target = target;
            }
        }
        "indeterminate" => {
            let entry = entry_for_run(&mut ops, id, kind);
            entry.phase = OpPhase::Indeterminate;
            entry.finished_at_ms = None;
            if target.is_some() {
                entry.target = target;
            }
        }
        _ => {
            let entry = entry_for_run(&mut ops, id, kind);
            entry.phase = OpPhase::Running(value.unwrap_or(0).min(100) as u8);
            entry.finished_at_ms = None;
            if target.is_some() {
                entry.target = target;
            }
        }
    }
    prune_finished_ops(&mut ops, keep_min);
    aggregate_taskbar_state(&ops)
}

pub(crate) fn list_bg_ops_impl(keep_min: f64) -> Vec<BgOpInfo> {
    let mut ops = bg_ops().lock().unwrap_or_else(|e| e.into_inner());
    prune_finished_ops(&mut ops, keep_min);
    let mut list: Vec<BgOpInfo> = ops
        .iter()
        .map(|(id, o)| BgOpInfo {
            id: id.clone(),
            kind: o.kind.clone(),
            target: o.target.clone(),
            state: o.state_str().to_string(),
            pct: o.pct(),
            started_at_ms: o.started_at_ms,
            finished_at_ms: o.finished_at_ms,
            cancelled: o.phase == OpPhase::Cancelled,
        })
        .collect();
    list.sort_by_key(|o| o.started_at_ms);
    list
}

// Remembers what the taskbar icon was last told, so a progress tick that would
// change nothing never reaches the UI thread. The window handle is part of the
// key: a rebuilt main window starts with a clean icon.
#[derive(Default)]
pub(crate) struct TaskbarThrottle {
    last: Option<(isize, String, Option<u8>)>,
}

impl TaskbarThrottle {
    // True when (state, percent) differs from the last applied pair. Only a
    // running state carries a percent; the other states ignore it.
    pub(crate) fn should_apply(&mut self, hwnd: isize, state: &str, value: Option<u8>) -> bool {
        let value = if matches!(state, "off" | "indeterminate" | "error") { None } else { value };
        let key = (hwnd, state.to_string(), value);
        if self.last.as_ref() == Some(&key) {
            return false;
        }
        self.last = Some(key);
        true
    }

    // Forgets the last pair so the next tick is applied again (after a failed apply).
    pub(crate) fn reset(&mut self) {
        self.last = None;
    }

    // The decision for one tick: a pending retry request (a failed apply, or the
    // taskbar button having been recreated) forgets the last pair first.
    pub(crate) fn decide(&mut self, retry: &AtomicBool, hwnd: isize, state: &str, value: Option<u8>) -> bool {
        if retry.swap(false, Ordering::SeqCst) {
            self.reset();
        }
        self.should_apply(hwnd, state, value)
    }
}

static TASKBAR_THROTTLE: Mutex<TaskbarThrottle> = Mutex::new(TaskbarThrottle { last: None });
// Set by the main thread when an apply failed; the next call forgets its last pair.
// A flag instead of locking the throttle there: when the caller already is the
// main thread the closure runs inline while the throttle is still held.
static TASKBAR_RETRY: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
thread_local! {
    // The one taskbar object, created on the main thread (it is apartment
    // threaded, so every call has to run there anyway) and initialised once.
    static TASKBAR: std::cell::RefCell<Option<windows::Win32::UI::Shell::ITaskbarList3>> =
        const { std::cell::RefCell::new(None) };
}

// What to send to the taskbar now, or None when it already shows that. The registry is read at
// the moment of the decision, so a job that ended meanwhile is never overwritten by an older
// reading. Lock order: the throttle first (held by the caller), then the registry.
pub(crate) fn taskbar_decision(
    ops: &Mutex<HashMap<String, BgOp>>,
    throttle: &mut TaskbarThrottle,
    retry: &AtomicBool,
    hwnd: isize,
    enabled: bool,
) -> Option<(&'static str, Option<u8>)> {
    let (state, value) = if enabled {
        aggregate_taskbar_state(&ops.lock().unwrap_or_else(|e| e.into_inner()))
    } else {
        ("off", None)
    };
    throttle.decide(retry, hwnd, state, value).then_some((state, value))
}

#[cfg(windows)]
pub(crate) fn apply_taskbar_state(app: &AppHandle, enabled: bool) {
    let Some(win) = app.get_webview_window("main") else { return };
    let Ok(hwnd) = win.hwnd() else { return };
    let key = hwnd.0 as isize;
    // Decide and queue under one lock so two workers cannot reach the UI thread
    // in a different order than their decisions.
    let mut throttle = TASKBAR_THROTTLE.lock().unwrap_or_else(|e| e.into_inner());
    let Some((state, value)) = taskbar_decision(bg_ops(), &mut throttle, &TASKBAR_RETRY, key, enabled) else {
        return;
    };
    let queued = app.run_on_main_thread(move || {
        if !apply_taskbar_on_main(key, state, value) {
            TASKBAR_RETRY.store(true, Ordering::SeqCst);
        }
    });
    if queued.is_err() {
        throttle.reset();
    }
}

// Runs on the main thread only. False when the taskbar object is unavailable.
#[cfg(windows)]
fn apply_taskbar_on_main(hwnd: isize, state: &str, value: Option<u8>) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList, TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL};
    let hwnd = HWND(hwnd as *mut core::ffi::c_void);
    TASKBAR.with(|cell| unsafe {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            // The event loop thread is normally initialised already; a refusal
            // for a different mode is harmless.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let Ok(taskbar): windows::core::Result<ITaskbarList3> = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) else {
                return false;
            };
            if taskbar.HrInit().is_err() {
                return false;
            }
            *slot = Some(taskbar);
        }
        let Some(taskbar) = slot.as_ref() else { return false };
        let ok = match state {
            "off" => taskbar.SetProgressState(hwnd, TBPF_NOPROGRESS).is_ok(),
            "indeterminate" => taskbar.SetProgressState(hwnd, TBPF_INDETERMINATE).is_ok(),
            "error" => taskbar.SetProgressState(hwnd, TBPF_ERROR).is_ok(),
            _ => {
                let a = taskbar.SetProgressValue(hwnd, value.unwrap_or(0) as u64, 100).is_ok();
                let b = taskbar.SetProgressState(hwnd, TBPF_NORMAL).is_ok();
                a && b
            }
        };
        if !ok {
            // The shell most likely restarted: build a fresh object next time.
            *slot = None;
        }
        ok
    })
}


// `op` names the reporting feature ("export", "convert", "ffmpeg-download", "backup",
// "restore", "import"); `state` is "running" (with a 0-100 `value`), "indeterminate", "error",
// "cancelled" (stopped by the user) or
// "done" (marks this operation's entry done, kept for BG_DONE_KEEP_MIN minutes). The command
// takes no destination: the header popover's "open folder" button only opens a folder a Rust
// job recorded itself (push_bg_op's `target`), never one a window names. Every caller is
// expected to send "done" or "error" eventually, also on its cancel/failure path: a taskbar icon stuck mid-progress is
// worse than none. The registry is updated regardless of the taskbarProgress switch, which
// only controls the Windows icon.
//
// A thin AppHandle-holder around push_bg_op, kept as its own function so the frontend has
// one stable command name; the Rust progress loops (export_video, convert_recording,
// download_ffmpeg) call push_bg_op directly, so their reporting survives a closed window.
// Async: a sync command runs on the main thread, and push_bg_op takes the store lock, which
// a backup or import can hold for a long time.
#[tauri::command]
pub(crate) async fn set_taskbar_progress(app: AppHandle, op: String, state: String, value: Option<u32>) {
    // This command's callers (backup, import, ...) run one instance at a time, so job id and
    // kind are the same string; export_video's push_bg_op calls give a batch one id each under
    // the shared kind "export".
    push_bg_op(&app, &op, &op, &state, value, None);
}

// Updates the shared registry AND the real taskbar icon in one call --
// exactly what the set_taskbar_progress command above does, but usable from
// anywhere in Rust that already holds an AppHandle, with no window or
// command-invocation round trip required. `id` is this job's own unique
// registry key; `kind` is the feature grouping shown to the frontend.
pub(crate) fn push_bg_op(app: &AppHandle, id: &str, kind: &str, state: &str, value: Option<u32>, target: Option<String>) {
    let enabled = app.try_state::<Db>().map(|s| bg_taskbar_progress_if_free(&s)).unwrap_or(true);
    record_bg_op(id, kind, state, value, target, BG_DONE_KEEP_MIN);
    // One broadcast point for every state change (running tick, done, error): the header
    // popover listens instead of polling, so a job finishing shows even when the window that
    // started it (the video editor, say) is the one whose own promise resolves.
    let _ = app.emit("bg-ops-changed", ());
    apply_taskbar_state(app, enabled);
    // The red icon ends with the failed job's keep time.
    if state == "error" {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs((BG_DONE_KEEP_MIN * 60.0) as u64 + 1));
            reapply_taskbar_state(&app);
        });
    }
}

// The main window's taskbar button starts without progress whenever it is created
// anew (shown again after hiding to the tray), and a failure's keep time runs out without
// any report. Applies the current state once more regardless of what was applied before.
pub(crate) fn reapply_taskbar_state(app: &AppHandle) {
    prune_finished_ops(&mut bg_ops().lock().unwrap_or_else(|e| e.into_inner()), BG_DONE_KEEP_MIN);
    let enabled = app
        .try_state::<Db>()
        // Runs on the event-loop thread (show_main): a store held by a backup or
        // import counts as "on" instead of blocking every window.
        .and_then(|s| {
            try_lock_ignoring_poison(&s).map(|store| store.settings.ui_flags.get("taskbarProgress").copied().unwrap_or(true))
        })
        .unwrap_or(true);
    TASKBAR_RETRY.store(true, Ordering::SeqCst);
    apply_taskbar_state(app, enabled);
}

#[tauri::command(async)]
pub(crate) fn list_bg_ops() -> Vec<BgOpInfo> {
    list_bg_ops_impl(BG_DONE_KEEP_MIN)
}

// Cancels every cancelable kind of running job unconditionally; each is a cheap no-op when
// its job is not running. Backup and import have no cancel primitive (interrupting a
// database write mid-flight is the risky case), so quitting with one running is gated by
// asking first (see the CloseRequested handler), never by aborting it here.
pub(crate) fn cancel_all_bg_ops() {
    cancel_all_exports();
    cancel_recording_convert();
    cancel_ffmpeg_download();
    crate::whisper_queue::cancel_downloads(None);
    cancel_ocr_index_backfill();
}

// Explorer splits its command line at commas and Rust only quotes for spaces, so the folder is
// quoted here. A Windows path cannot hold a quote.
pub(crate) fn explorer_folder_arg(dir: &std::path::Path) -> String {
    format!("\"{}\"", dir.display())
}

pub(crate) fn explorer_folder_command(dir: &std::path::Path) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new(crate::webview2::windows_dir_exe("explorer.exe"));
    cmd.raw_arg(explorer_folder_arg(dir));
    cmd
}

// Opens `path` itself if it is a folder, otherwise its parent: shared by
// every "open folder" button whose path was computed by this app itself
// (a job's own recorded target, a storage-breakdown row's own location),
// never one typed or picked by the user directly.
pub(crate) fn open_explorer_at(path: &str) -> Result<(), String> {
    let p = PathBuf::from(path);
    let dir = if p.is_dir() { p } else { p.parent().map(|d| d.to_path_buf()).unwrap_or(p) };
    if !dir.is_dir() {
        return Err("folder not found".to_string());
    }
    explorer_folder_command(&dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// Whether `path` is exactly the `target` some job in `ops` recorded. A renderer-supplied path
// that no job produced is never opened.
pub(crate) fn is_recorded_bg_target(ops: &HashMap<String, BgOp>, path: &str) -> bool {
    ops.values().any(|o| o.target.as_deref() == Some(path))
}

// Reveals the folder for a path already recorded as some job's own `target`. A path no job
// recorded is refused, and so is a network spelling outside the app's own folders (a share the
// user chose as storage keeps working), decided on text before the file system is asked.
#[tauri::command(async)]
pub(crate) fn open_bg_op_folder(app: AppHandle, state: State<'_, Db>, path: String) -> Result<(), String> {
    let recorded = is_recorded_bg_target(&bg_ops().lock().unwrap_or_else(|e| e.into_inner()), &path);
    if !recorded || is_foreign_network_path(&path, &own_storage_dirs(&app, &state)) {
        return Err("folder not found".to_string());
    }
    open_explorer_at(&path)
}

// Set once the main window's confirm dialog answers "quit anyway" to a bg-quit-requested
// prompt, so later quit attempts during shutdown pass without asking again. Never reset.
pub(crate) static QUIT_CONFIRMED: AtomicBool = AtomicBool::new(false);

// Set once the user answered "quit anyway" to the unsaved-changes question of this quit attempt.
static UNSAVED_QUIT_CONFIRMED: AtomicBool = AtomicBool::new(false);

// The window warns before the quit when the database still owes prompt, trash or settings rows,
// unless the user already chose to leave.
pub(crate) fn quit_unsaved_warning_due(pending: bool, confirmed: bool) -> bool {
    pending && !confirmed
}

// The app's one real shutdown sequence: same three steps whether it runs
// straight from CloseRequested (nothing was running) or from
// confirm_quit_with_running_ops (the user chose to quit anyway).
//
// A backup or import holds the store for its whole run and has no cancel. This can run on the
// event-loop thread, which must never wait behind it: with the store busy the save and the exit
// move to a worker, and the windows stay responsive until the job lets go.
pub(crate) fn do_full_exit(handle: &AppHandle) {
    let Some(state) = handle.try_state::<Db>() else {
        finish_exit(handle);
        return;
    };
    if with_store_if_free(&*state, |store| {
        save_settings(handle, &store.settings);
    }) {
        finish_exit(handle);
        return;
    }
    let app2 = handle.clone();
    std::thread::spawn(move || {
        if let Some(state) = app2.try_state::<Db>() {
            let store = state.lock().unwrap_or_else(|e| e.into_inner());
            save_settings(&app2, &store.settings);
        }
        finish_exit(&app2);
    });
}

fn finish_exit(handle: &AppHandle) {
    // Before the windows go: the result dialog clears its report when its page unloads.
    keep_undecided_takes(&data_dir(handle).join("recordings"));
    #[cfg(windows)]
    clipwatch::stop();
    voice_shutdown(handle);
    crate::camera::settle_on_exit(handle);
    handle.exit(0);
}

// Runs `f` on the data when the mutex is free right now; false (and `f` not run) when
// someone else holds it.
pub(crate) fn with_store_if_free<T>(m: &Mutex<T>, f: impl FnOnce(&T)) -> bool {
    match try_lock_ignoring_poison(m) {
        Some(g) => {
            f(&g);
            true
        }
        None => false,
    }
}

// The one gate every full-quit path goes through (the main window's close button and the
// tray menu's "Quit"), so a job started from either gets the same "N jobs are still
// running, cancel them and quit?" question. Shows the main window first: the confirm dialog
// lives in its webview, so asking while it is hidden (minimized to tray) would leave the
// question unseen.
pub(crate) fn request_app_quit(app: &AppHandle) {
    // An open video editor with unsaved edits is asked first; the quit goes on once it is gone.
    if crate::video_editor::ask_editor_before_quit(app) {
        return;
    }
    // An open screenshot editor with edits that are not in a file is asked next.
    if crate::snip::ask_snip_editor_before_quit(app) {
        return;
    }
    // Rows the database refused earlier get one more quiet attempt; if they still do not go in,
    // the window says so before it closes, because after the quit nothing keeps them.
    if persist_pending_prompt_data() {
        let _ = retry_pending_prompt_data(app, Duration::from_millis(500));
    }
    let settings_unsaved = settings_still_unsaved(app, Duration::from_millis(500));
    if quit_unsaved_warning_due(persist_pending_prompt_data() || settings_unsaved, UNSAVED_QUIT_CONFIRMED.load(Ordering::SeqCst)) {
        show_main(app);
        let _ = app.emit_to("main", "bg-quit-unsaved", ());
        return;
    }
    // A live recording is lost as an unplayable file when the process just
    // ends, so it counts as a running job and gets the same question.
    let model_move = usize::from(crate::whisper_move::MOVING.load(Ordering::SeqCst));
    let running = quit_blockers(bg_ops_running_count() + take_moves_running() + model_move, recording_active(app) || REC_STARTING.load(Ordering::SeqCst)) + usize::from(crate::camera::take_running(app));
    if running > 0 && !QUIT_CONFIRMED.load(Ordering::SeqCst) {
        UNSAVED_QUIT_CONFIRMED.store(false, Ordering::SeqCst);
        show_main(app);
        let _ = app.emit_to("main", "bg-quit-requested", running);
    } else {
        do_full_exit(app);
    }
}

// The window's answer "quit anyway" to the unsaved-changes warning; the quit goes on from the top
// (a running job may still ask its own question).
#[tauri::command]
pub(crate) async fn confirm_quit_with_unsaved(app: AppHandle) {
    UNSAVED_QUIT_CONFIRMED.store(true, Ordering::SeqCst);
    request_app_quit(&app);
}

pub(crate) fn quit_blockers(jobs: usize, recording: bool) -> usize {
    jobs + usize::from(recording)
}

// Called only after the main window's own dialog asked "N jobs are still
// running, cancel them and quit?" and the user said yes. Cancels every
// cancelable job (backup/import have no cancel of their own: see
// cancel_all_bg_ops) and then quits for real.
#[tauri::command]
pub(crate) async fn confirm_quit_with_running_ops(app: AppHandle) {
    // The take is finished properly first (the encoder writes its index), and
    // only then does the shutdown go on.
    #[cfg(windows)]
    {
        let app2 = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            // A "finish and continue" switch in flight holds the session out of the
            // state for a moment; wait it out before asking for the stop.
            for _ in 0..25 {
                if recording_active(&app2) || !REC_STARTING.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            if recording_active(&app2) {
                if let Ok(take) = stop_recording_now(&app2) {
                    save_take_on_quit(&app2, &take, false);
                }
            }
        })
        .await;
    }
    cancel_all_bg_ops();
    // The workers only see the cancel flag on their next progress line; give them a
    // moment to stop ffmpeg and remove their staged file before the process ends
    // (the job object kills whatever is still running after that). Async, so the
    // wait never blocks the window's own thread.
    for _ in 0..10 {
        if bg_ops_running_count() == 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    QUIT_CONFIRMED.store(true, Ordering::SeqCst);
    // Straight into the shutdown: closing the window instead would only hide it
    // while minimize-to-tray is on, and the app would keep running.
    do_full_exit(&app);
}

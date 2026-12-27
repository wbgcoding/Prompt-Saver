use super::*;

// Pill and folder windows are built hidden and shown here once the page has loaded: a
// window shown at creation sits on screen as an empty rectangle while WebView2 starts.
pub(super) fn reveal_when_loaded(win: tauri::WebviewWindow, payload: tauri::webview::PageLoadPayload<'_>) {
    if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
        reveal_float_window(&win);
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Reveal {
    Now,
    AfterSnip,
    Skip,
}

// What the reveal of a freshly built pill or folder does: nothing when it is already
// up or a region recording put it away (that recording brings it back), wait for the end
// of a running snip session (it would sit in the capture or on the overlay), else show it now.
pub(crate) fn reveal_decision(visible: bool, snip_active: bool, rec_hidden: bool) -> Reveal {
    if visible || rec_hidden {
        Reveal::Skip
    } else if snip_active {
        Reveal::AfterSnip
    } else {
        Reveal::Now
    }
}

// Put a label into the set the end of a snip session brings back (once).
pub(crate) fn queue_for_snip_restore(hid: &mut Vec<String>, label: &str) {
    if !hid.iter().any(|l| l == label) {
        hid.push(label.to_string());
    }
}

// Show without taking the foreground from the app the user is typing in. The show still goes
// through the window library: past it, the library keeps the window as hidden, its hide() does
// nothing and any other change to the window hides it again.
pub(crate) fn show_without_focus(win: &tauri::WebviewWindow) {
    crate::rec_bar::rec_hid_forget(win.label());
    #[cfg(windows)]
    {
        if let Ok(h) = win.hwnd() {
            let (window, hwnd) = (win.clone(), h.0 as isize);
            let _ = win.run_on_main_thread(move || {
                show_inactive(hwnd, || {
                    let _ = window.show();
                })
            });
            return;
        }
    }
    let _ = win.show();
}

// Runs `library_show`, which would activate the window, with activation refused on this thread,
// which has to be the window's own. A minimized window is restored, a maximized one stays so.
#[cfg(windows)]
pub(crate) fn show_inactive(hwnd: isize, library_show: impl FnOnce()) {
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowsHookExW(id: i32, hook: unsafe extern "system" fn(i32, usize, isize) -> isize, module: isize, thread: u32) -> isize;
        fn CallNextHookEx(hook: isize, code: i32, wparam: usize, lparam: isize) -> isize;
        fn UnhookWindowsHookEx(hook: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }
    unsafe extern "system" fn refuse_activation(code: i32, wparam: usize, lparam: isize) -> isize {
        const HCBT_ACTIVATE: i32 = 5;
        if code == HCBT_ACTIVATE {
            return 1;
        }
        CallNextHookEx(0, code, wparam, lparam)
    }
    const WH_CBT: i32 = 5;
    const SW_SHOWNA: i32 = 8;
    const SW_RESTORE: i32 = 9;
    let hook = unsafe { SetWindowsHookExW(WH_CBT, refuse_activation, 0, GetCurrentThreadId()) };
    library_show();
    let minimized = unsafe { IsIconic(hwnd) } != 0;
    crate::capture::show_window(hwnd, if minimized { SW_RESTORE } else { SW_SHOWNA });
    if hook != 0 {
        unsafe { UnhookWindowsHookEx(hook) };
    }
}

pub(super) fn reveal_float_window(win: &tauri::WebviewWindow) {
    let rec_hidden = crate::rec_bar::REC_HID_APP.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|l| l == win.label());
    match reveal_decision(win.is_visible().unwrap_or(false), SNIP_ACTIVE.load(Ordering::SeqCst), rec_hidden) {
        Reveal::Skip => {}
        Reveal::Now => show_without_focus(win),
        Reveal::AfterSnip => {
            queue_for_snip_restore(&mut SNIP_HID_APP.lock().unwrap_or_else(|e| e.into_inner()), win.label());
            // The session may have ended between the check and the queueing, with the
            // restore pass already gone: nobody would bring the window back then.
            if !SNIP_ACTIVE.load(Ordering::SeqCst) {
                SNIP_HID_APP.lock().unwrap_or_else(|e| e.into_inner()).retain(|l| l != win.label());
                show_without_focus(win);
            }
        }
    }
}

// The page-load event is the normal reveal; if it never arrives (a stalled
// WebView2 start) the window still comes up after a few seconds.
pub(super) const FLOAT_REVEAL_FALLBACK_MS: u64 = 3000;
pub(super) fn spawn_reveal_fallback(app: &AppHandle, label: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(FLOAT_REVEAL_FALLBACK_MS)).await;
        if let Some(win) = app.get_webview_window(&label) {
            reveal_float_window(&win);
        }
    });
}

// The main screen's scale factor, the one factor every park spot calculation uses to
// turn logical box sizes into the physical pixels the work areas are measured in.
pub(super) fn main_scale_factor(app: &AppHandle) -> f64 {
    let win = app.get_webview_window("main");
    // The primary monitor, the one the park spots are measured on (screen_snapshot puts it first).
    win.as_ref()
        .and_then(|w| w.primary_monitor().ok().flatten())
        .or_else(|| win.as_ref().and_then(|w| w.available_monitors().ok()).and_then(|m| m.into_iter().next()))
        .map(|m| m.scale_factor())
        .unwrap_or(1.0)
}

// Labels whose window was asked to close. close() only queues the teardown, and building
// under the same label before it ran fails, so a pill wanted again meanwhile must wait for
// the label to go. The state tells whether the entry has a waiting task, and whether that
// task gave up while the window still existed (the Destroyed event then replays the plan).
pub(crate) static CLOSING_FLOATS: Mutex<Vec<(String, CloseWatch)>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum CloseWatch {
    Idle,
    Waiting,
    GaveUp,
}

// Pure list steps, so the hand-over between the waiter and the Destroyed event is testable.
// True when the caller is the one to start the waiting task.
pub(crate) fn watch_claim(list: &mut [(String, CloseWatch)], label: &str) -> bool {
    match list.iter_mut().find(|(l, _)| l == label) {
        Some(e) if e.1 == CloseWatch::Idle => {
            e.1 = CloseWatch::Waiting;
            true
        }
        _ => false,
    }
}

// The window is gone: drop the entry. True when a waiter already gave up on it, so nobody
// else is going to replay the plan.
pub(crate) fn watch_destroyed(list: &mut Vec<(String, CloseWatch)>, label: &str) -> bool {
    let gave_up = list.iter().any(|(l, s)| l == label && *s == CloseWatch::GaveUp);
    list.retain(|(l, _)| l != label);
    gave_up
}

// The waiter's wait ran out with the window still there. False when the entry is already
// gone (the window was destroyed in between), so the waiter must replay the plan itself.
pub(crate) fn watch_give_up(list: &mut [(String, CloseWatch)], label: &str) -> bool {
    match list.iter_mut().find(|(l, _)| l == label) {
        Some(e) => {
            e.1 = CloseWatch::GaveUp;
            true
        }
        None => false,
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum ReopenStep {
    Build,
    Keep,
    WaitThenSync,
}

pub(crate) fn reopen_step(exists: bool, closing: bool) -> ReopenStep {
    match (exists, closing) {
        (false, _) => ReopenStep::Build,
        (true, false) => ReopenStep::Keep,
        (true, true) => ReopenStep::WaitThenSync,
    }
}

pub(crate) fn close_tracked(label: &str, win: &tauri::WebviewWindow) {
    {
        let mut c = CLOSING_FLOATS.lock().unwrap_or_else(|e| e.into_inner());
        if !c.iter().any(|(l, _)| l == label) {
            c.push((label.to_string(), CloseWatch::Idle));
        }
    }
    let _ = win.close();
}

pub(crate) fn is_closing(label: &str) -> bool {
    CLOSING_FLOATS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(l, _)| l == label)
}

pub(crate) fn closing_labels() -> Vec<String> {
    CLOSING_FLOATS.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(l, _)| l.clone()).collect()
}

pub(super) fn forget_closing(label: &str) {
    CLOSING_FLOATS.lock().unwrap_or_else(|e| e.into_inner()).retain(|(l, _)| l != label);
}

// The window is gone: a label that is never opened again (deleted prompt, dissolved folder)
// must not stay in the list for the rest of the process. A waiter that gave up while the
// teardown was still running left the reopen undone, so the plan is replayed once here, off
// the event loop that runs this handler.
pub(crate) fn float_destroyed(app: &AppHandle, label: &str) {
    note_app_placement(label, None);
    let gave_up = watch_destroyed(&mut CLOSING_FLOATS.lock().unwrap_or_else(|e| e.into_inner()), label);
    if gave_up {
        let app2 = app.clone();
        let label = label.to_string();
        tauri::async_runtime::spawn(async move {
            wait_label_gone(&app2, &label).await;
            sync_float_windows(&app2);
        });
    }
}

// True when the caller must not build now. A window that is still closing gets one task that
// waits off this thread (it may be the event loop that runs the teardown) and then replays
// the plan; a live window is simply kept.
pub(super) fn defer_while_closing(app: &AppHandle, label: &str) -> bool {
    let exists = app.get_webview_window(label).is_some();
    let step = reopen_step(exists, is_closing(label));
    if step == ReopenStep::Build {
        forget_closing(label);
        return false;
    }
    if step == ReopenStep::WaitThenSync {
        let first = watch_claim(&mut CLOSING_FLOATS.lock().unwrap_or_else(|e| e.into_inner()), label);
        if first {
            let app2 = app.clone();
            let label = label.to_string();
            tauri::async_runtime::spawn(async move {
                wait_label_gone(&app2, &label).await;
                if app2.get_webview_window(&label).is_none() {
                    forget_closing(&label);
                } else if watch_give_up(&mut CLOSING_FLOATS.lock().unwrap_or_else(|e| e.into_inner()), &label) {
                    // Still tearing down: the Destroyed event replays the plan.
                    return;
                }
                sync_float_windows(&app2);
            });
        }
    }
    true
}

// Bounded wait until a closing window's label is free again.
pub(crate) async fn wait_label_gone(app: &AppHandle, label: &str) {
    for _ in 0..50 {
        if app.get_webview_window(label).is_none() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

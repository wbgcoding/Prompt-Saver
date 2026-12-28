use super::{append_crash_log, clip_inbox_cap, db_add_clip, db_conn_write, lock, now_secs, text_hash, ui_value, Db};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use crate::work_queue::WorkQueue;
use std::collections::VecDeque;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

static WATCHER: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
static WATCHER_APP: Mutex<Option<AppHandle>> = Mutex::new(None);
static WATCHER_HWND: AtomicIsize = AtomicIsize::new(0);
// What the window procedure may not do itself: both jobs wait for the Db lock, and a window
// procedure that blocks stalls every program that pastes from, or copies to, the clipboard.
// A clipboard update carries the text the window procedure already read, so the worker never
// reads the clipboard (which may hold something newer by then) and never waits on the store
// for anything but its own settings and write.
enum Job {
    ClipUpdate(String),
    Judge,
}
// Copy of the clipWatcher opt-in for the window procedure, which must not take the store lock
// to ask. Refreshed on every settings load and write (see mirror_enabled).
static CLIP_WATCH_ON: AtomicBool = AtomicBool::new(false);

pub(crate) fn mirror_enabled(settings: &super::Settings) {
    CLIP_WATCH_ON.store(settings.ui_flags.get("clipWatcher") == Some(&true), Ordering::Relaxed);
}

pub(crate) fn watch_enabled() -> bool {
    CLIP_WATCH_ON.load(Ordering::Relaxed)
}
// The thread that runs those jobs once the store is free. Every queued job runs, in order.
static WORKER: Mutex<Option<WorkQueue<Job>>> = Mutex::new(None);
// Set by stop() so a thread that has not yet entered its message loop tears down
// immediately instead of blocking join() forever (fast on/off toggle deadlock).
static WATCHER_STOP: AtomicBool = AtomicBool::new(false);
// Hashes of the texts the app itself put on the clipboard last. More than one, because two quick
// copies can both be on their way to the worker before the first is judged.
static LAST_OWN: Mutex<VecDeque<u64>> = Mutex::new(VecDeque::new());
pub(crate) const LAST_OWN_KEPT: usize = 8;
// Hash and row id of the copy stored last. The row is looked up again, so a copy the user has
// dismissed or cleared can be stored once more.
static LAST_INSERTED: Mutex<Option<(u64, i64)>> = Mutex::new(None);

// Auto-advance session state. Ticks are GetTickCount() units (u32, wraps every ~49.7 days,
// so comparisons use wrapping_sub). SELF_READ brackets our own clipboard reads so they are
// never mistaken for a paste; OWN_EMPTY brackets our own EmptyClipboard calls so
// WM_DESTROYCLIPBOARD can tell a re-arm from another app taking ownership.
static SELF_READ: AtomicBool = AtomicBool::new(false);
static OWN_EMPTY: AtomicBool = AtomicBool::new(false);
static SESSION: Mutex<Option<AutoSession>> = Mutex::new(None);
// Identifies one armed session, so a queued judgement or retry never lands on a newer one.
static SESSION_EPOCH: AtomicU64 = AtomicU64::new(0);
// What a render observed, kept for the posted judgement (see handle_judge).
static PENDING_JUDGE: Mutex<Option<PasteJudge>> = Mutex::new(None);
// Attempt counters for the timer driven retries of a busy clipboard.
static REARM_ATTEMPT: AtomicU32 = AtomicU32::new(0);
// Whether the pending retry belongs to the first arm of a session rather than to a re-arm.
static REARM_FIRST: AtomicBool = AtomicBool::new(false);
static END_ATTEMPT: AtomicU32 = AtomicU32::new(0);

struct PasteJudge {
    epoch: u64,
    now: u32,
    self_read: bool,
    last_input: u32,
}

struct AutoSession {
    id: String,
    // Frontend-resolved text per absolute entry index; empty = no
    // placeholder round happened, fall back to the raw rotation_next() text.
    resolved: Vec<String>,
    text: String,
    // A confidential entry: its decrypted text may only be delivered while the
    // vault key is still live.
    privacy: Privacy,
    // The vault timeout read at arm time, so a render never needs the Db lock to ask the vault.
    secret_timeout_min: u32,
    armed_at: u32,
    session_start: u32,
    last_paste: u32,
    uncounted_rearms: u32,
    epoch: u64,
    // The session was force-ended while the clipboard was busy: its promise may still be
    // outstanding, so a render (or a later retry) delivers the text and finishes the end.
    ending: bool,
}

const WM_DESTROY: u32 = 0x0002;
const WM_CLIPBOARDUPDATE: u32 = 0x031D;
const WM_RENDERFORMAT: u32 = 0x0305;
const WM_RENDERALLFORMATS: u32 = 0x0306;
const WM_DESTROYCLIPBOARD: u32 = 0x0307;
const WM_APP_ARM: u32 = 0x8001;
const WM_APP_REARM: u32 = 0x8002;
// Force-end the active session (e.g. the tile's Auto switch flipped off) and deliver real data.
const WM_APP_END: u32 = 0x8003;
// The posted counts-as-paste judgement of a render, run off the paster's clock.
const WM_APP_JUDGE: u32 = 0x8004;
const WM_TIMER: u32 = 0x0113;
const TIMER_REARM: usize = 1;
const TIMER_END: usize = 2;
// A busy clipboard is retried this often, this many times, before the attempt is given up.
const OPEN_RETRY_MS: u32 = 15;
const OPEN_RETRY_MAX: u32 = 10;
const CF_UNICODETEXT: u32 = 13;
// A copied text past this many characters never reaches the inbox: it would sit
// in the database for good. UTF-8 needs at most four bytes a character, so a text
// longer than four times this in bytes is out without counting characters.
pub(crate) const CLIP_INBOX_MAX_CHARS: usize = 200_000;
const GMEM_MOVEABLE: u32 = 0x0002;
const HWND_MESSAGE: isize = -3;

#[repr(C)]
struct Msg {
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}
type WndProc = unsafe extern "system" fn(isize, u32, usize, isize) -> isize;
#[repr(C)]
struct WndClassW {
    style: u32,
    wndproc: Option<WndProc>,
    cls_extra: i32,
    wnd_extra: i32,
    hinstance: isize,
    hicon: isize,
    hcursor: isize,
    hbr: isize,
    menu: *const u16,
    class_name: *const u16,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(c: *const WndClassW) -> u16;
    fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: isize, menu: isize, inst: isize, param: *const core::ffi::c_void) -> isize;
    fn DefWindowProcW(hwnd: isize, msg: u32, w: usize, l: isize) -> isize;
    fn GetMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn AddClipboardFormatListener(hwnd: isize) -> i32;
    fn RemoveClipboardFormatListener(hwnd: isize) -> i32;
    fn PostMessageW(hwnd: isize, msg: u32, w: usize, l: isize) -> i32;
    fn PostQuitMessage(code: i32);
    fn DestroyWindow(hwnd: isize) -> i32;
    fn RegisterClipboardFormatW(name: *const u16) -> u32;
    fn IsClipboardFormatAvailable(format: u32) -> i32;
    fn OpenClipboard(hwnd: isize) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, hmem: isize) -> isize;
    fn GetClipboardData(format: u32) -> isize;
    fn GetClipboardOwner() -> isize;
    fn SetTimer(hwnd: isize, id: usize, ms: u32, proc_: isize) -> usize;
    fn KillTimer(hwnd: isize, id: usize) -> i32;
}

#[repr(C)]
struct LastInputInfo {
    cb_size: u32,
    dw_time: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
    fn GlobalFree(hmem: isize) -> isize;
    fn GlobalLock(hmem: isize) -> *mut core::ffi::c_void;
    fn GlobalUnlock(hmem: isize) -> i32;
    fn GlobalSize(hmem: isize) -> usize;
    fn GetTickCount() -> u32;
}
#[link(name = "user32")]
extern "system" {
    fn GetLastInputInfo(info: *mut LastInputInfo) -> i32;
}

fn tick() -> u32 {
    unsafe { GetTickCount() }
}

// GetLastInputInfo failing (returning 0) reads as "ancient" rather than "just now": the
// input-recency gate in counts_as_paste must fail closed, not open, if Windows
// ever can't answer.
fn last_input_tick() -> u32 {
    let mut info = LastInputInfo { cb_size: std::mem::size_of::<LastInputInfo>() as u32, dw_time: 0 };
    unsafe {
        if GetLastInputInfo(&mut info) != 0 {
            info.dw_time
        } else {
            0
        }
    }
}


// Record the hash of text WE just put on the clipboard, so the watcher ignores it.
pub fn note_own(text: &str) {
    remember_own(&mut LAST_OWN.lock().unwrap_or_else(|e| e.into_inner()), text_hash(text.trim()));
}

pub(crate) fn remember_own(own: &mut VecDeque<u64>, hash: u64) {
    own.retain(|h| *h != hash);
    own.push_back(hash);
    while own.len() > LAST_OWN_KEPT {
        own.pop_front();
    }
}

// The value of a DWORD-payload clipboard format, or None if absent or unreadable. Only
// called after the source has closed the clipboard, never while we hold it open.
fn read_dword_format(fmt: u32) -> Option<u32> {
    if fmt == 0 || unsafe { IsClipboardFormatAvailable(fmt) } == 0 {
        return None;
    }
    unsafe {
        if OpenClipboard(0) == 0 {
            return None;
        }
        let h = GetClipboardData(fmt);
        let value = if h != 0 {
            // The block belongs to another program: it may be smaller than a DWORD.
            let big_enough = GlobalSize(h) >= std::mem::size_of::<u32>();
            let ptr = if big_enough { GlobalLock(h) } else { std::ptr::null_mut() };
            let v = if ptr.is_null() { None } else { Some(std::ptr::read_unaligned(ptr as *const u32)) };
            if !ptr.is_null() { GlobalUnlock(h); }
            v
        } else {
            None
        };
        CloseClipboard();
        value
    }
}

// The most bytes a CF_UNICODETEXT block may take for a text of CLIP_INBOX_MAX_CHARS
// characters: four bytes for each character that needs a surrogate pair, plus the
// terminating NUL.
pub(crate) const CLIP_INBOX_MAX_UNICODE_BYTES: usize = CLIP_INBOX_MAX_CHARS * 4 + 2;

// Whether a clipboard text block of this size may be read at all. A block past the
// limit holds more characters than the inbox keeps, so it is never copied into a
// String (the copy of a few hundred megabytes is the cost this avoids).
pub(crate) fn text_block_within_limit(bytes: usize) -> bool {
    bytes <= CLIP_INBOX_MAX_UNICODE_BYTES
}

// The size in bytes of the clipboard's text block, read without copying it, or None
// when the clipboard could not be opened or holds no text block. Only called after
// the source has closed the clipboard.
fn clipboard_text_block_size() -> Option<usize> {
    unsafe {
        if OpenClipboard(0) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_UNICODETEXT);
        let size = if h != 0 { Some(GlobalSize(h)) } else { None };
        CloseClipboard();
        size
    }
}

// Whether a copied text belongs in the inbox: long enough, not absurdly long,
// and not shaped like a password. The cheap byte
// check runs before any character counting or scanning.
pub(crate) fn should_store(text: &str, min: usize) -> bool {
    let trimmed = text.trim();
    if trimmed.len() > CLIP_INBOX_MAX_CHARS * 4 {
        return false;
    }
    let chars = trimmed.chars().count();
    if chars < min || chars > CLIP_INBOX_MAX_CHARS {
        return false;
    }
    !super::looks_like_password(trimmed, super::CLIP_SECRET_MIN_LEN)
}

// The clipboard text of one update, or None when it is not inbox material: the watcher is off,
// the text is our own promise, the source opted out, or there is no readable text of a sane
// size. Runs in the window procedure, so it touches no lock the store shares.
fn read_inbox_candidate() -> Option<String> {
    if !watch_enabled() {
        return None;
    }
    // Our own delayed-rendering promise is never inbox material, and reading it would itself
    // trigger WM_RENDERFORMAT.
    if unsafe { GetClipboardOwner() } == WATCHER_HWND.load(Ordering::Acquire) {
        return None;
    }
    // Asked again after the read, so the owner check is part of it.
    let opted_out = || unsafe { GetClipboardOwner() } == WATCHER_HWND.load(Ordering::Acquire) || source_opted_out();
    read_unless_opted_out(opted_out, || {
        // Text only; image/file payloads are ignored. Bracketed with SELF_READ in case ownership
        // changed since the guard above. The block is measured first; an unmeasurable one (clipboard
        // busy) is left to the reader below, which has its own retry.
        if let Some(bytes) = clipboard_text_block_size() {
            if !text_block_within_limit(bytes) {
                return None;
            }
        }
        SELF_READ.store(true, Ordering::Release);
        let read = arboard::Clipboard::new().and_then(|mut c| c.get_text());
        SELF_READ.store(false, Ordering::Release);
        read.ok()
    })
}

// Honour the opt-out formats password managers set: a plain "present at all" marker
// (KeePass, 1Password, ...) and Windows' own clipboard-history/cloud-sync opt-outs, where an
// explicit 0 means "do not include". Sources setting none of them rely on the password heuristic.
fn source_opted_out() -> bool {
    unsafe {
        for name in ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"] {
            let excl = RegisterClipboardFormatW(crate::win_windows::to_wide_nul(name).as_ptr());
            if excl != 0 && IsClipboardFormatAvailable(excl) != 0 {
                return true;
            }
        }
        for name in ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] {
            let fmt = RegisterClipboardFormatW(crate::win_windows::to_wide_nul(name).as_ptr());
            let available = fmt != 0 && IsClipboardFormatAvailable(fmt) != 0;
            if super::dword_format_excludes(available, read_dword_format(fmt)) {
                return true;
            }
        }
    }
    false
}

// The text `read` returns, unless the source opted out before the read or has done so by the time
// it is over: another write (a password manager) may land in between, and the read returns that.
pub(crate) fn read_unless_opted_out(opted_out: impl Fn() -> bool, read: impl FnOnce() -> Option<String>) -> Option<String> {
    if opted_out() {
        return None;
    }
    let text = read()?;
    (!opted_out()).then_some(text)
}

// `app` comes with the job (see start): a job still queued when stop() runs finds its app here
// and runs to its end. Only what needs the store happens here.
fn on_clipboard_update(app: &AppHandle, text: &str) {
    let (min, cap) = {
        let state = app.state::<Db>();
        let store = lock(&state);
        (ui_value(&store.settings, "clipMinChars") as usize, clip_inbox_cap(&store.settings))
    };
    if !should_store(text, min) {
        return;
    }
    let trimmed = text.trim();
    let h = text_hash(trimmed);
    if LAST_OWN.lock().unwrap_or_else(|e| e.into_inner()).contains(&h) {
        return;
    }
    let Some(conn) = db_conn_write(app) else { return };
    let stored = {
        let mut last = LAST_INSERTED.lock().unwrap_or_else(|e| e.into_inner());
        store_inbox_clip(&conn, &mut last, h, now_secs(), trimmed, cap)
    };
    if stored {
        let _ = app.emit("clip-inbox-changed", ());
    }
}

// Stores one copy unless it repeats the one stored last and that row is still in the inbox.
// Returns whether a row was added; a failed write is not remembered, so the next copy tries again.
pub(crate) fn store_inbox_clip(conn: &rusqlite::Connection, last: &mut Option<(u64, i64)>, hash: u64, ts: u64, text: &str, cap: usize) -> bool {
    if let Some((_, row)) = last.filter(|(h, _)| *h == hash) {
        let kept = conn.query_row("SELECT EXISTS(SELECT 1 FROM clip_inbox WHERE id = ?1)", [row], |r| r.get::<_, bool>(0));
        if kept.unwrap_or(false) {
            return false;
        }
    }
    if db_add_clip(conn, ts, text, cap).is_err() {
        return false;
    }
    *last = Some((hash, conn.last_insert_rowid()));
    true
}

// Writes `text` as CF_UNICODETEXT into the clipboard bracket the caller has open. Ownership
// of the GMEM_MOVEABLE block passes to Windows only when SetClipboardData succeeds; on every
// other path it is still ours and must be freed, or a rotating prompt leaks one per paste.
unsafe fn set_unicode_text(text: &str) -> bool {
    let units = crate::win_windows::to_wide_nul(text);
    let bytes = units.len() * std::mem::size_of::<u16>();
    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
    if hmem == 0 {
        return false;
    }
    let ptr = GlobalLock(hmem);
    if ptr.is_null() {
        GlobalFree(hmem);
        return false;
    }
    std::ptr::copy_nonoverlapping(units.as_ptr(), ptr as *mut u16, units.len());
    GlobalUnlock(hmem);
    if SetClipboardData(CF_UNICODETEXT, hmem) == 0 {
        GlobalFree(hmem);
        return false;
    }
    true
}

// The formats a password manager sets so a copy stays out of Win+V history, the cloud
// clipboard and clipboard managers. Only a confidential prompt's copy carries them.
pub(crate) const PRIVATE_FORMATS: [&str; 3] = [
    "ExcludeClipboardContentFromMonitorProcessing",
    "CanIncludeInClipboardHistory",
    "CanUploadToCloudClipboard",
];

pub(crate) fn private_formats(secret: bool) -> &'static [&'static str] {
    if secret { &PRIVATE_FORMATS } else { &[] }
}

// Adds the opt-out formats (DWORD 0) to the clipboard bracket the caller has open.
unsafe fn set_private_markers() {
    for name in PRIVATE_FORMATS {
        let fmt = RegisterClipboardFormatW(crate::win_windows::to_wide_nul(name).as_ptr());
        if fmt == 0 {
            continue;
        }
        let hmem = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of::<u32>());
        if hmem == 0 {
            continue;
        }
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            GlobalFree(hmem);
            continue;
        }
        *(ptr as *mut u32) = 0;
        GlobalUnlock(hmem);
        if SetClipboardData(fmt, hmem) == 0 {
            GlobalFree(hmem);
        }
    }
}

// A plain (not auto-advancing) copy of a confidential prompt: the text plus the opt-out
// formats in one clipboard bracket. Retries briefly while another app holds the clipboard.
pub(crate) fn write_private_text(text: &str) -> bool {
    for _ in 0..10 {
        if unsafe { OpenClipboard(0) } != 0 {
            unsafe {
                EmptyClipboard();
                let ok = set_unicode_text(text);
                set_private_markers();
                CloseClipboard();
                return ok;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

// What a confidential session may hand out as real clipboard data: its text only while the
// vault is still unlocked, nothing once it timed out.
pub(crate) fn deliverable_text(secret: bool, vault_live: bool, text: &str) -> &str {
    if secret && !vault_live { "" } else { text }
}

// Whether a session's text is confidential, and whether the promise standing on the clipboard
// was made with the opt-out formats for it.
#[derive(Clone, Copy)]
pub(crate) struct Privacy {
    secret: bool,
    marked: bool,
}

impl Privacy {
    pub(crate) fn new(secret: bool) -> Self {
        Privacy { secret, marked: false }
    }

    // A prompt can be made confidential while its session runs; the standing promise is unmarked then.
    pub(crate) fn raise(&mut self, secret: bool) {
        if secret && !self.secret {
            *self = Privacy::new(true);
        }
    }

    pub(crate) fn mark(&mut self) {
        self.marked = true;
    }

    // False for a confidential text whose own promise is not up yet: a render arriving then
    // belongs to an older, unmarked one.
    pub(crate) fn may_render(self) -> bool {
        !self.secret || self.marked
    }

    pub(crate) fn hand_out(self, vault_live: bool, text: &str) -> &str {
        deliverable_text(self.secret, vault_live && self.may_render(), text)
    }
}

// True while the vault key for confidential prompts is still held.
fn vault_is_live(timeout_min: u32) -> bool {
    super::secret_session_key(timeout_min).is_some()
}

// Drives the tile badge's is-auto class.
#[derive(serde::Serialize, Clone)]
struct RotationAuto {
    id: String,
    active: bool,
}

fn emit_active(id: &str, active: bool) {
    if let Some(app) = WATCHER_APP.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        emit_active_to(&app, id, active);
    }
}

fn emit_active_to(app: &AppHandle, id: &str, active: bool) {
    let _ = app.emit("rotation-auto", RotationAuto { id: id.to_string(), active });
}

// The app's own text read (placeholder `{?@clipboard}`): rendering a pending promise
// for it is not a paste.
pub(crate) fn read_text_self() -> String {
    SELF_READ.store(true, Ordering::Release);
    let read = arboard::Clipboard::new().and_then(|mut c| c.get_text());
    SELF_READ.store(false, Ordering::Release);
    read.unwrap_or_default()
}

// Delay before the next try of a clipboard open that found the clipboard busy; None once the
// attempts are used up.
pub(crate) fn open_retry_delay(attempt: u32) -> Option<u32> {
    (attempt < OPEN_RETRY_MAX).then_some(OPEN_RETRY_MS)
}

// An untracked copy: the text as it is, private when it belongs to a confidential prompt.
fn write_plain_copy(text: &str, secret: bool) -> bool {
    if secret {
        write_private_text(text)
    } else {
        arboard::Clipboard::new().and_then(|mut c| c.set_text(text.to_string())).is_ok()
    }
}

// Takes the session out of `slot` only while it is still the one `epoch` names.
pub(crate) fn take_if_epoch<T>(slot: &mut Option<T>, epoch: u64, epoch_of: impl Fn(&T) -> u64) -> Option<T> {
    if slot.as_ref().is_some_and(|s| epoch_of(s) == epoch) {
        slot.take()
    } else {
        None
    }
}

// Ends the running session when its promise cannot be made. With `rewrite` the text goes to the
// clipboard as a plain copy (private when the session was secret); a failed re-arm also tells
// the UI the session is gone, or the tile badge stays "active". The first arm never reached the UI.
fn end_session_with_plain_write(epoch: u64, is_first: bool, rewrite: bool) {
    let dropped = take_if_epoch(&mut SESSION.lock().unwrap_or_else(|e| e.into_inner()), epoch, |s| s.epoch);
    if let Some(session) = dropped {
        if rewrite {
            // The vault may have timed out since the text was opened.
            let live = !session.privacy.secret || vault_is_live(session.secret_timeout_min);
            let text = deliverable_text(session.privacy.secret, live, &session.text);
            if !write_plain_copy(text, session.privacy.secret) {
                // The copy was already reported as done: say that it is not.
                append_crash_log("clipboard: a rotating copy could not be written, another program holds the clipboard");
                if let Some(app) = WATCHER_APP.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                    let _ = app.emit("clipboard-write-failed", ());
                }
            }
        }
        if !is_first {
            emit_active(&session.id, false);
        }
    }
}

// (Re-)claim ownership and promise CF_UNICODETEXT without delivering data yet; used for the
// first arm (is_first) and every re-arm after a render. Must run on the window thread (posted
// here, never called directly).
fn open_and_promise(hwnd: isize, is_first: bool, attempt: u32) {
    // A session that ended while this message was queued (a foreign copy, the
    // end message, the timeout) must not empty the clipboard it no longer owns.
    // One armed while the clipboard is being opened brings its own arm message.
    let Some(epoch) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|s| !s.ending).map(|s| s.epoch) else {
        return;
    };
    let opened = unsafe { OpenClipboard(hwnd) != 0 };
    if !opened {
        // A re-arm runs right after the pasting app's own render returned, while that app
        // may still hold the clipboard open, and a first arm can meet a clipboard manager
        // reading the copy before it: give it a moment before giving up.
        if let Some(delay) = open_retry_delay(attempt) {
            REARM_ATTEMPT.store(attempt + 1, Ordering::Release);
            REARM_FIRST.store(is_first, Ordering::Release);
            if unsafe { SetTimer(hwnd, TIMER_REARM, delay, 0) } != 0 {
                return;
            }
        }
        // Another app has the clipboard open: do not spin, end the session. On the first arm nothing
        // has reached the real clipboard yet, so fall back to a plain untracked write (as arm() does
        // when the watcher is not running). A failed re-arm keeps the text already delivered, but
        // must tell the UI the session is gone, or the tile badge stays "active".
        end_session_with_plain_write(epoch, is_first, is_first);
        return;
    }
    let live = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| (s.privacy.secret, s.epoch));
    let Some((secret, epoch)) = live else {
        // Ended while the clipboard was being opened: left open, it would block every program.
        unsafe { CloseClipboard() };
        return;
    };
    let promised;
    unsafe {
        OWN_EMPTY.store(true, Ordering::Release);
        EmptyClipboard();
        OWN_EMPTY.store(false, Ordering::Release);
        // A delayed-render promise has no data handle, so SetClipboardData returns NULL even when
        // it worked; whether the format is now listed on the just-emptied clipboard is the answer.
        SetClipboardData(CF_UNICODETEXT, 0);
        promised = IsClipboardFormatAvailable(CF_UNICODETEXT) != 0;
        if promised && secret {
            set_private_markers();
        }
        if promised {
            // A newer session may have taken over meanwhile; its own arm message marks it.
            if let Some(s) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_mut().filter(|s| s.epoch == epoch) {
                s.privacy.mark();
            }
        }
        CloseClipboard();
    }
    if !promised {
        // The clipboard was emptied but nothing is promised: a paste would yield nothing while the
        // tile says "active". End the session and leave the text there as a plain copy.
        end_session_with_plain_write(epoch, is_first, true);
        return;
    }
    let now = tick();
    let id = {
        let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        // A newer session has its own arm message, which starts its clock.
        let Some(session) = g.as_mut().filter(|s| s.epoch == epoch) else { return };
        session.armed_at = now;
        if is_first {
            session.session_start = now;
        }
        session.id.clone()
    };
    if is_first {
        emit_active(&id, true);
    }
}

// Answers WM_RENDERFORMAT: the pasting app already has the clipboard open,
// so this delivers directly (no Open/CloseClipboard) and returns at once. Whether that render
// was a real paste, and whether to keep tracking, is judged in a posted message (handle_judge),
// so the Db lock and the UI emit never run on the pasting app's clock.
fn handle_render_format() {
    // The last input is read before the clock: an event landing between the two reads would
    // otherwise be newer than "now", and the unsigned gap would wrap to a huge value.
    let last_input = last_input_tick();
    let now = tick();
    let self_read = SELF_READ.load(Ordering::Acquire);
    let has_app = WATCHER_APP.lock().unwrap_or_else(|e| e.into_inner()).is_some();

    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(session) = g.as_mut() else {
        drop(g);
        unsafe { set_unicode_text("") };
        return;
    };
    if session.privacy.secret && !vault_is_live(session.secret_timeout_min) {
        // The vault timed out since this text was decrypted: hand the paste
        // nothing, and end the session so no later render can leak it either.
        let id = session.id.clone();
        *g = None;
        drop(g);
        unsafe { set_unicode_text("") };
        emit_active(&id, false);
        return;
    }
    if !session.privacy.may_render() {
        drop(g);
        unsafe { set_unicode_text("") };
        return;
    }
    unsafe { set_unicode_text(&session.text) }; // must answer before anything else

    if session.ending || !has_app {
        // A force-ended session whose open failed: this render was the delivery it waited for.
        *g = None;
        return;
    }
    if session.session_start == 0 {
        // The promise of the session before this one was asked; the arm message of this one is
        // still queued and starts its clock, so there is nothing to judge yet.
        return;
    }
    let epoch = session.epoch;
    let id = session.id.clone();
    drop(g);
    *PENDING_JUDGE.lock().unwrap_or_else(|e| e.into_inner()) = Some(PasteJudge { epoch, now, self_read, last_input });
    let hwnd = WATCHER_HWND.load(Ordering::Acquire);
    if hwnd == 0 || unsafe { PostMessageW(hwnd, WM_APP_JUDGE, 0, 0) } == 0 {
        let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        if g.as_ref().is_some_and(|s| s.epoch == epoch) {
            *g = None;
            drop(g);
            emit_active(&id, false);
        }
    }
}

// The judgement of the last render: was it a real paste, and does the rotation go on. Runs
// from its own posted message. The session lock is not held across the Db work, so the next
// render never waits on it.
fn handle_judge(app: &AppHandle) {
    let Some(j) = PENDING_JUDGE.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    let (id, resolved, session_start, armed_at, last_paste, uncounted) = {
        let g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        let Some(s) = g.as_ref() else { return };
        if s.epoch != j.epoch || s.ending {
            return;
        }
        (s.id.clone(), s.resolved.clone(), s.session_start, s.armed_at, s.last_paste, s.uncounted_rearms)
    };
    let now = j.now;
    let mut next_text: Option<String> = None;
    let mut next_secret = false;
    let mut new_uncounted = uncounted;
    let mut rearm = false;
    let mut blocked = false;
    {
        let state = app.state::<Db>();
        let mut store = lock(&state);
        let cfg = super::auto_cfg();
        let timed_out = cfg.timeout_min != 0
            && now.wrapping_sub(session_start) >= cfg.timeout_min.saturating_mul(60_000);
        let counted = !timed_out
            && super::counts_as_paste(now, armed_at, last_paste, j.last_input, j.self_read, &cfg);
        if counted {
            // Only the rotation fields are cloned (a tile with a picture is large).
            let eligible = store.prompts.iter().find(|p| p.id == id)
                .filter(|p| super::auto_eligible(p, &store.settings))
                .map(super::rotation_core);
            // A prompt gone or turned off mid-session ends the session quietly.
            if let Some(p) = eligible {
                // A confidential entry is stored encrypted: decrypt it first, and
                // end the session when the vault locked meanwhile, so ciphertext
                // never becomes the next paste.
                let key = super::secret_session_key(super::secret_timeout_min(&store.settings));
                if let Some(plain) = super::revealed_prompt(&p, key.as_deref()) {
                    let (idx, _, raw) = super::rotation_next(&plain, &store.settings);
                    let next = resolved.get(idx).cloned().unwrap_or(raw);
                    super::rotation_advance(&p, &mut store.settings);
                    // Once per paste: collected, never a disk write per Ctrl+V.
                    super::save_settings_soon();
                    super::emit_rotation_changed(app, &p, &store.settings);
                    next_text = Some(next);
                    next_secret = p.secret;
                    new_uncounted = 0;
                    rearm = true;
                }
            }
        } else if !timed_out {
            new_uncounted += 1;
            if new_uncounted <= cfg.rearm_max {
                rearm = true;
            } else {
                blocked = true;
            }
        }
    }

    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(session) = g.as_mut() else { return };
    if session.epoch != j.epoch || session.ending {
        return; // a newer session or a force-end took over meanwhile
    }
    if rearm {
        if let Some(text) = next_text {
            session.privacy.raise(next_secret);
            session.text = text;
            session.last_paste = now;
        }
        session.uncounted_rearms = new_uncounted;
        drop(g);
        let hwnd = WATCHER_HWND.load(Ordering::Acquire);
        if hwnd != 0 {
            REARM_ATTEMPT.store(0, Ordering::Release);
            unsafe { PostMessageW(hwnd, WM_APP_REARM, 0, 0) };
        }
    } else {
        *g = None;
        drop(g);
        emit_active_to(app, &id, false);
        if blocked {
            #[derive(serde::Serialize, Clone)]
            struct RotationAutoBlocked {
                id: String,
            }
            let _ = app.emit("rotation-auto-blocked", RotationAutoBlocked { id });
        }
    }
}

// WM_RENDERALLFORMATS: Windows asking us to render everything we still owe
// before the owner window (or the whole process) goes away. Unlike RENDERFORMAT
// we must open the clipboard ourselves, and this never counts as a paste.
fn handle_render_all(hwnd: isize) {
    let session = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| (s.text.clone(), s.privacy, s.secret_timeout_min));
    let Some((text, privacy, timeout_min)) = session else { return };
    let live = !privacy.secret || vault_is_live(timeout_min);
    unsafe {
        if OpenClipboard(hwnd) != 0 {
            // The opt-out formats of the promise stay: the clipboard is not emptied here.
            set_unicode_text(privacy.hand_out(live, &text));
            CloseClipboard();
        }
    }
    let id = SESSION.lock().unwrap_or_else(|e| e.into_inner()).take().map(|s| s.id);
    if let Some(id) = id {
        emit_active(&id, false);
    }
}

// WM_DESTROYCLIPBOARD: someone else just called EmptyClipboard. Our own
// re-arm does that too, so OWN_EMPTY tells the two apart; only a real foreign
// takeover ends the session here.
fn handle_destroy_clipboard() {
    if OWN_EMPTY.load(Ordering::Acquire) {
        return;
    }
    let id = SESSION.lock().unwrap_or_else(|e| e.into_inner()).take().map(|s| s.id);
    if let Some(id) = id {
        emit_active(&id, false);
    }
}

// Force-end the session for `id` (the tile's Auto switch flipped off, or
// the prompt was deleted/edited out of eligibility) without waiting for a paste.
// Delivers the last armed text as real data. When the clipboard is busy the session stays,
// marked as ending, and the open is retried; a paste render arriving meanwhile delivers the
// text itself, so the promise already on the clipboard never answers with nothing.
fn handle_app_end(hwnd: isize, attempt: u32, asked: usize) {
    let (text, secret, timeout_min, id, epoch) = {
        let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = g.as_mut() else { return };
        if attempt == 0 {
            if session.epoch as usize != asked {
                return; // another copy started its own session before this message was read
            }
            session.ending = true;
        } else if !session.ending {
            return; // a newer session replaced the one this retry belonged to
        }
        (session.text.clone(), session.privacy.secret, session.secret_timeout_min, session.id.clone(), session.epoch)
    };
    if attempt == 0 {
        emit_active(&id, false);
    }
    let delivered = unsafe {
        if hwnd != 0 && OpenClipboard(hwnd) != 0 {
            OWN_EMPTY.store(true, Ordering::Release);
            EmptyClipboard();
            OWN_EMPTY.store(false, Ordering::Release);
            let live = !secret || vault_is_live(timeout_min);
            set_unicode_text(deliverable_text(secret, live, &text));
            if secret {
                set_private_markers();
            }
            CloseClipboard();
            true
        } else {
            false
        }
    };
    if delivered {
        let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        if g.as_ref().is_some_and(|s| s.epoch == epoch) {
            *g = None;
        }
    } else if let Some(delay) = open_retry_delay(attempt) {
        END_ATTEMPT.store(attempt + 1, Ordering::Release);
        unsafe { SetTimer(hwnd, TIMER_END, delay, 0) };
    }
    // Out of attempts: the session stays marked as ending, so a render still delivers its text.
}

// Called from the normal copy path (put_text) once a prompt is judged auto-eligible.
// `resolved` is the frontend's once-per-copy placeholder resolution; empty for a prompt
// without placeholders, where each render falls back to the raw rotation_next() text.
// False when the text did not reach the clipboard.
pub fn arm(id: &str, text: &str, resolved: Vec<String>, secret: bool, secret_timeout_min: u32) -> bool {
    note_own(text);
    let old_id = {
        let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        let old = g.take().map(|s| s.id);
        *g = Some(AutoSession {
            id: id.to_string(),
            resolved,
            text: text.to_string(),
            privacy: Privacy::new(secret),
            secret_timeout_min,
            armed_at: 0,
            session_start: 0,
            last_paste: 0,
            uncounted_rearms: 0,
            epoch: SESSION_EPOCH.fetch_add(1, Ordering::SeqCst) + 1,
            ending: false,
        });
        old
    };
    if let Some(old_id) = old_id {
        if old_id != id {
            emit_active(&old_id, false);
        }
    }
    let hwnd = WATCHER_HWND.load(Ordering::Acquire);
    if hwnd != 0 && unsafe { PostMessageW(hwnd, WM_APP_ARM, 0, 0) } != 0 {
        return true;
    }
    // The message window is not running, or takes no message any more: fall back to a normal,
    // untracked copy rather than silently dropping the text.
    *SESSION.lock().unwrap_or_else(|e| e.into_inner()) = None;
    write_plain_copy(text, secret)
}

// The tile menu / editor toggle flips Auto off, or the prompt no longer
// qualifies: end its session immediately if it is the one currently running.
pub fn end_if(id: &str) {
    post_end(SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|s| s.id == id).map(|s| s.epoch));
}

// The global rotatingPrompts/rotateAuto feature switch flipped off: end
// whatever session happens to be running, regardless of its id.
pub fn end_any() {
    post_end(SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.epoch));
}

// The message names the session it means, so it never ends one that started after it was sent.
fn post_end(epoch: Option<u64>) {
    let Some(epoch) = epoch else { return };
    let hwnd = WATCHER_HWND.load(Ordering::Acquire);
    if hwnd != 0 {
        unsafe { PostMessageW(hwnd, WM_APP_END, epoch as usize, 0) };
    }
}

// Hands a job to the worker without ever waiting. A job that cannot be handed over (no worker)
// is logged, never run on the caller's thread.
fn queue_job(job: Job) {
    let queued = WORKER.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|w| w.push(job).is_ok());
    if !queued {
        append_crash_log("clipboard inbox: a clipboard event was dropped, the background worker is not running");
    }
}

unsafe extern "system" fn wndproc(hwnd: isize, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_CLIPBOARDUPDATE => {
            if let Some(text) = read_inbox_candidate() {
                queue_job(Job::ClipUpdate(text));
            }
            0
        }
        WM_RENDERFORMAT => {
            let _ = std::panic::catch_unwind(handle_render_format);
            0
        }
        WM_RENDERALLFORMATS => {
            let _ = std::panic::catch_unwind(|| handle_render_all(hwnd));
            0
        }
        WM_DESTROYCLIPBOARD => {
            let _ = std::panic::catch_unwind(handle_destroy_clipboard);
            0
        }
        WM_APP_ARM => {
            // A retry still pending for the session this one replaces must not fire on it.
            KillTimer(hwnd, TIMER_REARM);
            KillTimer(hwnd, TIMER_END);
            let _ = std::panic::catch_unwind(|| open_and_promise(hwnd, true, 0));
            0
        }
        WM_APP_REARM => {
            // A session started meanwhile brings its own arm message, which must stay a first arm.
            KillTimer(hwnd, TIMER_REARM);
            let _ = std::panic::catch_unwind(|| open_and_promise(hwnd, false, REARM_ATTEMPT.load(Ordering::Acquire)));
            0
        }
        WM_APP_JUDGE => {
            queue_job(Job::Judge);
            0
        }
        WM_APP_END => {
            // A late message for an older session must not cancel the pending retry of a newer one.
            if SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.epoch as usize == w) {
                KillTimer(hwnd, TIMER_REARM);
                KillTimer(hwnd, TIMER_END);
            }
            let _ = std::panic::catch_unwind(|| handle_app_end(hwnd, 0, w));
            0
        }
        WM_TIMER => {
            if w == TIMER_REARM {
                KillTimer(hwnd, TIMER_REARM);
                let _ = std::panic::catch_unwind(|| open_and_promise(hwnd, REARM_FIRST.load(Ordering::Acquire), REARM_ATTEMPT.load(Ordering::Acquire)));
            } else if w == TIMER_END {
                KillTimer(hwnd, TIMER_END);
                let _ = std::panic::catch_unwind(|| handle_app_end(hwnd, END_ATTEMPT.load(Ordering::Acquire), 0));
            }
            0
        }
        WM_DESTROY => {
            *SESSION.lock().unwrap_or_else(|e| e.into_inner()) = None; // safety net
            RemoveClipboardFormatListener(hwnd);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

pub fn start(app: AppHandle) {
    let mut g = WATCHER.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_some() {
        return; // already running
    }
    WATCHER_STOP.store(false, Ordering::Release);
    // The worker owns its handle: stop() clears WATCHER_APP, and what is still queued then must
    // still find an app to run with.
    let job_app = app.clone();
    *WATCHER_APP.lock().unwrap_or_else(|e| e.into_inner()) = Some(app);
    match WorkQueue::spawn("psclip-worker", move |job| match job {
        Job::ClipUpdate(text) => on_clipboard_update(&job_app, &text),
        Job::Judge => handle_judge(&job_app),
    }) {
        Ok(w) => *WORKER.lock().unwrap_or_else(|e| e.into_inner()) = Some(w),
        Err(e) => append_crash_log(&format!("clipboard inbox: the background worker could not start: {e}")),
    }
    let handle = std::thread::spawn(|| unsafe {
        let class = crate::win_windows::to_wide_nul(crate::brand::WINDOW_CLASS);
        let name = crate::win_windows::to_wide_nul("psclip");
        let wc = WndClassW {
            style: 0,
            wndproc: Some(wndproc),
            cls_extra: 0,
            wnd_extra: 0,
            hinstance: 0,
            hicon: 0,
            hcursor: 0,
            hbr: 0,
            menu: std::ptr::null(),
            class_name: class.as_ptr(),
        };
        RegisterClassW(&wc); // ok if already registered from a previous cycle
        let hwnd = CreateWindowExW(0, class.as_ptr(), name.as_ptr(), 0, 0, 0, 0, 0, HWND_MESSAGE, 0, 0, std::ptr::null());
        if hwnd == 0 {
            append_crash_log("clipboard inbox: could not create the message window, nothing is recorded and rotating copies stay plain this run");
            return;
        }
        if AddClipboardFormatListener(hwnd) == 0 {
            // The window still serves a promised paste; only foreign copies go unseen.
            append_crash_log("clipboard inbox: could not register the clipboard format listener, copies will not be recorded this run");
        }
        WATCHER_HWND.store(hwnd, Ordering::Release);
        // stop() may have fired before the window existed (its PostMessage would
        // have been lost): tear down now instead of blocking on GetMessageW forever.
        if WATCHER_STOP.load(Ordering::Acquire) {
            RemoveClipboardFormatListener(hwnd);
            DestroyWindow(hwnd);
            WATCHER_HWND.store(0, Ordering::Release);
            return;
        }
        let mut msg: Msg = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    *g = Some(handle);
}

pub fn stop() {
    // Signal first: a thread still starting up will see this right after it
    // publishes its hwnd and exit on its own (see start()).
    WATCHER_STOP.store(true, Ordering::Release);
    let hwnd = WATCHER_HWND.swap(0, Ordering::AcqRel);
    if hwnd != 0 {
        // WM_CLOSE -> DefWindowProc destroys -> WM_DESTROY -> PostQuitMessage.
        unsafe { PostMessageW(hwnd, 0x0010, 0, 0); }
    }
    if let Some(h) = WATCHER.lock().unwrap_or_else(|e| e.into_inner()).take() {
        // Bounded: the window thread may sit in a call another program answers.
        let _ = crate::bg_ops::join_bounded(h, std::time::Duration::from_secs(2));
    }
    // Dropped after the window is gone: what is still queued runs to its end, then the thread ends.
    *WORKER.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *WATCHER_APP.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

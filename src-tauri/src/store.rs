use super::*;
use std::time::Instant;

// SQLite store: one row per prompt (ordered), settings as a single JSON row. The legacy
// JSON files are imported once on upgrade; after that the database is the only store.


#[path = "store_data_dir_lock.rs"]
mod data_dir_lock;
pub(crate) use data_dir_lock::*;

// Each command and its generated macros are re-exported by name: a glob cannot carry them,
// and the handler list in lib.rs names commands as `store::<command>`.
pub(crate) use data_dir_lock::{
    data_dir_lock_status, __cmd__data_dir_lock_status, __tauri_command_name_data_dir_lock_status,
    path_sync_folder_hint, __cmd__path_sync_folder_hint, __tauri_command_name_path_sync_folder_hint,
    current_data_dir_sync_hint, __cmd__current_data_dir_sync_hint, __tauri_command_name_current_data_dir_sync_hint,
};

#[path = "store_db.rs"]
mod db;
pub(crate) use db::*;

#[path = "store_stats.rs"]
mod stats;
pub(crate) use stats::*;

#[path = "store_versions.rs"]
mod versions;
pub(crate) use versions::*;

#[path = "store_persist.rs"]
mod persist_mod;
pub(crate) use persist_mod::*;

#[path = "store_rowchange.rs"]
mod rowchange;
pub(crate) use rowchange::*;

#[path = "store_save.rs"]
mod save;
pub(crate) use save::*;

#[path = "store_upgrade.rs"]
mod upgrade;
pub(crate) use upgrade::*;

#[path = "store_load.rs"]
mod load;
pub(crate) use load::*;

pub(crate) use load::{prompts_lock_status, __cmd__prompts_lock_status, __tauri_command_name_prompts_lock_status};

#[path = "store_rowkey.rs"]
mod rowkey;
pub(crate) use rowkey::*;
// At-rest encryption (DPAPI, per user): only the same Windows account can decrypt. Falls
// back to plaintext if DPAPI is unavailable so data is never lost; legacy plaintext rows
// are re-encrypted on the next save.
pub(crate) const ENC_PREFIX: &str = "enc:v1:";
// A NUL byte never occurs in typed or pasted text, so it escapes plaintext that itself
// starts with ENC_PREFIX (or this marker). dec_str can then tell it from real ciphertext
// instead of erasing it as corrupt.
pub(crate) const PLAINTEXT_ESCAPE: &str = "\u{0}";

// True for a value written by either sealing form (per-value DPAPI `enc:v1:` or row-key
// `enc:v2:`). Readers that only need to know "was this stored sealed" use it.
pub(crate) fn is_sealed(stored: &str) -> bool {
    stored.starts_with(ENC_PREFIX) || stored.starts_with(ENC_PREFIX_V2)
}

// Whether every write this run went out sealed. Flipped once, by the plaintext fallback in
// enc_str, and never flipped back: a row written in plaintext stays that way until its
// content is rewritten, so clearing the flag on a later success would hide it. The window
// reads it through store_sealed and listens for store-unsealed.
pub(crate) static STORE_SEALED: AtomicBool = AtomicBool::new(true);
// Set once the app handle exists. A closure rather than the AppHandle: enc_str is linked
// into the unit-test binary, and a direct emit would pull the webview event path into it,
// which then fails to load. The emit lives in the closure built in run().
pub(crate) type SealNotifier = Arc<dyn Fn() + Send + Sync>;
pub(crate) static SEAL_NOTIFY: Mutex<Option<SealNotifier>> = Mutex::new(None);

// Encrypt a JSON string for storage (prefix + base64 ciphertext). A DPAPI failure falls
// back to plaintext rather than refusing the write, which would mean data loss. It is
// logged and announced once per run, so a broken profile never downgrades the store
// silently.
// Test-only: forces the plaintext fallback. Thread-local because tests run on separate
// threads and a global would push other tests into the fallback too.
#[cfg(test)]
thread_local! {
    pub(crate) static FORCE_PLAINTEXT_FALLBACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn enc_str(plain: &str) -> String {
    #[cfg(windows)]
    {
        #[cfg(test)]
        let dpapi_ok = !FORCE_PLAINTEXT_FALLBACK.with(|f| f.get());
        #[cfg(not(test))]
        let dpapi_ok = true;
        if dpapi_ok {
            if let Some(ct) = store_crypt::protect(plain.as_bytes()) {
                return format!("{}{}", ENC_PREFIX, base64_encode(&ct));
            }
        }
        if STORE_SEALED.swap(false, Ordering::Relaxed) {
            append_crash_log(
                "DPAPI encryption unavailable - stored data is being written UNENCRYPTED. \
                 Check the Windows user profile; a repaired profile re-seals on the next save.",
            );
            // Cloned out of the lock so the notification does not hold the mutex across a webview
            // round trip.
            let notify = SEAL_NOTIFY.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Some(notify) = notify {
                notify();
            }
        }
    }
    if is_sealed(plain) || plain.starts_with(PLAINTEXT_ESCAPE) {
        return format!("{PLAINTEXT_ESCAPE}{plain}");
    }
    plain.to_string()
}

// True while everything on disk is sealed; false once a write fell back to plaintext this
// run.
#[tauri::command]
pub(crate) fn store_sealed() -> bool {
    STORE_SEALED.load(Ordering::Relaxed)
}

// Copy of settings.minimize_to_tray for the window-close handler, which runs on the
// event-loop thread and must not wait for the store lock. Refreshed on every settings load
// and write.
pub(crate) static MINIMIZE_TO_TRAY: AtomicBool = AtomicBool::new(true);

// The clipboard watcher's opt-in is mirrored at the same moments, for the same reason.
pub(crate) fn mirror_minimize_to_tray(settings: &Settings) {
    MINIMIZE_TO_TRAY.store(settings.minimize_to_tray, Ordering::Relaxed);
    crate::clipwatch::mirror_enabled(settings);
}

// Set at load_store() when the settings row was present but unreadable (query error,
// decrypt failure, corrupt JSON); a fresh install does not set it. While true,
// write_settings_outcome refuses to rewrite the row, since the in-memory defaults would
// overwrite it. Process-global because every settings write funnels through functions
// that have no &Store.
pub(crate) static SETTINGS_LOCKED: AtomicBool = AtomicBool::new(false);

#[tauri::command]
pub(crate) fn settings_locked() -> bool {
    SETTINGS_LOCKED.load(Ordering::Relaxed)
}

// Which kinds of data the database refused to take (see persist_report). The window reads it
// at startup, because a write that failed before it was listening is only visible here, and
// gets later changes through the persist-failed and persist-recovered events.
#[tauri::command]
pub(crate) fn persist_failures() -> Vec<String> {
    persist_failures_now()
}

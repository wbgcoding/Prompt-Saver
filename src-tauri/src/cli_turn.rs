// ---------- One writing command at a time ----------
//
// The data-folder lock keeps other machines out, not a second process of this one: a lock that
// names this host is free to take. Two standalone commands would each load the store, and the
// later write would undo the earlier one. A named mutex per user and data folder, taken before
// the store is loaded and held until the command is done, puts them in a row.

use std::path::Path;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

pub(crate) const WRITE_TURN_WAIT: Duration = Duration::from_secs(30);

// Released on the thread that took it, which `!Send` (the raw handle) guarantees.
pub(crate) struct WriteTurn(HANDLE);

impl Drop for WriteTurn {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

// Global: the same account can run commands from two sessions. FNV-1a, so that every build
// derives the same name for the same folder.
fn write_turn_name(dir: &Path) -> String {
    let full = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let folder = full
        .to_string_lossy()
        .to_lowercase()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    let user = crate::cli::current_user_sid_string().unwrap_or_default();
    format!(r"Global\{}-{user}-write-{folder:016x}", crate::brand::IDENTIFIER)
}

// None when another process kept the turn for the whole wait, or the mutex cannot be had.
pub(crate) fn take_write_turn(dir: &Path, wait: Duration) -> Option<WriteTurn> {
    let name = crate::win_windows::to_wide_nul(&write_turn_name(dir));
    unsafe {
        let handle = CreateMutexW(None, false, windows::core::PCWSTR(name.as_ptr())).ok()?;
        let waited = WaitForSingleObject(handle, u32::try_from(wait.as_millis()).unwrap_or(u32::MAX - 1));
        // Abandoned: the holder ended without releasing, the turn is ours.
        if waited == WAIT_OBJECT_0 || waited == WAIT_ABANDONED {
            Some(WriteTurn(handle))
        } else {
            let _ = CloseHandle(handle);
            None
        }
    }
}

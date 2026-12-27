use super::*;

// The snip preview file and the sweeps of stale temp files left behind by exports and editors.

// The snip preview JPEG is written to a temp file and shown via the asset
// protocol: far quicker than passing a multi-MB base64 data URL through IPC and
// decoding it in the overlay. A rotating name avoids any stale webview cache.
pub(crate) static SNIP_PREVIEW_SEQ: AtomicU64 = AtomicU64::new(0);
pub(crate) static SNIP_PREVIEW_FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

// The process id keeps a second running instance from writing or deleting this one's preview.
pub(crate) fn snip_preview_name(pid: u32, seq: u64) -> String {
    format!("{}-snip-{}-{}.jpg", brand::TEMP_PREFIX, pid, seq)
}

// None when the file could not be written or when the session `gen` belongs to is
// gone: a stale encode must never replace (and delete) the newer session's preview.
pub(crate) fn write_snip_preview(jpeg: &[u8], gen: u64) -> Option<String> {
    let seq = SNIP_PREVIEW_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(snip_preview_name(std::process::id(), seq));
    let mut slot = SNIP_PREVIEW_FILE.lock().unwrap_or_else(|e| e.into_inner());
    if SNIP_GEN.load(Ordering::SeqCst) != gen {
        return None;
    }
    fs::write(&path, jpeg).ok()?;
    if let Some(old) = slot.replace(path.clone()) {
        let _ = fs::remove_file(old);
    }
    Some(path.to_string_lossy().into_owned())
}

// Leftovers from a crash mid-session sit in the OS temp dir and nothing else cleans them:
// the snip preview only deletes its own in-memory-tracked predecessor, and an update cut off
// halfway leaves its staging folder. Swept at startup and then slowly.
// A snip preview lives minutes, so anything older than this was abandoned, while a file
// another running instance (PROMPT_SAVER_ALLOW_MULTI) uses is far younger.
pub(crate) const STALE_TEMP_FILE_AGE: Duration = Duration::from_secs(3600);
// How often the sweep repeats while the app keeps running.
pub(crate) const STALE_TEMP_SWEEP_SECS: u64 = 6 * 3600;

pub(crate) fn sweep_stale_temp_files() {
    sweep_stale_temp_files_in(&std::env::temp_dir());
}

// Earlier versions unpacked a pdfium-<version>.dll (about 7 MB each) into the per-user app folder
// and into the temp subfolder; PDF previews now use the system renderer, so those copies are
// orphans. Once per start, best effort: only files named pdfium-*.dll directly in those two
// folders are removed, nothing deeper and nothing else.
pub(crate) fn remove_old_pdfium_copies() {
    if let Some(dir) = local_app_dir() {
        remove_old_pdfium_copies_in(&dir);
    }
    remove_old_pdfium_copies_in(&std::env::temp_dir().join(brand::TEMP_DIR));
}

pub(crate) fn remove_old_pdfium_copies_in(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        // file_type() does not follow a link, so a link named like a copy is never followed.
        let is_file = entry.file_type().is_ok_and(|t| t.is_file());
        if is_file && name.starts_with("pdfium-") && name.ends_with(".dll") {
            log_err("remove old pdfium copy", fs::remove_file(entry.path()));
        }
    }
}

// The sweep over an explicit temp root, so a test can point it at a folder of
// its own instead of the shared one.
pub(crate) fn sweep_stale_temp_files_in(dir: &Path) {
    // This process's own live preview is exempt whatever its age: a modal can legitimately stay
    // open past the stale age.
    let live_preview = SNIP_PREVIEW_FILE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let snip_prefix = format!("{}-snip-", brand::TEMP_PREFIX);
    let update_prefix = format!("{}-update-", brand::SLUG);
    // Each holds a staged ~8 MB MicrosoftEdgeWebview2Setup.exe that nothing else deletes.
    let wv2_prefix = format!("{}-wv2-", brand::SLUG);
    let is_stale = |e: &fs::DirEntry| {
        e.metadata()
            .and_then(|m| m.modified())
            .and_then(|t| SystemTime::now().duration_since(t).map_err(std::io::Error::other))
            .is_ok_and(|age| age >= STALE_TEMP_FILE_AGE)
    };
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with(&snip_prefix) && name.ends_with(".jpg") {
                if is_stale(&e) && live_preview.as_deref() != Some(e.path().as_path()) {
                    let _ = fs::remove_file(e.path());
                }
            } else if (name.starts_with(&update_prefix) || name.starts_with(&wv2_prefix)) && is_stale(&e) {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }

    // OCR leftovers (crop/page image, install-result json) live one level down in the app's
    // TEMP_DIR subfolder.
    let ocr_dir = dir.join(brand::TEMP_DIR);
    // Voice dictation leftovers (install/listing results, scripts, DISM logs) live in the same
    // folder.
    let ocr_prefix = format!("{}-ocr-", brand::TEMP_PREFIX);
    let voice_prefix = format!("{}-voice-", brand::TEMP_PREFIX);
    // Working copies of a file opened for editing from outside the app (never the original),
    // one directory per open. The editor never deletes them when it closes.
    let openedit_prefix = format!("{}-openedit-", brand::TEMP_PREFIX);
    // Still frames cut out of a video land in the same folder; a crash or kill
    // mid-extraction leaves the frame behind.
    let still_prefix = format!("{}-still-", brand::TEMP_PREFIX);
    // One pass over the folder for all four kinds; the prefixes never overlap.
    if let Ok(entries) = fs::read_dir(&ocr_dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let is_ours = name.starts_with(&ocr_prefix) || name.starts_with(&voice_prefix);
            let is_ocr_png = is_ours && name.ends_with(".png");
            // Result files of the two elevated PowerShell runs (install, list), the unfinished
            // temp of a listing result, and the DISM log.
            let is_elevated_leftover = is_ours && (name.ends_with(".json") || name.ends_with(".json.tmp") || name.ends_with(".ps1") || name.ends_with(".log"));
            if (is_ocr_png || is_elevated_leftover) && is_stale(&e) {
                let _ = fs::remove_file(e.path());
            } else if name.starts_with(&openedit_prefix) && is_stale(&e) && !openedit_dir_in_use(&name, entry_age(&e)) {
                let _ = fs::remove_dir_all(e.path());
            } else if name.starts_with(&still_prefix) && e.path().is_file() && is_stale(&e) {
                let _ = fs::remove_file(e.path());
            }
        }
    }

    // Each (recording, thumbnail count) pair gets its own cache subdirectory that nothing
    // revisits once the recording is gone, renamed or re-encoded. The flat-file loop above
    // never matches directories.
    let thumb_dir = ocr_dir.join("video-thumbs");
    if let Ok(entries) = fs::read_dir(&thumb_dir) {
        for e in entries.flatten() {
            if is_stale(&e) {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }

    // Posters of the media manager are flat files named by a hash of the source and its time;
    // a poster nobody asked for lately belongs to a file that is gone or was replaced.
    if let Ok(entries) = fs::read_dir(ocr_dir.join("media-posters")) {
        for e in entries.flatten() {
            if e.path().is_file() && is_stale(&e) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

// A working copy folder ends in the id of the process that opened it. The folder's own time is
// set once at copy time, so an edit that runs for hours looks stale: while that process lives
// (this one included) the copy is in use and stays. Past a hard cap it goes anyway, since a
// recycled process id of an unrelated program would otherwise keep it for good.
pub(crate) const OPENEDIT_HARD_CAP: Duration = Duration::from_secs(7 * 24 * 3600);

pub(crate) fn openedit_dir_in_use(name: &str, age: Option<Duration>) -> bool {
    if age.is_some_and(|a| a >= OPENEDIT_HARD_CAP) {
        return false;
    }
    name.rsplit('-').next().and_then(|p| p.parse::<u32>().ok()).is_some_and(|pid| pid == std::process::id() || pid_is_alive(pid))
}

fn entry_age(e: &fs::DirEntry) -> Option<Duration> {
    e.metadata().and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok())
}

// Orderly exit: drop this process's own scratch files right away instead of
// leaving them for the age-based sweep. Only names carrying this pid are touched
// (working copies opened for editing, still frames), so a second running
// instance keeps its own files.
pub(crate) fn remove_own_temp_leftovers_in(temp_root: &Path, pid: u32) {
    let dir = temp_root.join(brand::TEMP_DIR);
    let openedit_prefix = format!("{}-openedit-", brand::TEMP_PREFIX);
    let openedit_suffix = format!("-{pid}");
    let still_prefix = format!("{}-still-{pid}-", brand::TEMP_PREFIX);
    let Ok(entries) = fs::read_dir(&dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with(&openedit_prefix) && name.ends_with(&openedit_suffix) && e.path().is_dir() {
            let _ = fs::remove_dir_all(e.path());
        } else if name.starts_with(&still_prefix) && e.path().is_file() {
            let _ = fs::remove_file(e.path());
        }
    }
}

pub(crate) fn remove_own_temp_leftovers() {
    remove_snip_preview();
    remove_own_temp_leftovers_in(&std::env::temp_dir(), std::process::id());
}

// The "Copy to clipboard" export's throwaway files, in the same TEMP_DIR subfolder.
// Separate from sweep_stale_temp_files because its max age (CLIP_EXPORT_TTL_SECS) differs
// from STALE_TEMP_FILE_AGE. Returns (count, bytes) removed, so the temporary-exports
// cleanup button can report what it did.
pub(crate) fn sweep_clip_export_temp(age: Duration) -> (u32, u64) {
    sweep_clip_export_temp_in(&std::env::temp_dir().join(brand::TEMP_DIR), age)
}

// Same sweep over an explicit app temp folder (a test's own, not the shared one).
pub(crate) fn sweep_clip_export_temp_in(dir: &Path, age: Duration) -> (u32, u64) {
    let prefix = format!("{}-clipexport-", brand::TEMP_PREFIX);
    let Ok(entries) = fs::read_dir(dir) else { return (0, 0) };
    let mut count = 0u32;
    let mut bytes = 0u64;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with(&prefix) {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        let stale = meta
            .modified()
            .and_then(|t| SystemTime::now().duration_since(t).map_err(std::io::Error::other))
            .is_ok_and(|a| a >= age);
        if stale {
            let size = meta.len();
            if fs::remove_file(e.path()).is_ok() {
                count += 1;
                bytes += size;
            }
        }
    }
    (count, bytes)
}

// Amount readout for the folder sweep_clip_export_temp cleans: every -clipexport- file
// regardless of age.
pub(crate) fn clip_export_temp_stats() -> (u64, u64) {
    clip_export_temp_stats_in(&std::env::temp_dir().join(brand::TEMP_DIR))
}

// Same count over an explicit app temp folder (a test's own, not the shared one).
pub(crate) fn clip_export_temp_stats_in(dir: &Path) -> (u64, u64) {
    let prefix = format!("{}-clipexport-", brand::TEMP_PREFIX);
    let Ok(entries) = fs::read_dir(dir) else { return (0, 0) };
    let mut count = 0u64;
    let mut bytes = 0u64;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with(&prefix) {
            continue;
        }
        if let Ok(meta) = e.metadata() {
            count += 1;
            bytes += meta.len();
        }
    }
    (count, bytes)
}

// How long a throwaway clip-export file survives before the sweep removes it.
pub(crate) const CLIP_EXPORT_TTL_SECS: u64 = 60 * 60;

// The temporary-exports row's on-demand trigger.
#[tauri::command(async)]
pub(crate) fn sweep_clip_export_temp_now() -> (u32, u64) {
    sweep_clip_export_temp(clip_export_ttl())
}

pub(crate) fn clip_export_ttl() -> Duration {
    Duration::from_secs(CLIP_EXPORT_TTL_SECS)
}

// How often the clip-export sweep re-checks: finer than STALE_TEMP_SWEEP_SECS.
pub(crate) const CLIP_EXPORT_SWEEP_SECS: u64 = 5 * 60;

pub(crate) fn remove_snip_preview() {
    if let Some(p) = SNIP_PREVIEW_FILE.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = fs::remove_file(p);
    }
}

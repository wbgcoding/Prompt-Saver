use super::*;

#[path = "md_sync_health.rs"]
mod health;
pub(crate) use health::*;

#[path = "md_sync_format.rs"]
mod format;
pub(crate) use format::*;

#[path = "md_sync_apply.rs"]
mod apply;
pub(crate) use apply::*;

#[path = "md_sync_state.rs"]
mod state;
pub(crate) use state::*;

#[path = "md_sync_tombs.rs"]
mod tombs;
pub(crate) use tombs::*;

#[path = "md_sync_folder.rs"]
mod folder;
pub(crate) use folder::*;

#[path = "md_sync_write.rs"]
mod write;
pub(crate) use write::*;

#[path = "md_sync_poll.rs"]
mod poll;
pub(crate) use poll::*;

#[path = "md_sync_activate.rs"]
mod activate;
pub(crate) use activate::*;

// Prompt folders as Markdown (opt-in expert feature, default off). A text-only prompt
// (attached files, images and icons stay DB-only) round-trips through one <id>.md in a
// chosen folder (default <data dir>/<slug>-sync). The id is the filename, so renaming a
// prompt never orphans its file. Hooked at save_prompts(), the single choke point for
// prompt mutations, so no individual command needs to know about it.
//
// Simplified on purpose: polling (SYNC_POLL_SECS) instead of a file watcher; no per-view
// position sync (an imported prompt lands in the first free cell of the active view); no
// hotkey sync (it has its own conflict invariants); conflicts resolve as "whichever side
// changed since the last successful sync wins this cycle, the other is retried next".
// Worst case a change waits one poll interval. Several instances sharing one folder are
// exercised by the two-instance rig in tests/md_sync_multi_common.rs and the md_sync_* files (crashes, clock skew, locks,
// deletes, renames).
pub(crate) const SYNC_POLL_SECS: u64 = 5;

// A lock is held only around one small file write, so 15 s is far past any real one. The
// age is not tied to the poll interval: staleness also checks whether the writing process
// is alive, so a slow write by a running instance is never stolen, and a crashed
// instance's lock is picked up as soon as the age passes.
pub(crate) const SYNC_LOCK_STALE_SECS: u64 = 15;
/// How often a failed background write is tried again before it waits for the next save.
pub(crate) const SYNC_WRITE_RETRIES: u32 = 3;
/// How long a queued write waits for the first read of the folder (SyncState.booting) before it
/// counts its refusals as failures like any other.
pub(crate) const SYNC_BOOT_WAIT_SECS: u64 = 120;
/// A lock written by another computer is judged by time alone, and given longer: its clock and
/// the folder's sharing delay can disagree with ours by a good deal.
pub(crate) const SYNC_LOCK_FOREIGN_STALE_SECS: u64 = 60;

// After this many consecutive failed rounds (unreachable folder, unmounted share) the poll
// pauses, says so once, and retries only every SYNC_PAUSED_FACTOR intervals.
pub(crate) const SYNC_FAIL_MAX: u32 = 5;
/// A tombstone (`<id>.deleted`, the delete time as text) stays this long. Every instance that
/// opens the folder within that time learns about the delete; one that comes back later than
/// that finds the file gone and, holding a copy, writes it again.
pub(crate) const SYNC_TOMB_SECS: u64 = 30 * 86400;
pub(crate) const SYNC_PAUSED_FACTOR: u64 = 10;

pub(crate) fn sync_enabled(settings: &Settings) -> bool {
    settings.ui_flags.get("promptSync").copied().unwrap_or(false)
}

// The shipped folder, built from the brand slug rather than written out: the name
// lives in exactly one place, and a fork gets its own folder without a code change.
pub(crate) fn sync_dir_leaf(slug: &str) -> String {
    format!("{slug}-sync")
}

pub(crate) fn sync_default_dir(app: &AppHandle) -> PathBuf {
    data_dir(app).join(sync_dir_leaf(brand::SLUG))
}

pub(crate) fn sync_dir_path(app: &AppHandle, settings: &Settings) -> PathBuf {
    let custom = settings.ui_texts.get("syncDir").cloned().unwrap_or_default();
    let resolved = if custom.is_empty() { sync_default_dir(app) } else { PathBuf::from(custom) };
    // Recorded for `append_crash_log`'s scrubbing, see `LAST_KNOWN_SYNC_DIR`.
    *LAST_KNOWN_SYNC_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(resolved.clone());
    resolved
}

// A media prompt syncs only as a reference: the file/icon headers carry the picked paths,
// so name, colour, tags, notes and placement stay in step across machines while the paths
// must resolve there. Embedded binary data (a pasted screenshot in Prompt.image) is never
// written; apply_md_to_prompt overwrites only the fields the header carries, so it
// survives.
// A prompt whose id is not a plain, filename-safe token stays out: the id becomes the file
// name and ids can arrive from an imported backup.
// A confidential entry is always left out, never written encrypted: the sync folder is
// plain text with no dialog to ask. An entry marked confidential later drops out of
// `wanted` like a deleted prompt, so sync_sweep_orphans removes its stale plaintext file.
pub(crate) fn sync_eligible(p: &Prompt) -> bool {
    sync_safe_id(&p.id) && !p.secret
}

// The note's first line, which is also how this folder's own file is recognised
// again later (a note from an older version still counts as ours).
pub(crate) fn sync_agents_md_head() -> String {
    format!("# {} sync folder", brand::DISPLAY_NAME)
}

// Written into the user's own folder, so it obeys the fork rule like every other
// visible text: the product name and the word for what it stores both come from
// the brand, never from a literal here.
pub(crate) fn sync_agents_md() -> String {
    let head = sync_agents_md_head();
    let app = brand::DISPLAY_NAME;
    let item = brand::ITEM;
    let marker = SYNC_FOLDER_ID_FILE;
    format!(
        "{head}

Each `<id>.md` file here mirrors one {item}: a short header (`name`, `color`, `tags`,
`notes`) between two `---` lines, then the {item}'s text below. A {item} that carries a
file, an icon or a PDF page lists those as paths in the header - the files themselves
stay where they are.

Edit the text (or a header field) and save - {app} checks this folder every
few seconds and picks up the change. A file is read once it has stopped changing,
so an edit can take one extra round to arrive.

Do not rename a file; the filename is the {item}'s permanent id. A renamed file
arrives as a NEW {item} and the original is written back out under its own name,
so you end up with two.

Deleting a file here does not delete the {item}: it is written again from the app.
Delete the {item} in the app and its file goes with it. Anything in this folder
that {app} did not write itself is never changed and never deleted.

While a file is being written, a matching `<file>.md.lock` may briefly appear next
to it - leave it alone, it clears itself within seconds. If one lingers (e.g. after
a crash), it is safe to delete by hand. A `<id>.conflict-<number>.md` is a copy
{app} kept because the file and the {item} had both changed; nothing is lost, and
the file is yours to keep or delete.

Leave the `<id>.deleted` files and `{marker}` where they are: the first tell
your other computers that a {item} was deleted (removing one can bring it back, and
{app} clears them itself after a while), the second tells {app} which folder this is.
"
    )
}

pub(crate) fn sync_write_agents_md(dir: &Path) {
    let path = dir.join("AGENTS.md");
    if !path.exists() {
        log_err("md_sync write path", fs::write(&path, sync_agents_md()));
    }
}

// Letting go of the old folder. The sync folder belongs to the user and deleting one is the
// most one-way thing this feature does, so it refuses rather than guesses: only files this
// app wrote, in one folder, never in sub-folders, never by pattern, and the folder itself
// only if it ends up empty.
#[derive(Default)]
pub(crate) struct SyncDirScan {
    /// Files this app wrote and may therefore remove.
    pub(crate) ours: Vec<PathBuf>,
    /// Everything else, in the order found. One of these aborts a delete.
    pub(crate) foreign: Vec<String>,
}

pub(crate) fn sync_dir_scan(dir: &Path) -> SyncDirScan {
    let mut scan = SyncDirScan::default();
    let Ok(entries) = fs::read_dir(dir) else { return scan };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let path = e.path();
        // A sub-folder is never ours: this feature writes flat files and nothing
        // else, and a folder would need a recursive delete to go away at all.
        if path.is_dir() {
            scan.foreign.push(format!("{name}\\"));
            continue;
        }
        let ours = if name == SYNC_FOLDER_ID_FILE {
            sync_folder_id_read(&path).is_some()
        } else if name == "AGENTS.md" {
            // Only the note this feature writes itself, recognised by its first line
            // rather than by the whole text, so a note written by an older version is
            // still ours. Once the user has rewritten it, it is their text and stays.
            fs::read_to_string(&path).is_ok_and(|c| c.starts_with(&sync_agents_md_head()))
        } else if let Some(stem) = name.strip_suffix(".md") {
            // Only a file this process wrote or read back for a prompt of the library:
            // another machine's new file or a hand-made one carries our header too,
            // is not in the new folder, and would be lost with the old one.
            // The app must also have read it in its present state: after the switch nothing
            // polls this folder any more, so an edit made since would be deleted unseen.
            let known = sync_known_lock().contains(&sync_seen_key(&path));
            let read_as_is = sync_seen_lock().get(&sync_seen_key(&path)).is_some_and(|s| s.handled && sync_stamp_of(&path) == Some(s.stamp));
            sync_safe_id(stem)
                && known
                && read_as_is
                && read_text_capped(&path, MAX_SYNC_MD_BYTES)
                    .and_then(|c| parse_frontmatter(&c))
                    .is_some_and(|(fields, _)| md_is_ours(&fields))
        } else if let Some(rest) = name.strip_suffix(".md.lock") {
            sync_safe_id(rest) // our own write lock, cleared by whoever holds it
        } else if let Some((rest, _)) = name.split_once(".md.lock.claim-") {
            sync_safe_id(rest) // a takeover claim left by a computer that stopped midway
        } else if let Some((rest, _)) = name.split_once(".md.lock.probe-") {
            sync_safe_id(rest) // a folder-permission probe whose removal failed or never ran
        } else if let Some(rest) = name.strip_suffix(".deleted") {
            sync_safe_id(rest) && sync_tomb_read(&path).is_some_and(|c| c.parse::<u64>().is_ok()) // a delete marker: only a time
        } else {
            // Deliberately NOT the `.tmp` half of an interrupted write of ours: a
            // file called "notes.tmp" could just as easily be the user's own, and
            // guessing wrong here deletes something nobody can get back. A leftover
            // temp file stops the delete and is named, like any other stranger.
            false
        };
        if ours {
            scan.ours.push(path);
        } else {
            scan.foreign.push(name);
        }
    }
    scan
}

// Refuses a path that is not a plain, existing folder of its own. The caller
// already only ever passes the folder the app itself is syncing to; this is the
// second lock on the door, not the first.
pub(crate) fn sync_dir_is_deletable(dir: &Path, data: &Path) -> Result<(), String> {
    if !dir.is_absolute() || dir.parent().is_none() {
        return Err("not a folder that can be removed".into());
    }
    if !dir.is_dir() {
        return Err("the folder is no longer there".into());
    }
    if dir == data || data.starts_with(dir) {
        return Err("this folder holds the app's own data".into());
    }
    Ok(())
}

// Returns how many files were removed, or a plain-language reason it did not
// touch anything. Never partially deletes on a refusal: the scan decides first.
pub(crate) fn sync_delete_dir(dir: &Path, data: &Path) -> Result<usize, String> {
    sync_dir_is_deletable(dir, data)?;
    let scan = sync_dir_scan(dir);
    if !scan.foreign.is_empty() {
        let shown: Vec<String> = scan.foreign.iter().take(5).cloned().collect();
        let more = scan.foreign.len().saturating_sub(shown.len());
        let list = shown.join(", ");
        // A code with a payload (file names, how many more): the settings dialog formats it,
        // since a bare sentence here would show up as the generic error text.
        return Err(format!("sync-foreign-files:{list}|{more}"));
    }
    let mut removed = 0usize;
    for path in &scan.ours {
        if fs::remove_file(path).is_ok() {
            removed += 1;
        }
    }
    // Only ever the one folder, and only when nothing is left in it. A failure here
    // (something appeared in the meantime) leaves the folder standing, which is the
    // harmless outcome.
    log_err("md_sync remove dir dir", fs::remove_dir(dir));
    Ok(removed)
}

// What the window needs to phrase its question: how many of the files in the
// current folder are ours, and whether anything else is in there.
#[derive(Serialize)]
pub(crate) struct SyncDirInfo {
    pub(crate) path: String,
    pub(crate) ours: usize,
    pub(crate) foreign: usize,
}

#[tauri::command(async)]
pub(crate) fn sync_dir_info(app: AppHandle, state: State<Db>) -> SyncDirInfo {
    let dir = {
        let store = lock(&state);
        sync_dir_path(&app, &store.settings)
    };
    let scan = sync_dir_scan(&dir);
    SyncDirInfo {
        path: dir.to_string_lossy().into_owned(),
        // Only the prompt files: the folder's own readme and a leftover lock are
        // ours as well, but neither is what the question is about.
        ours: scan
            .ours
            .iter()
            .filter(|p| {
                p.extension().and_then(|e| e.to_str()) == Some("md")
                    && p.file_name().and_then(|n| n.to_str()) != Some("AGENTS.md")
            })
            .count(),
        foreign: scan.foreign.len(),
    }
}

// Live state of the feature for the expert menu: the last round that could read the
// folder, how many files it saw, and why it is paused if it is.
#[derive(Serialize)]
pub(crate) struct SyncStatus {
    pub(crate) enabled: bool,
    pub(crate) last_ok: u64,
    pub(crate) files: usize,
    pub(crate) paused: bool,
    pub(crate) reason: String,
    /// The folder keeps refusing a restored library (`sync_restore_stuck`).
    pub(crate) restore_stuck: bool,
}

#[tauri::command(async)]
pub(crate) fn sync_status(state: State<Db>) -> SyncStatus {
    let (enabled, restore_stuck) = {
        let store = lock(&state);
        (sync_enabled(&store.settings), sync_restore_stuck(&store.settings))
    };
    let h = sync_health_lock().clone();
    SyncStatus { enabled, last_ok: h.last_ok, files: h.files, paused: h.paused, reason: h.reason, restore_stuck }
}

// Whether two paths name the same folder, or one lies inside the other. Compared by
// resolved identity, not spelling (letter case, a mapped drive against its share path, a
// junction), since deleting "the old folder" after writing into it would wipe what was
// just written. Case is ignored (Windows-only app). A path that cannot be resolved counts
// as "maybe the same": this only gates a delete, and a wrongly skipped delete loses
// nothing.
pub(crate) fn sync_same_dir(a: &Path, b: &Path) -> bool {
    let (ca, cb) = match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => (x, y),
        _ => return true,
    };
    let fold = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let (ca, cb) = (fold(&ca), fold(&cb));
    ca == cb || ca.starts_with(&cb) || cb.starts_with(&ca)
}

// The state half of a folder change, free of any window so a test can drive it:
// under the store lock only the setting is changed and saved and the library is
// copied; the (possibly slow) file write runs on the copies after the lock is
// gone. Returns (old folder, new folder, files that failed, feature enabled). A settings save
// that fails puts the old folder back and ends the change there: the next start would read the
// old folder again, so writing to the new one (or deleting the old one) would act on a folder
// change that never happened.
pub(crate) fn set_sync_dir_core(
    db: &Mutex<Store>,
    dir: &str,
    save: &dyn Fn(&Settings) -> bool,
    dir_of: &dyn Fn(&Settings) -> PathBuf,
    write: impl Fn(&[Prompt], &Settings) -> usize,
) -> Result<(PathBuf, PathBuf, usize, bool), String> {
    let (old, new_dir, enabled, snapshot) = {
        let mut store = db.lock().unwrap_or_else(|e| e.into_inner());
        let old = dir_of(&store.settings);
        let previous = store.settings.ui_texts.insert("syncDir".into(), dir.to_string());
        // A restore is owed to the folder it was made with, never to another one.
        let owed = store.settings.sync_restore_owed;
        // Nothing is agreed with the files of another folder either.
        let mut agreed = Default::default();
        let mut marks = None;
        if dir_of(&store.settings).to_string_lossy().to_lowercase() != old.to_string_lossy().to_lowercase() {
            store.settings.sync_restore_owed = false;
            agreed = std::mem::take(&mut store.settings.sync_agreed);
            let s = &mut store.settings;
            marks = Some((s.sync_folder.clone(), s.sync_trash_marks.clone(), s.sync_unmarks.clone(), s.sync_tomb_seen.clone()));
            sync_leave_folder(s);
        }
        if !save(&store.settings) {
            match previous {
                Some(v) => store.settings.ui_texts.insert("syncDir".into(), v),
                None => store.settings.ui_texts.remove("syncDir"),
            };
            store.settings.sync_restore_owed = owed;
            store.settings.sync_agreed.extend(agreed);
            if let Some((folder, trash_marks, unmarks, tomb_seen)) = marks {
                let s = &mut store.settings;
                (s.sync_folder, s.sync_trash_marks, s.sync_unmarks, s.sync_tomb_seen) = (folder, trash_marks, unmarks, tomb_seen);
            }
            return Err("save-failed".to_string());
        }
        if !store.settings.sync_restore_owed {
            sync_state().restore_rounds.store(0, Ordering::SeqCst);
        }
        let enabled = sync_enabled(&store.settings);
        let snapshot = enabled.then(|| (sync_slim_prompts(&store.prompts), store.settings.clone()));
        (old, dir_of(&store.settings), enabled, snapshot)
    };
    let failures = match snapshot {
        Some((prompts, settings)) => write(&prompts, &settings),
        None => 0,
    };
    Ok((old, new_dir, failures, enabled))
}

// How a folder switch ends before any old-folder delete is considered, or None when the delete
// is next. A new folder that could not be written is reported whether or not the old one was
// to go: it is the one place the feature now lives, and a folder that silently stays empty is
// the worst outcome. With a delete asked for, the new folder is also written FIRST and the old
// one only goes once that worked, since deleting after a failed write would take the only
// copy of those files with it.
pub(crate) fn sync_dir_switch_early_end(write_failures: usize, delete_old: bool) -> Option<Result<usize, String>> {
    if write_failures > 0 {
        return Some(Err(format!("the new folder could not be written ({write_failures} files), so nothing was deleted")));
    }
    (!delete_old).then_some(Ok(0))
}

// Point the sync at another folder. delete_old is an explicit decision the window made
// after asking the user; the backend never deletes on its own initiative. The deletable
// folder is not passed in but read from the settings: the one the app was syncing to a
// moment ago. Async so the one-off full write runs off the main thread, on a copy of the
// library.
#[tauri::command(async)]
pub(crate) fn set_sync_dir(app: AppHandle, state: State<Db>, dir: String, delete_old: bool) -> Result<usize, String> {
    let trimmed = dir.trim();
    if !trimmed.is_empty() && !consume_granted_dir(Path::new(trimmed), "sync") {
        return Err("dir-not-picked".to_string());
    }
    // Same one-off treatment activation gets: when this returns, the files are in the
    // new folder.
    let (old, new_dir, write_failures, enabled) = set_sync_dir_core(
        &state,
        trimmed,
        &|settings| save_settings(&app, settings),
        &|settings| sync_dir_path(&app, settings),
        |_, _| sync_repoint_impl(&app),
    )?;
    // Whenever the folder just took a full write (also when the same folder is picked
    // again after its drive came back) it demonstrably works: the pause and its old
    // reason end now, not after up to ten intervals.
    if enabled && write_failures == 0 {
        sync_health_after_dir_change(&mut sync_health_lock());
        sync_state().restore_rounds.store(0, Ordering::SeqCst); // an owed restore is tried at once
        SYNC_WAKE.notify_one();
    }
    notify_float_settings(&app);
    if let Some(done) = sync_dir_switch_early_end(write_failures, delete_old) {
        return done;
    }
    // A write queued for the old folder is waiting for this lock; once it has its turn it finds
    // the folder switched and leaves it alone.
    let _run = sync_run_lock();
    let new = new_dir;
    if sync_same_dir(&old, &new) {
        return Ok(0); // nothing moved, so there is no old folder to let go of
    }
    sync_delete_dir(&old, &data_dir(&app))
}

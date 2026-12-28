use super::*;

// What one instance remembers about the folder: seen stamps, hashes, conflict copies.

#[derive(Default)]
pub(crate) struct SyncOwed {
    /// Ids of eligible prompts that had no file in the last round.
    pub(crate) missing: std::collections::HashSet<String>,
    /// Rounds still to wait before the owed write is queued again.
    pub(crate) wait: u32,
    /// How often it has been queued since nothing was last owed.
    pub(crate) tries: u32,
}

// Everything one running instance remembers about the folder it syncs. A process has exactly
// one (`sync_state`); the test rig hosts two in one process by pointing a thread at its own,
// so two instances can share a folder without sharing their memory of it.
#[derive(Default)]
pub(crate) struct SyncState {
    pub(crate) seen: Mutex<SyncSeenMap>,
    pub(crate) known: Mutex<std::collections::HashSet<String>>,
    pub(crate) written: Mutex<SyncWrittenMap>,
    pub(crate) synced: Mutex<SyncSyncedMap>,
    /// Tombstones this instance has acted on, per file: path -> the text the file held.
    pub(crate) tombs: Mutex<HashMap<String, String>>,
    /// True while the last folder write could not write every file.
    pub(crate) write_failed: std::sync::atomic::AtomicBool,
    /// What the folder is still owed and when the poll queues that write again.
    pub(crate) owed: Mutex<SyncOwed>,
    /// Stems of files left unread because a live delete marker lay beside them.
    pub(crate) beside_marker: Mutex<std::collections::HashSet<String>>,
    /// When this instance first saw each tombstone text, by its own clock: path -> (text, time).
    /// A tombstone expires only when this agrees with the time written in it.
    pub(crate) tomb_seen: Mutex<HashMap<String, (String, u64)>>,
    /// What each delete marker file held when it was last read, with the stamp it had then: an
    /// unchanged, settled file is not read again every round.
    pub(crate) tomb_text: Mutex<HashMap<String, (SyncStamp, String)>>,
    /// The lock files this instance holds right now: lock path -> the text it wrote into it.
    pub(crate) locks: Mutex<HashMap<String, String>>,
    /// Lock files dated in the future, when this instance first saw each text by its own
    /// clock: lock path -> (text, time). Their age counts from here, not from the file date.
    pub(crate) lock_sighted: Mutex<HashMap<String, (String, u64)>>,
    pub(crate) health: Mutex<SyncHealth>,
    /// When each folder last had its full per-file stat round, per purpose (`sync_full_stat_due`).
    pub(crate) full_stat: Mutex<HashMap<String, std::time::Instant>>,
    /// True from the start of the app until the first poll has read the folder: a write before
    /// that would put a library that may be older than the folder over the folder's text.
    pub(crate) booting: std::sync::atomic::AtomicBool,
    /// True while the folder has not been learned because it was away at the start: the poll
    /// makes up for it in the first round that finds it.
    pub(crate) learn_due: std::sync::atomic::AtomicBool,
    /// Rounds spent on a restore the folder still has not taken (`sync_settle_restore`).
    pub(crate) restore_rounds: std::sync::atomic::AtomicU32,
    /// Seconds this instance's clock runs ahead of the real one (negative: behind). Only a
    /// test sets it, to play the role of a machine with a skewed clock.
    #[cfg(test)]
    pub(crate) clock_skew: std::sync::atomic::AtomicI64,
    /// How many delete marker files this instance has read from disk (a test counts them).
    #[cfg(test)]
    pub(crate) tomb_reads: std::sync::atomic::AtomicUsize,
}

static SYNC_STATE: std::sync::OnceLock<SyncState> = std::sync::OnceLock::new();

#[cfg(test)]
thread_local! {
    pub(crate) static SYNC_STATE_TEST: std::cell::Cell<Option<&'static SyncState>> = const { std::cell::Cell::new(None) };
}

pub(crate) fn sync_state() -> &'static SyncState {
    #[cfg(test)]
    if let Some(s) = SYNC_STATE_TEST.with(|c| c.get()) {
        return s;
    }
    SYNC_STATE.get_or_init(SyncState::default)
}

// The clock every sync decision reads (lock age, settled stamps, tombstone age, copy names).
#[cfg(test)]
fn sync_clock_skew_secs() -> i64 {
    sync_state().clock_skew.load(Ordering::SeqCst)
}
#[cfg(not(test))]
fn sync_clock_skew_secs() -> i64 {
    0
}

pub(crate) fn sync_now_secs() -> u64 {
    now_secs().saturating_add_signed(sync_clock_skew_secs())
}

pub(crate) fn sync_now_ns() -> u128 {
    let real = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    real.saturating_add_signed(sync_clock_skew_secs() as i128 * 1_000_000_000)
}

// What each file in the folder looked like when last seen. A file is read only when its
// modification time or size differs from the last round, so a thousand-entry folder is not
// read end to end every few seconds. A file whose stamp changed since the last round is
// deliberately not read yet: an editor writing straight into the file can be caught
// mid-write, and one round later the stamp has settled.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct SyncStamp {
    pub(crate) mtime_ns: u128,
    pub(crate) len: u64,
}

// A file the app wrote itself is recorded as already handled: its content is known,
// so the next round has nothing to read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SyncSeen {
    pub(crate) stamp: SyncStamp,
    pub(crate) handled: bool,
    /// Hash of the file's bytes when the app wrote or read them, 0 when unknown. A
    /// cloud client re-touching the modification time does not change it.
    pub(crate) hash: u64,
}

pub(crate) fn sync_hash(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish().max(1)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SyncScan {
    /// Changed (or never seen): remember the stamp and look again next round.
    Settle,
    /// Unchanged since the last round and not read yet: this one is safe to read.
    Read,
    /// Unchanged and already handled: nothing to do.
    Skip,
}

pub(crate) fn sync_scan_decision(prev: Option<SyncSeen>, now: SyncStamp) -> SyncScan {
    match prev {
        Some(p) if p.stamp == now => {
            if p.handled {
                SyncScan::Skip
            } else {
                SyncScan::Read
            }
        }
        _ => SyncScan::Settle,
    }
}

pub(crate) fn sync_stamp_from_meta(meta: &fs::Metadata) -> SyncStamp {
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    SyncStamp { mtime_ns, len: meta.len() }
}

// The file's own metadata, read through a handle on the file itself: the one source that is
// current even while another program holds the file open.
pub(crate) fn sync_stamp_of(path: &Path) -> Option<SyncStamp> {
    #[cfg(test)]
    STAMP_STATS.with(|c| c.set(c.get() + 1));
    fs::metadata(path).ok().map(|m| sync_stamp_from_meta(&m))
}

// How many files this thread stat-ed itself (a test counts them to prove a pass did not).
#[cfg(test)]
thread_local! {
    pub(crate) static STAMP_STATS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// How long the stamps of a directory listing are believed on their own. A listing comes with
// every entry's size and date for free, but Windows refreshes those lazily for a file another
// program has open (an editor, a cloud client), so a listing alone can show an old stamp for a
// changed file. Every this many seconds each file is therefore stat-ed itself, whatever the
// listing says.
pub(crate) const SYNC_FULL_STAT_SECS: u64 = 30;

// True when the folder `dir` is due its full per-file stat round for `kind` (one clock per
// kind and folder); the clock restarts when it says true.
pub(crate) fn sync_full_stat_due(kind: &str, dir: &Path) -> bool {
    let key = format!("{kind}\u{1}{}", dir.to_string_lossy());
    let now = std::time::Instant::now();
    let mut clocks = sync_state().full_stat.lock().unwrap_or_else(|e| e.into_inner());
    match clocks.get(&key) {
        Some(at) if now.duration_since(*at) < std::time::Duration::from_secs(SYNC_FULL_STAT_SECS) => false,
        _ => {
            clocks.insert(key, now);
            true
        }
    }
}

// One read of a folder: every entry's name (lower-cased: the folders are on Windows) with the
// stamp the listing carried. An entry the listing cannot vouch for (a link, a failed read)
// has no stamp and is always stat-ed itself.
pub(crate) struct SyncListing {
    entries: HashMap<String, Option<SyncStamp>>,
}

impl SyncListing {
    pub(crate) fn read(dir: &Path) -> Option<SyncListing> {
        let mut entries = HashMap::new();
        for e in fs::read_dir(dir).ok()? {
            let e = e.ok()?;
            let stamp = match e.file_type() {
                Ok(t) if !t.is_symlink() => e.metadata().ok().map(|m| sync_stamp_from_meta(&m)),
                _ => None,
            };
            entries.insert(e.file_name().to_string_lossy().to_lowercase(), stamp);
        }
        Some(SyncListing { entries })
    }

    pub(crate) fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(&name.to_lowercase())
    }

    // What the listing says about `name`: None when it is not listed or carries no stamp.
    pub(crate) fn stamp(&self, name: &str) -> Option<SyncStamp> {
        self.entries.get(&name.to_lowercase()).copied().flatten()
    }
}

pub(crate) type SyncSeenMap = HashMap<String, SyncSeen>;

// What each file looked like when the app last wrote or read it, keyed by whole path.
pub(crate) fn sync_seen_lock() -> std::sync::MutexGuard<'static, SyncSeenMap> {
    sync_state().seen.lock().unwrap_or_else(|e| e.into_inner())
}

// Keyed by the whole path, never by the file name alone: the same `<id>.md` exists
// in the old and the new folder after a folder change, and a stamp from one of them
// must never be read as the other one's.
pub(crate) fn sync_seen_key(path: &Path) -> String {
    // The file system ignores case, so a file renamed only in case is still the same file.
    match path.file_name() {
        Some(name) => path.with_file_name(name.to_string_lossy().to_ascii_lowercase()).to_string_lossy().into_owned(),
        None => path.to_string_lossy().into_owned(),
    }
}

// Called right after the app writes a file itself: the content is ours and known,
// so the poll neither has to re-read it nor may mistake it for someone's edit.
#[cfg(test)]
pub(crate) fn sync_seen_record_own_write(path: &Path) {
    sync_seen_record_own_write_of(path, 0);
}

pub(crate) fn sync_seen_record_own_write_of(path: &Path, hash: u64) {
    let Some(stamp) = sync_stamp_of(path) else { return };
    sync_seen_lock().insert(sync_seen_key(path), SyncSeen { stamp, handled: true, hash });
}

// Files this process knows belong to a prompt of this library (written for one, or read
// back as one). Only these may be swept as orphans: a file whose id the app never knew
// (another machine's folder, a hand-made or just-arrived file) is not ours to delete even
// with our header; the poll must import it first.
pub(crate) fn sync_known_lock() -> std::sync::MutexGuard<'static, std::collections::HashSet<String>> {
    sync_state().known.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn sync_known_note(path: &Path) {
    sync_known_lock().insert(sync_seen_key(path));
}

// What the app last knew to be in each synced file: a hash of the rendered content plus the
// file's stamp then. When the next render hashes the same and the stamp is unchanged, the
// file is not read back; an outside edit changes the stamp.
pub(crate) type SyncWrittenMap = HashMap<String, (u64, SyncStamp)>;

pub(crate) fn sync_written_lock() -> std::sync::MutexGuard<'static, SyncWrittenMap> {
    sync_state().written.lock().unwrap_or_else(|e| e.into_inner())
}

// Per file: the hash of the render of the library's prompt as it was when the file and the
// library last agreed (the app wrote the file, or imported it). A save whose render still
// hashes the same changed nothing in this library since then, so a file that differs from it
// holds somebody else's newer version and must not be written over.
pub(crate) type SyncSyncedMap = HashMap<String, u64>;

pub(crate) fn sync_synced_lock() -> std::sync::MutexGuard<'static, SyncSyncedMap> {
    sync_state().synced.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn sync_synced_note(path: &Path, render_hash: u64) {
    sync_synced_lock().insert(sync_seen_key(path), render_hash);
}

pub(crate) fn sync_synced_is(path: &Path, render_hash: u64) -> bool {
    sync_synced_lock().get(&sync_seen_key(path)) == Some(&render_hash)
}

// What the app would write for `p` right now, as the hash `sync_synced_note` keeps.
pub(crate) fn sync_render_hash(p: &Prompt, settings: &Settings) -> u64 {
    sync_content_hash(&prompt_to_md(p, &sync_placement_for(p, settings)))
}

pub(crate) fn sync_content_hash(content: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    content.hash(&mut h);
    h.finish()
}

// True when `path` is known to already hold the content with this hash.
#[cfg(test)]
pub(crate) fn sync_file_known_current(path: &Path, hash: u64) -> bool {
    sync_file_known_current_at(path, hash, sync_stamp_of(path))
}

// The same with the file's stamp already in hand (from a folder listing or a stat of its own).
pub(crate) fn sync_file_known_current_at(path: &Path, hash: u64, now: Option<SyncStamp>) -> bool {
    let Some(now) = now else { return false };
    sync_written_lock().get(&sync_seen_key(path)).is_some_and(|(h, stamp)| *h == hash && *stamp == now)
}

// A stamp younger than SYNC_STAMP_TRUST_NS is not trusted: on a file system with a coarse
// clock (FAT/exFAT/SMB) an outside edit of the same length inside the same tick would carry
// the very same stamp. Such a file is simply compared by content next round.
pub(crate) const SYNC_STAMP_TRUST_NS: u128 = 2_000_000_000;

pub(crate) fn sync_stamp_is_settled(stamp: &SyncStamp) -> bool {
    sync_now_ns().saturating_sub(stamp.mtime_ns) >= SYNC_STAMP_TRUST_NS
}

// Remember that `path` holds the content with this hash (call after a write, or after a
// read that found it already equal).
pub(crate) fn sync_file_note_current(path: &Path, hash: u64) {
    if let Some(stamp) = sync_stamp_of(path) {
        if sync_stamp_is_settled(&stamp) {
            sync_written_lock().insert(sync_seen_key(path), (hash, stamp));
        } else {
            sync_written_lock().remove(&sync_seen_key(path));
        }
    }
}

// Whether the file changed since the app last wrote or read it. None (never seen) is not
// decided here: sync_edit_unsaved judges it by content, so a fresh start does not litter the
// folder with copies of what the app wrote itself. A stamp the poll noted but has not read
// yet (handled: false) counts as changed, or an edit the app never saw would look unchanged
// and be overwritten without a copy. With a recorded hash the bytes decide: a changed stamp
// alone (a cloud client touching the file, an identical rewrite by another instance) is no
// edit.
pub(crate) fn sync_changed_since_seen(path: &Path, on_disk: &[u8]) -> bool {
    let seen = sync_seen_lock();
    match (seen.get(&sync_seen_key(path)), sync_stamp_of(path)) {
        (Some(prev), Some(_)) if prev.hash != 0 => sync_hash(on_disk) != prev.hash,
        (Some(prev), Some(now)) => prev.stamp != now || !prev.handled,
        _ => false,
    }
}

// Writes `bytes` to a fresh `<id>.conflict-<secs>[-<n>]<tag>.md` in `dir`. The name is
// claimed with create_new first, so two conflicts in the same second (or an earlier copy)
// never overwrite each other.
pub(crate) fn sync_write_conflict_copy(dir: &Path, id: &str, tag: &str, bytes: &[u8]) -> Option<PathBuf> {
    let secs = sync_now_secs();
    for n in 0..1000u32 {
        let suffix = if n == 0 { String::new() } else { format!("-{n}") };
        let copy = dir.join(format!("{id}.conflict-{secs}{suffix}{tag}.md"));
        match fs::OpenOptions::new().write(true).create_new(true).open(&copy) {
            Ok(_) => {
                if write_bytes_atomic(&copy, bytes).is_ok() {
                    return Some(copy);
                }
                log_err("md_sync_state remove file copy", fs::remove_file(&copy));
                return None;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

// A copy of `bytes` beside the prompt's file: the one that already holds exactly them, else a
// new one. None: they are kept nowhere.
pub(crate) fn sync_keep_conflict_copy(dir: &Path, id: &str, bytes: &[u8]) -> Option<PathBuf> {
    let kept = fs::read_dir(dir).ok().and_then(|entries| {
        entries.flatten().map(|e| e.path()).find(|path| {
            path.file_name().is_some_and(|n| sync_is_conflict_copy_of(&n.to_string_lossy(), id))
                && read_sync_file_capped(path).is_ok_and(|copy| copy == bytes)
        })
    });
    kept.or_else(|| sync_write_conflict_copy(dir, id, "", bytes))
}

// Whether the bytes about to be replaced hold something the app has not saved itself. A
// file that is not readable as text (an ANSI editor, a broken encoding) is always worth a
// copy: the poll cannot import it, so the file is the only place that version exists.
//
// A file the app has no record of (activation, a switch to a folder that already holds
// files, a save ahead of the startup seed) is judged by its content: a different one is
// somebody's edit, one equal to this prompt's own text, in today's form or an older one,
// is not.
pub(crate) fn sync_edit_unsaved(path: &Path, on_disk: &[u8], p: &Prompt, placement: &SyncPlacement) -> bool {
    if on_disk.is_empty() {
        return false;
    }
    let Some(text) = sync_decode_text(on_disk.to_vec()) else { return true };
    if !sync_seen_lock().contains_key(&sync_seen_key(path)) {
        return !sync_md_matches(p, placement, &text);
    }
    // Seen but never known as a live prompt's file (it arrived beside a delete marker
    // while the prompt sat in the trash and was only skipped): a restore must not
    // overwrite it silently.
    if !sync_known_lock().contains(&sync_seen_key(path)) {
        return true;
    }
    sync_changed_since_seen(path, on_disk)
}

// A confidential prompt keeps no agreed version: the hashes of its old plain text would travel in
// backups and let a guess be confirmed. Returns what was dropped.
pub(crate) fn sync_forget_confidential(store: &mut Store) -> Vec<(String, (u64, u64))> {
    let Store { prompts, trash, settings, .. } = store;
    prompts.iter().chain(trash.iter()).filter(|p| p.secret).filter_map(|p| settings.sync_agreed.remove_entry(&p.id)).collect()
}

// A file still holding exactly a forgotten version would count as news once the prompt is plain
// again, so it goes now. One that was edited since is left alone.
pub(crate) fn sync_remove_forgotten(dir: &Path, forgotten: &[(String, (u64, u64))]) {
    for (id, (file, _)) in forgotten {
        let path = dir.join(format!("{id}.md"));
        if sync_safe_id(id) && read_file_capped(&path, MAX_SYNC_MD_BYTES).is_ok_and(|b| sync_hash(&b) == *file) {
            log_err("md_sync_state remove forgotten file", fs::remove_file(&path));
        }
    }
}

// Records what file and library agreed on, as (id, file byte hash, render hash), and forgets
// prompts that are gone, except the deleted ones whose marker the folder has not got yet: their
// file is judged by it. True when the settings changed and a save is owed.
pub(crate) fn sync_note_agreed(store: &mut Store, agreed: Vec<(String, u64, u64)>) -> bool {
    let mut changed = !sync_forget_confidential(store).is_empty();
    // A locked library lists nothing, so nothing could be told from it.
    if store.prompts_locked {
        return changed;
    }
    // A write from an older copy can report a prompt that has turned confidential since.
    let secret: std::collections::HashSet<&str> =
        store.prompts.iter().chain(&store.trash).filter(|p| p.secret).map(|p| p.id.as_str()).collect();
    for (id, file, render) in agreed {
        if secret.contains(id.as_str()) {
            continue;
        }
        changed |= store.settings.sync_agreed.insert(id, (file, render)) != Some((file, render));
    }
    let Settings { sync_agreed, sync_off_deletes, sync_trash_marks, .. } = &mut store.settings;
    let mut wanted: std::collections::HashSet<&str> = store.prompts.iter().map(|p| p.id.as_str()).collect();
    wanted.extend(sync_off_deletes.iter().map(String::as_str));
    wanted.extend(sync_trash_marks.iter().filter(|(_, &seen)| seen == 0).map(|(id, _)| id.as_str()));
    let before = sync_agreed.len();
    sync_agreed.retain(|id, _| wanted.contains(id.as_str()));
    changed || sync_agreed.len() != before
}

// The file still holds what was last agreed and the prompt has changed since: an edit that never
// reached the folder, which the old file must not replace.
pub(crate) fn sync_library_ahead(settings: &Settings, p: &Prompt, file_hash: u64) -> bool {
    file_hash != 0
        && settings.sync_agreed.get(&p.id).is_some_and(|&(file, render)| file == file_hash && render != sync_render_hash(p, settings))
}

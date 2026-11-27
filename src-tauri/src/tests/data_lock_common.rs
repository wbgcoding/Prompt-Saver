use super::*;

// ---- Data folder lock --------------------------------------------------

pub(super) fn ddlock_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ps-ddlock-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

// These tests all read and write the same two globals with real filesystem
// I/O in between, so the default parallel test runner can interleave them.
// Serialize just this group, the same way BG_OPS_TEST_LOCK already does
// for its own shared state.
pub(super) static DDLOCK_TEST_LOCK: Mutex<()> = Mutex::new(());

// Saves/restores the two globals the way settings_locked_command_reports_the_flag
// does for SETTINGS_LOCKED: these tests are the only ones in the suite that
// touch them, but the same courtesy avoids surprising a future one.
pub(crate) struct DdlockGuard {
    pub(super) _serial: std::sync::MutexGuard<'static, ()>,
    pub(super) was_readonly: bool,
    pub(super) was_owned: bool,
    pub(super) was_host: Option<String>,
    pub(super) was_newer: bool,
}
impl DdlockGuard {
    pub(crate) fn capture() -> Self {
        Self {
            _serial: DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner()),
            was_readonly: DATA_DIR_READONLY.load(Ordering::Relaxed),
            was_owned: DATA_DIR_LOCK_OWNED.load(Ordering::Relaxed),
            was_host: DATA_DIR_LOCK_HOST.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            was_newer: newer_database(),
        }
    }
}
impl Drop for DdlockGuard {
    fn drop(&mut self) {
        DATA_DIR_READONLY.store(self.was_readonly, Ordering::Relaxed);
        DATA_DIR_LOCK_OWNED.store(self.was_owned, Ordering::Relaxed);
        *DATA_DIR_LOCK_HOST.lock().unwrap_or_else(|e| e.into_inner()) = self.was_host.clone();
        DATA_DIR_NEWER_DATABASE.store(self.was_newer, Ordering::Relaxed);
    }
}

// Minimal set/restore-on-drop wrapper: std::env::set_var is unsafe to call
// concurrently with a read elsewhere in the same process, but nothing else
// in this suite reads OneDrive/OneDriveConsumer/OneDriveCommercial, and the
// restore on Drop keeps a panic from leaking the override into later tests.
pub(super) struct EnvVarGuard {
    pub(super) key: &'static str,
    pub(super) prior: Option<String>,
}
impl EnvVarGuard {
    pub(super) fn set(key: &'static str, value: &str) -> Self {
        let prior = std::env::var(key).ok();
        unsafe { std::env::set_var(key, value) };
        Self { key, prior }
    }
}
impl Drop for EnvVarGuard {
    fn drop(&mut self) {
        match &self.prior {
            Some(v) => unsafe { std::env::set_var(self.key, v) },
            None => unsafe { std::env::remove_var(self.key) },
        }
    }
}

// The sample store itself: every prompt kind the spec asks for is present,
// and the sample library and settings load back exactly as any other store's
// would through the normal reader.
pub(super) fn demo_structure(lang: &str, tag: &str) -> String {
    let dir = std::env::temp_dir().join(format!("{}-test-demo-lang-{tag}", brand::SLUG));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let prompts = demo_prompts(&dir, None, lang);
    let settings = demo_settings(false, lang);
    let _ = std::fs::remove_dir_all(&dir);
    let ids = prompts.iter().map(|p| p.id.clone()).collect();
    let shape = prompts
        .iter()
        .map(|p| (!p.image.is_empty(), p.show_image, p.variants.len(), !p.file_path.is_empty(), p.favorite, p.tags.len()))
        .collect();
    let views = settings.views.iter().map(|v| (v.id.clone(), v.members.clone())).collect();
    let folders = settings.tile_folders.iter().map(|f| format!("{}|{:?}", f.id, f.members)).collect();
    let ids: Vec<String> = ids;
    let shape: Vec<(bool, bool, usize, bool, bool, usize)> = shape;
    let views: Vec<(String, Vec<String>)> = views;
    let folders: Vec<String> = folders;
    format!("{ids:?}{shape:?}{views:?}{folders:?}")
}

// A pid reused by an unrelated process (Windows reuses freed pids; the
// window between a crash/task-kill and its stale entry getting pruned
// can span a whole later session) must not read as "still our instance"
// forever: a third review finding. cmd.exe here stands in for that
// unrelated process: it is definitely alive, and definitely not a copy
// of this exe, so instance_pid_is_this_exe must refuse it even though
// pid_is_alive alone would accept it. The entry must NOT be pruned for
// that alone, though (a fourth review finding): pruning here as well as
// on a dead pid would delete a REAL second instance's own marker the
// moment the image check merely fails to confirm it (a permission edge
// case, or a bug in that check), permanently losing this instance's
// spot in the registry with nothing to notice and re-register it.
#[test]
#[cfg(windows)]
pub(super) fn other_instance_running_refuses_a_pid_reused_by_an_unrelated_process() {
    let canonical = std::env::temp_dir().join(format!("{}-test-instance-registry-reused-pid", brand::SLUG));
    let _ = std::fs::remove_dir_all(&canonical);
    std::fs::create_dir_all(instances_dir(&canonical)).unwrap();

    let mut child = std::process::Command::new("cmd").args(["/C", "ping -n 3 127.0.0.1 >NUL"]).spawn().unwrap();
    let other_pid = child.id();
    std::fs::write(instances_dir(&canonical).join(other_pid.to_string()), b"").unwrap();
    assert!(
        !other_instance_running(&canonical),
        "a live pid that is not a copy of this exe must never count as another instance"
    );
    assert!(
        instances_dir(&canonical).join(other_pid.to_string()).exists(),
        "a live pid must never be pruned on the image check alone, only a dead one"
    );

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&canonical);
}

// Portable mode's data dir is the exe folder; a custom data dir is common
// too. A real attachment the file picker placed directly inside either
// (its absolute path's parent equals the data dir, same as the demo
// sample row's) must never be stripped down to a bare filename outside
// demo mode: it would resolve against the wrong folder after any later
// data-dir move or portable/installed takeover (a third review finding:
// the fix was gating on dir shape alone, so it fired for every user, not
// only in demo). Named literally `DEMO_SUBFOLDER` on purpose (a fourth
// review finding): the first attempt at this fix compared the folder's
// NAME to `DEMO_SUBFOLDER`, which still misfired for a real data dir
// that happens to be named that: only `is_demo` (the caller's own
// exact-path comparison against `default_data_dir(app).join(DEMO_
// SUBFOLDER)`) may gate this, never the shape of `dir` alone.
#[test]
pub(super) fn strip_data_dir_prefix_leaves_a_real_attachment_alone_outside_demo() {
    let dir = std::env::temp_dir().join(format!("{}-test-strip-prefix-non-demo", brand::SLUG)).join(DEMO_SUBFOLDER);
    let real = Prompt { file_path: dir.join("report.pdf").to_string_lossy().to_string(), ..test_prompt("real") };
    assert!(Path::new(&real.file_path).parent() == Some(dir.as_path()), "sanity: parent must equal dir");
    let out = strip_data_dir_prefix(&dir, false, std::slice::from_ref(&real));
    assert_eq!(out[0].file_path, real.file_path, "a non-demo data dir must never be stripped, even named exactly like the demo subfolder");
    assert!(Path::new(&out[0].file_path).is_absolute(), "the real attachment path must stay absolute");
}

pub(super) fn blank_store() -> Store {
    Store { prompts: Vec::new(), trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: std::cell::RefCell::new(WrittenRows::new()) }
}

// ---- Writes while another machine owns the folder ---------------------------

pub(super) fn prompt_rows(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get(0)).unwrap()
}

// ---- A prompts.json / settings.json left by an earlier build beside a filled database ----
//
// Released builds write these files when a database write fails and read them back on the next
// launch, so an update that skips them would drop that edit. The reconcile stays until the
// legacy cutoff.

pub(super) fn db_with_rows(dir: &Path, n: usize) -> (Connection, std::cell::RefCell<WrittenRows>) {
    let mut conn = db_conn_at(dir).unwrap();
    let written = std::cell::RefCell::new(WrittenRows::new());
    db_write_prompts(&mut conn, &numbered_prompts(n), &mut written.borrow_mut()).unwrap();
    (conn, written)
}

pub(super) fn plan_for(dir: &Path, rows: Vec<Prompt>) -> (Vec<Prompt>, Settings, bool, StartupWrites) {
    let (mut prompts, mut settings, mut defaulted, mut startup) = (rows, Settings::default(), true, StartupWrites::default());
    plan_fallback_reconcile(dir, &mut prompts, &mut settings, &mut defaulted, &mut startup);
    (prompts, settings, defaulted, startup)
}

pub(super) fn leftover_names(dir: &Path, marker: &str) -> Vec<String> {
    fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.contains(marker)).collect()
}

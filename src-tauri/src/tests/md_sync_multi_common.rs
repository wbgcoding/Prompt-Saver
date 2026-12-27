use super::*;
use std::sync::atomic::AtomicBool;

// ---- Two running copies of the app on one Markdown folder ----
//
// Each `SyncInst` is one app instance: its own library, its own memory of the folder (a
// `SyncState` the thread points at while the instance works) and its own clock. The two
// share one temp folder, exactly as two machines share a cloud folder. They are stepped one
// after the other through the real round (`sync_poll_core`, then the write the app's save
// hook queues), so nothing here is a model of the sync: it is the sync, driven from a test.
//
// Time is controlled: `Rig::tick` moves every instance's clock forward and no test sleeps.
// A scenario ends in `settle()`, which runs rounds until nothing changes any more (a folder
// that keeps changing is a loop between the instances and fails the test), and in
// `assert_converged()`.

pub(super) struct SyncInst {
    pub(super) name: &'static str,
    pub(super) state: &'static SyncState,
    pub(super) db: Mutex<Store>,
    pub(super) dirty: AtomicBool,
    pub(super) replaced: Mutex<Vec<String>>,
    /// Retries of the queued write and seconds spent waiting for the first read.
    retry: Mutex<(u32, u64)>,
    refreshes: Mutex<Vec<(bool, Vec<String>)>>,
}

pub(super) struct RigHost<'a>(pub(super) &'a SyncInst);

impl SyncRoundHost for RigHost<'_> {
    fn on_replace(&self, _settings: &Settings, old: &Prompt, _updated: &Prompt) {
        self.0.replaced.lock().unwrap().push(old.text.clone());
    }
    // The rig's rows live in memory only; the process-wide failure list belongs to other tests.
    fn rows_owed(&self) -> bool {
        false
    }
    fn on_trashed(&self, _ids: &[String]) {}
    fn write_due(&self, _store: &Store) {
        self.0.dirty.store(true, Ordering::SeqCst);
    }
    fn save(&self, _store: &Store, prompts_changed: bool, _settings_changed: bool, _trash_changed: bool) {
        // The app saves the prompts, and that save queues the folder write.
        if prompts_changed {
            self.0.dirty.store(true, Ordering::SeqCst);
        }
    }
    fn notify(&self, refresh: StoreSyncRefresh<'_>) {
        self.0.refreshes.lock().unwrap().push((refresh.full, refresh.ids.to_vec()));
    }
}

impl SyncInst {
    pub(super) fn new(name: &'static str) -> SyncInst {
        let mut settings = Settings::default();
        settings.ui_flags.insert("promptSync".to_string(), true);
        // A running app always has a first view.
        let mut first = test_view("main");
        first.name = "Main".to_string();
        settings.active_view = first.id.clone();
        settings.views.push(first);
        let store = Store { prompts: Vec::new(), trash: Vec::new(), settings, prompts_locked: false, search_index: Default::default(), written: Default::default() };
        SyncInst {
            name,
            // One per instance for the life of the test process, which is what the
            // thread-local override wants (`&'static`).
            state: Box::leak(Box::new(SyncState::default())),
            db: Mutex::new(store),
            dirty: AtomicBool::new(false),
            replaced: Mutex::new(Vec::new()),
            retry: Mutex::new((0, 0)),
            refreshes: Mutex::new(Vec::new()),
        }
    }

    // Runs `f` as this instance: every sync call inside sees this instance's memory and clock.
    pub(super) fn run<R>(&self, f: impl FnOnce() -> R) -> R {
        let outer = SYNC_STATE_TEST.with(|c| c.replace(Some(self.state)));
        let out = f();
        SYNC_STATE_TEST.with(|c| c.set(outer));
        out
    }

    pub(super) fn lock(&self) -> std::sync::MutexGuard<'_, Store> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn now(&self) -> u64 {
        self.run(sync_now_secs)
    }

    pub(super) fn skew(&self, secs: i64) {
        self.state.clock_skew.fetch_add(secs, Ordering::SeqCst);
    }

    // What the app does when it starts with the feature on (see start_sync_poll).
    pub(super) fn start(&self, dir: &Path) {
        let due = self.run(|| sync_start_core(&self.db, dir, &RigHost(self)));
        if due {
            self.dirty.store(true, Ordering::SeqCst);
        }
    }

    // The app is closed and opened again: the library stays, what the instance remembered
    // about the folder does not.
    pub(super) fn restart(&mut self) {
        let fresh = SyncState::default();
        fresh.clock_skew.store(self.state.clock_skew.load(Ordering::SeqCst), Ordering::SeqCst);
        self.state = Box::leak(Box::new(fresh));
        // A write that was queued but not run yet dies with the process.
        self.dirty.store(false, Ordering::SeqCst);
    }

    // The user switches the feature on (see set_ui_flag): the folder is written, then the
    // poll starts.
    pub(super) fn activate(&self, dir: &Path) -> usize {
        self.run(|| {
            sync_switch_on_core(&self.db, dir, &RigHost(self), &|prompts, settings| {
                self.noting(|agreed| sync_write_all_now_core(dir, prompts, settings, &|id| sync_live_in(&self.db, id), &|| true, agreed))
            })
        })
    }

    pub(super) fn poll(&self, dir: &Path) {
        self.run(|| sync_poll_core(&self.db, dir, &RigHost(self)));
    }

    // The background flush the app's save queues.
    pub(super) fn flush(&self, dir: &Path) -> usize {
        let (prompts, settings) = {
            let s = self.lock();
            (s.prompts.clone(), s.settings.clone())
        };
        self.run(|| self.noting(|agreed| sync_write_all_core(dir, &prompts, &settings, &|id| sync_live_in(&self.db, id), &|| true, agreed)))
    }

    // As the app does after a write: what was found to agree is kept in the settings.
    fn noting(&self, write: impl FnOnce(&SyncAgreedNote) -> usize) -> usize {
        let agreed = std::cell::RefCell::new(Vec::new());
        let failed = write(&|id, file, render| agreed.borrow_mut().push((id.to_string(), file, render)));
        sync_note_agreed(&mut self.lock(), agreed.into_inner());
        failed
    }

    // One poll interval: read the folder, then write if a save is pending.
    pub(super) fn step(&self, dir: &Path) {
        self.poll(dir);
        if self.dirty.swap(false, Ordering::SeqCst) {
            let failed = self.flush(dir);
            // Tried again with the next round, as often as the app tries.
            let (retries, waited) = &mut *self.retry.lock().unwrap();
            if sync_write_again(failed, false, retries, waited) {
                self.dirty.store(true, Ordering::SeqCst);
            } else {
                *retries = 0;
            }
        }
    }

    // ---- what the user does in the app ----

    pub(super) fn add(&self, name: &str, text: &str) -> String {
        let id = gen_id();
        let mut p = sync_blank_prompt(id.clone());
        p.name = name.to_string();
        p.text = text.to_string();
        self.lock().prompts.push(p);
        self.dirty.store(true, Ordering::SeqCst);
        id
    }

    pub(super) fn edit(&self, id: &str, f: impl FnOnce(&mut Prompt)) {
        let mut s = self.lock();
        let p = s.prompts.iter_mut().find(|p| p.id == id).unwrap_or_else(|| panic!("{}: no prompt {id}", self.name));
        f(p);
        drop(s);
        self.dirty.store(true, Ordering::SeqCst);
    }

    pub(super) fn settings(&self, f: impl FnOnce(&mut Settings)) {
        f(&mut self.lock().settings);
        self.dirty.store(true, Ordering::SeqCst);
    }

    pub(super) fn delete(&self, id: &str) {
        let now = self.now();
        let moved = delete_prompt_core(&mut self.lock(), id, now, |_, _| true).unwrap();
        assert!(moved, "{}: no prompt {id} to delete", self.name);
        self.dirty.store(true, Ordering::SeqCst);
    }

    // The user restores a prompt from the trash.
    pub(super) fn restore(&self, id: &str) {
        let mut s = self.lock();
        let pos = s.trash.iter().position(|p| p.id == id).unwrap_or_else(|| panic!("{}: no trashed prompt {id}", self.name));
        let mut p = s.trash.remove(pos);
        p.trashed_at = 0;
        s.prompts.push(p);
        drop(s);
        self.dirty.store(true, Ordering::SeqCst);
    }

    pub(super) fn get(&self, id: &str) -> Option<Prompt> {
        self.lock().prompts.iter().find(|p| p.id == id).cloned()
    }

    pub(super) fn in_trash(&self, id: &str) -> bool {
        self.lock().trash.iter().any(|p| p.id == id)
    }

    pub(super) fn count(&self) -> usize {
        self.lock().prompts.len()
    }

    pub(super) fn view_of(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .lock()
            .prompts
            .iter()
            .map(|p| format!("{}|{}|{}|{}|{}|{:?}", p.id, p.name, p.text, p.color, p.notes, p.tags))
            .collect();
        v.sort();
        v
    }

    // Every text this instance still holds anywhere: library, trash, replaced versions.
    pub(super) fn texts(&self) -> Vec<String> {
        let s = self.lock();
        let mut out: Vec<String> = s.prompts.iter().chain(s.trash.iter()).flat_map(|p| [p.name.clone(), p.text.clone()]).collect();
        out.extend(self.replaced.lock().unwrap().iter().cloned());
        out
    }
}

pub(super) struct Rig {
    pub(super) dir: PathBuf,
    pub(super) a: SyncInst,
    pub(super) b: SyncInst,
}

// The shared folder is scratch: it goes with the rig, whether the test passed or not.
impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn sync_refresh_fetches_one_changed_markdown_prompt_at_10000() {
    let rig = Rig::new();
    let id = "prompt-4200";
    let path = rig.dir.join(format!("{id}.md"));
    let (mut edited, mut placement) = {
        let mut store = rig.a.lock();
        store.prompts = (0..10_000).map(|i| Prompt {
            id: format!("prompt-{i}"),
            name: format!("Prompt {i}"),
            text: "Original text".into(),
            ..Default::default()
        }).collect();
        let view = &mut store.settings.views[0];
        view.members.push(id.into());
        view.layouts.entry(grid_key(view.cols, view.rows)).or_default().insert(id.into(), [0, 0]);
        let prompt = store.prompts.iter().find(|p| p.id == id).unwrap().clone();
        let placement = sync_placement_for(&prompt, &store.settings);
        fs::write(&path, prompt_to_md(&prompt, &placement)).unwrap();
        (prompt, placement)
    };
    for _ in 0..2 {
        rig.a.poll(&rig.dir);
    }
    assert!(rig.a.refreshes.lock().unwrap().is_empty());

    edited.text = "Edited in the Markdown folder".into();
    fs::write(&path, prompt_to_md(&edited, &placement)).unwrap();
    for _ in 0..2 {
        rig.a.poll(&rig.dir);
    }
    let events = std::mem::take(&mut *rig.a.refreshes.lock().unwrap());
    assert_eq!(events, vec![(false, vec![id.to_string()])]);
    {
        let store = rig.a.lock();
        assert_eq!(store.prompts.len(), 10_000);
        let fetched = slim_prompts_by_ids(&store.prompts, &events[0].1, None);
        assert_eq!(fetched.len(), 1);
        assert_eq!((&*fetched[0].id, &*fetched[0].text), (id, edited.text.as_str()));
    }

    placement.cell = "1,0".into();
    fs::write(&path, prompt_to_md(&edited, &placement)).unwrap();
    for _ in 0..2 {
        rig.a.poll(&rig.dir);
    }
    assert_eq!(*rig.a.refreshes.lock().unwrap(), vec![(true, Vec::new())]);
}

impl Rig {
    pub(super) fn new() -> Rig {
        let rig = Rig { dir: sync_tmp_dir("multi"), a: SyncInst::new("A"), b: SyncInst::new("B") };
        // Both instances start the way the app does with the feature on.
        rig.a.start(&rig.dir);
        rig.b.start(&rig.dir);
        rig
    }

    // Both clocks move on, so a file written a moment ago has settled.
    pub(super) fn tick(&self, secs: i64) {
        self.a.skew(secs);
        self.b.skew(secs);
    }

    // One poll interval for each instance, alternately.
    pub(super) fn cycle(&self) {
        self.tick(3);
        self.a.step(&self.dir);
        self.tick(3);
        self.b.step(&self.dir);
    }

    pub(super) fn folder_state(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(&self.dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| {
                        let bytes = fs::read(e.path()).unwrap_or_default();
                        format!("{}|{}", e.file_name().to_string_lossy(), sync_hash(&bytes))
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    pub(super) fn snapshot(&self) -> (Vec<String>, Vec<String>, Vec<String>) {
        (self.a.view_of(), self.b.view_of(), self.folder_state())
    }

    // Rounds until neither library nor the folder changes for three cycles in a row. A pair
    // that keeps rewriting each other's files never gets there.
    pub(super) fn settle(&self) -> usize {
        let mut last = self.snapshot();
        let mut calm = 0;
        for n in 1..=30 {
            self.cycle();
            let now = self.snapshot();
            if now == last {
                calm += 1;
                if calm >= 3 {
                    return n;
                }
            } else {
                calm = 0;
                last = now;
            }
        }
        panic!("the two instances never settled:\nA {:#?}\nB {:#?}\nfolder {:#?}", last.0, last.1, last.2);
    }

    // Names of the folder's prompt files (not copies, locks or the readme).
    pub(super) fn files(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(&self.dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".md") && n != "AGENTS.md" && !n.contains(".conflict-"))
            .collect();
        v.sort();
        v
    }

    pub(super) fn conflict_copies(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(&self.dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.contains(".conflict-"))
            .collect();
        v.sort();
        v
    }

    // Both libraries hold the same prompts with the same content, the folder holds one file
    // for each of them, and no lock is left behind.
    pub(super) fn assert_converged(&self) {
        assert_eq!(self.a.view_of(), self.b.view_of(), "the two libraries differ");
        let mut want: Vec<String> = self.a.lock().prompts.iter().map(|p| format!("{}.md", p.id)).collect();
        want.sort();
        assert_eq!(self.files(), want, "the folder does not hold exactly the library's files");
        let locks: Vec<String> = fs::read_dir(&self.dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".lock"))
            .collect();
        assert!(locks.is_empty(), "lock files left behind: {locks:?}");
    }

    // The text exists somewhere: a library, a trash, a replaced version or a file of the folder.
    pub(super) fn holds_text(&self, needle: &str) -> bool {
        if self.a.texts().iter().chain(self.b.texts().iter()).any(|t| t.contains(needle)) {
            return true;
        }
        fs::read_dir(&self.dir).unwrap().flatten().any(|e| String::from_utf8_lossy(&fs::read(e.path()).unwrap_or_default()).contains(needle))
    }
}

// Sets a file's modification time `secs` into the past.
pub(super) fn age_file(path: &Path, secs: u64) {
    let f = fs::OpenOptions::new().write(true).open(path).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(secs)).unwrap();
}

// ---- the lock file ----

pub(super) fn lock_text(host: &str, pid: u32, start_ns: u128) -> String {
    format!("{host}\n{pid}\n{start_ns}")
}

pub(super) fn unix_ns_now() -> u128 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()
}

pub(super) fn views_named(inst: &SyncInst, name: &str) -> usize {
    inst.lock().settings.views.iter().filter(|v| v.name.trim() == name).count()
}

pub(super) fn cell_of(inst: &SyncInst, id: &str) -> String {
    let s = inst.lock();
    let p = s.prompts.iter().find(|p| p.id == id).unwrap();
    sync_placement_for(p, &s.settings).cell
}

// The cell the tile really sits in on this machine (`cell_of` is what its file would say).
pub(super) fn local_cell_of(inst: &SyncInst, id: &str) -> String {
    let s = inst.lock();
    let v = &s.settings.views[0];
    let c = v.layouts.get(&grid_key(v.cols, v.rows)).and_then(|m| m.get(id)).unwrap();
    format!("{},{}", c[0], c[1])
}

pub(super) fn view_names(inst: &SyncInst) -> Vec<String> {
    let mut v: Vec<String> = inst.lock().settings.views.iter().map(|v| v.name.clone()).collect();
    v.sort();
    v
}

pub(super) fn put_in_view(inst: &SyncInst, view: &str, id: &str, cell: [u32; 2]) {
    inst.settings(|s| {
        let v = s.views.iter_mut().find(|v| v.id == view).unwrap();
        let key = grid_key(v.cols, v.rows);
        v.layouts.entry(key).or_default().insert(id.to_string(), cell);
        v.members.push(id.to_string());
    });
}

// ---- restarts, boot window, clocks and first contact ----

pub(super) fn leftover_of(rig: &Rig, id: &str) -> PathBuf {
    rig.dir.join(format!("{id}.md"))
}

// ---- an owed delete marker outlives the prompt's purge ----

// Purging the trashed prompt as the app does, with a write that goes through and an empty history.
pub(super) fn purge_from_trash(inst: &SyncInst, id: &str) {
    let history = Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&history));
    purge_core(&mut inst.lock(), &[id.to_string()], |_, _| true, || Some(&history)).unwrap();
}

// ---- Reads and writes that fail without the file being gone ----

// Holds the file the way a cloud client does while it uploads: nobody else may open it.
#[cfg(windows)]
pub(super) fn hold_exclusively(path: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new().read(true).share_mode(0).open(path).expect("hold the file")
}

// Held so that it cannot be read but can still be replaced, like a placeholder whose download
// is refused: the write that follows a failed read must not take that for an empty file.
#[cfg(windows)]
pub(super) fn hold_unreadable(path: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_WRITE_DELETE: u32 = 0x2 | 0x4;
    fs::OpenOptions::new().read(true).share_mode(SHARE_WRITE_DELETE).open(path).expect("hold the file")
}

// Makes every conflict copy name for the next few seconds unusable (a directory of that name
// is refused by the create, not "already there").
pub(super) fn block_conflict_copies(rig: &Rig, id: &str) {
    let now = rig.a.run(sync_now_secs) as i64;
    for d in -5..=15i64 {
        let secs = (now + d) as u64;
        let _ = fs::create_dir(rig.dir.join(format!("{id}.conflict-{secs}.md")));
    }
}

// Takes away the right to create files in a folder for the current user, and gives it back.
#[cfg(windows)]
pub(super) struct ReadOnlyFolder(PathBuf, String);

#[cfg(windows)]
impl ReadOnlyFolder {
    pub(super) fn new(dir: &Path) -> ReadOnlyFolder {
        use std::os::windows::process::CommandExt;
        let user = std::env::var("USERNAME").expect("USERNAME");
        let status = std::process::Command::new("icacls")
            .arg(dir)
            .args(["/deny", &format!("{user}:(WD,AD)")])
            .creation_flags(0x0800_0000)
            .output()
            .expect("icacls");
        assert!(status.status.success(), "icacls could not deny writes: {}", String::from_utf8_lossy(&status.stdout));
        ReadOnlyFolder(dir.to_path_buf(), user)
    }
}

#[cfg(windows)]
impl Drop for ReadOnlyFolder {
    fn drop(&mut self) {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("icacls")
            .arg(&self.0)
            .args(["/remove:d", &self.1])
            .creation_flags(0x0800_0000)
            .output();
    }
}

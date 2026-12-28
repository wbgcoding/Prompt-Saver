use super::*;
use super::backup_import_common::*;
use super::md_sync_multi_common::*;
use super::prompts_voice_common::PICK_HISTORY_LOCK;

// The settings write lands, the prompt write does not: what a crash or a failing disk leaves.
struct LostPromptSave<'a> {
    disk: &'a Mutex<Settings>,
}

impl SyncRoundHost for LostPromptSave<'_> {
    fn on_replace(&self, _settings: &Settings, _old: &Prompt, _updated: &Prompt) {}
    fn save(&self, store: &Store, _prompts_changed: bool, settings_changed: bool, _trash_changed: bool) {
        if settings_changed {
            *self.disk.lock().unwrap() = store.settings.clone();
        }
    }
    fn rows_owed(&self) -> bool {
        true
    }
    fn on_trashed(&self, _ids: &[String]) {}
    fn write_due(&self, _store: &Store) {}
    fn notify(&self, _refresh: StoreSyncRefresh<'_>) {}
}

#[test]
fn an_imported_text_whose_save_was_lost_is_not_overwritten_by_the_old_one() {
    let mut rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    rig.b.edit(&id, |p| p.text = "from B".into());
    rig.b.step(&rig.dir);
    let disk = Mutex::new(rig.a.lock().settings.clone());
    let saved_rows = rig.a.lock().prompts.clone();
    for _ in 0..2 {
        rig.tick(30);
        rig.a.run(|| sync_poll_core(&rig.a.db, &rig.dir, &LostPromptSave { disk: &disk }));
    }
    assert_eq!(rig.a.get(&id).unwrap().text, "from B");
    // Closed and opened again: the rows are the old ones, the settings are what landed.
    {
        let mut s = rig.a.lock();
        s.prompts = saved_rows;
        s.settings = disk.lock().unwrap().clone();
    }
    rig.a.restart();
    rig.a.start(&rig.dir);
    rig.settle();
    assert_eq!(rig.a.get(&id).unwrap().text, "from B", "the old row won over the file");
    assert_eq!(rig.b.get(&id).unwrap().text, "from B");
    assert!(std::fs::read_to_string(leftover_of(&rig, &id)).unwrap().contains("from B"));
}

// ---- a file with a broken header ----

#[test]
fn a_file_with_a_broken_header_is_kept_before_the_next_write() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    let path = leftover_of(&rig, &id);
    let broken = fs::read_to_string(&path).unwrap().replacen("---\n", "", 1).replace("start", "typed outside");
    fs::write(&path, &broken).unwrap();
    rig.settle();
    let agreed = rig.a.lock().settings.sync_agreed.get(&id).copied();
    assert!(agreed.is_none_or(|(file, _)| file != sync_hash(broken.as_bytes())), "a refused file counted as agreed");
    rig.a.settings(|s| {
        let v = &mut s.views[0];
        let key = grid_key(v.cols, v.rows);
        v.layouts.entry(key).or_default().insert(id.clone(), [2, 1]);
    });
    rig.a.flush(&rig.dir);
    let holding = rig
        .conflict_copies()
        .iter()
        .filter(|n| fs::read_to_string(rig.dir.join(n)).unwrap().contains("typed outside"))
        .count();
    assert_eq!(holding, 1, "the outside text is not in exactly one copy");
}

// ---- both sides changed: the text the file replaces ----

fn copy_texts(rig: &Rig) -> String {
    rig.conflict_copies().iter().filter_map(|n| fs::read_to_string(rig.dir.join(n)).ok()).collect()
}

// A and B both hold "start"; then A changes its prompt without writing and B writes its own change.
fn both_edited() -> (Rig, String) {
    let rig = Rig::new();
    rig.a.settings(|s| {
        s.ui_flags.insert("promptHistory".into(), false);
    });
    let id = rig.a.add("Shared", "start");
    rig.settle();
    rig.a.edit(&id, |p| {
        p.text = "from A".into();
        p.notes = "note of A".into();
    });
    rig.b.edit(&id, |p| p.text = "from B".into());
    rig.b.step(&rig.dir);
    (rig, id)
}

#[test]
fn the_text_a_newer_file_replaces_is_kept_without_history() {
    let (rig, id) = both_edited();
    for _ in 0..2 {
        rig.tick(30);
        rig.a.poll(&rig.dir);
    }
    assert_eq!(rig.a.get(&id).unwrap().text, "from B");
    let copies = copy_texts(&rig);
    assert!(copies.contains("from A") && copies.contains("note of A"), "the replaced text is gone: {copies}");
    rig.settle();
    assert_eq!(rig.b.get(&id).unwrap().text, "from B");
    assert_eq!(rig.conflict_copies().len(), 1);
}

#[test]
fn a_file_changed_on_one_side_only_leaves_no_copy() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    rig.b.edit(&id, |p| p.text = "from B".into());
    rig.settle();
    assert_eq!(rig.a.get(&id).unwrap().text, "from B");
    rig.a.edit(&id, |p| p.text = "from A".into());
    rig.settle();
    assert_eq!(rig.b.get(&id).unwrap().text, "from A");
    assert!(rig.conflict_copies().is_empty(), "{:?}", rig.conflict_copies());
}

#[test]
fn a_file_is_not_imported_while_the_replaced_text_cannot_be_kept() {
    let (rig, id) = both_edited();
    rig.tick(30);
    rig.a.poll(&rig.dir);
    rig.tick(30);
    block_conflict_copies(&rig, &id);
    rig.a.poll(&rig.dir);
    assert_eq!(rig.a.get(&id).unwrap().text, "from A", "replaced with no copy of it anywhere");
    rig.tick(60);
    rig.a.poll(&rig.dir);
    assert_eq!(rig.a.get(&id).unwrap().text, "from B", "the import is not tried again");
    assert!(copy_texts(&rig).contains("from A"));
}

// The user saves an edit after the files were read and before they are applied.
struct EditMidRound<'a> {
    inst: &'a SyncInst,
    id: &'a str,
}

impl SyncRoundHost for EditMidRound<'_> {
    fn before_apply(&self) {
        self.inst.edit(self.id, |p| p.text = "typed meanwhile".into());
    }
    fn on_replace(&self, _settings: &Settings, _old: &Prompt, _updated: &Prompt) {}
    fn save(&self, _store: &Store, _prompts_changed: bool, _settings_changed: bool, _trash_changed: bool) {}
    fn rows_owed(&self) -> bool {
        false
    }
    fn on_trashed(&self, _ids: &[String]) {}
    fn write_due(&self, _store: &Store) {}
    fn notify(&self, _refresh: StoreSyncRefresh<'_>) {}
}

#[test]
fn an_edit_saved_while_the_files_were_read_is_not_replaced_unseen() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    rig.b.edit(&id, |p| p.text = "from B".into());
    rig.b.step(&rig.dir);
    rig.tick(30);
    rig.a.poll(&rig.dir);
    rig.tick(30);
    let host = EditMidRound { inst: &rig.a, id: &id };
    rig.a.run(|| sync_poll_core(&rig.a.db, &rig.dir, &host));
    assert_eq!(rig.a.get(&id).unwrap().text, "typed meanwhile");
    rig.tick(30);
    rig.a.poll(&rig.dir);
    assert_eq!(rig.a.get(&id).unwrap().text, "from B");
    assert!(copy_texts(&rig).contains("typed meanwhile"));
}

// The folder write queued by that save runs before the read files are applied.
struct WriteMidRound<'a> {
    edit: EditMidRound<'a>,
    dir: &'a Path,
}

impl SyncRoundHost for WriteMidRound<'_> {
    fn before_apply(&self) {
        self.edit.before_apply();
        self.edit.inst.flush(self.dir);
    }
    fn on_replace(&self, _settings: &Settings, _old: &Prompt, _updated: &Prompt) {}
    fn save(&self, _store: &Store, _prompts_changed: bool, _settings_changed: bool, _trash_changed: bool) {}
    fn rows_owed(&self) -> bool {
        false
    }
    fn on_trashed(&self, _ids: &[String]) {}
    fn write_due(&self, _store: &Store) {}
    fn notify(&self, _refresh: StoreSyncRefresh<'_>) {}
}

#[test]
fn a_write_between_the_read_and_the_apply_keeps_the_other_text() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    rig.b.edit(&id, |p| p.text = "from B".into());
    rig.b.step(&rig.dir);
    rig.tick(30);
    rig.a.poll(&rig.dir);
    rig.tick(30);
    let host = WriteMidRound { edit: EditMidRound { inst: &rig.a, id: &id }, dir: &rig.dir };
    rig.a.run(|| sync_poll_core(&rig.a.db, &rig.dir, &host));
    assert_eq!(rig.a.get(&id).unwrap().text, "typed meanwhile");
    assert!(copy_texts(&rig).contains("from B"), "the other machine's text was written over unseen");
}

#[test]
fn an_applied_file_is_not_read_again() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    rig.b.edit(&id, |p| p.text = "from B".into());
    rig.b.step(&rig.dir);
    for _ in 0..2 {
        rig.tick(30);
        rig.a.poll(&rig.dir);
    }
    assert_eq!(rig.a.get(&id).unwrap().text, "from B");
    let key = sync_seen_key(&leftover_of(&rig, &id));
    assert!(rig.a.run(|| sync_seen_lock().get(&key).is_some_and(|s| s.handled && s.hash != 0)));
}

#[test]
fn a_newly_imported_file_counts_as_agreed() {
    let rig = Rig::new();
    let id = rig.b.add("New", "over there");
    rig.b.step(&rig.dir);
    for _ in 0..2 {
        rig.tick(30);
        rig.a.poll(&rig.dir);
    }
    assert!(rig.a.get(&id).is_some());
    assert!(rig.a.lock().settings.sync_agreed.contains_key(&id));
}

// ---- restored and imported rows against the local agreements ----

fn switch_sync(inst: &SyncInst, on: bool) {
    inst.settings(|s| {
        s.ui_flags.insert("promptSync".into(), on);
    });
}

#[test]
fn older_prompts_imported_alone_do_not_overwrite_the_folder() {
    let mut rig = Rig::new();
    let id = rig.a.add("Shared", "old");
    rig.settle();
    let older = rig.a.lock().prompts.clone();
    rig.a.edit(&id, |p| p.text = "newer".into());
    rig.settle();
    switch_sync(&rig.a, false);
    apply_import(&mut rig.a.lock(), Backup { prompts: older, settings: Settings::default() }, true, false, &[]);
    rig.a.restart();
    switch_sync(&rig.a, true);
    rig.a.activate(&rig.dir);
    assert_eq!(rig.a.get(&id).unwrap().text, "newer", "the old row won over the folder");
    assert!(fs::read_to_string(leftover_of(&rig, &id)).unwrap().contains("newer"));
}

#[test]
fn settings_imported_alone_keep_the_local_agreements() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    switch_sync(&rig.a, false);
    rig.b.edit(&id, |p| p.text = "from B".into());
    rig.b.step(&rig.dir);
    let theirs = rig.b.lock().settings.clone();
    apply_import(&mut rig.a.lock(), Backup { prompts: vec![], settings: theirs }, false, true, &[]);
    rig.a.restart();
    switch_sync(&rig.a, true);
    rig.a.activate(&rig.dir);
    assert!(fs::read_to_string(leftover_of(&rig, &id)).unwrap().contains("from B"), "the old row overwrote the folder");
    assert_eq!(rig.a.get(&id).unwrap().text, "from B");
}

// A live database and a snapshot, each with its own settings row, restored in one scope.
fn restored_agreements(scope: &str, live: Option<HashMap<String, (u64, u64)>>) -> HashMap<String, (u64, u64)> {
    let tag = format!("agreed-{scope}-{}", live.is_some());
    let mut snapshot = Settings::default();
    snapshot.sync_agreed = HashMap::from([("x".to_string(), (2, 2))]);
    let local = live.map(|agreed| {
        let mut s = Settings::default();
        s.sync_agreed = agreed;
        s
    });
    let (target, staged) = consent_restore_pair(&tag, local.as_ref().unwrap_or(&Settings::default()), Some(&snapshot));
    if local.is_none() {
        drop(full_schema_db(&target, "target"));
    }
    restore_selective(&target, &staged, scope).unwrap();
    let after = read_settings_row(&Connection::open(&target).unwrap(), "main").unwrap();
    let _ = fs::remove_file(&target);
    let _ = fs::remove_file(&staged);
    after.sync_agreed
}

#[test]
fn a_prompt_restore_with_sync_off_forgets_the_agreements() {
    assert!(restored_agreements("data", Some(HashMap::from([("x".to_string(), (1, 1))]))).is_empty());
}

#[test]
fn a_settings_restore_keeps_the_local_agreements() {
    let local = HashMap::from([("x".to_string(), (1, 1))]);
    assert_eq!(restored_agreements("settings", Some(local.clone())), local);
    assert!(restored_agreements("settings", None).is_empty(), "a foreign map meets a machine without one");
}

// ---- a prompt that turns confidential ----

fn confidential_key() -> [u8; 32] {
    *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive")
}

#[test]
fn confidential_agreed_entry_is_dropped_and_never_written_again() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    let mut s = rig.a.lock();
    let held = s.settings.sync_agreed[&id];
    assert!(apply_prompt_secret(&mut s, &id, true, &confidential_key(), |_| false).is_err());
    assert_eq!(s.settings.sync_agreed.get(&id), Some(&held), "a failed save lost the agreement");
    apply_prompt_secret(&mut s, &id, true, &confidential_key(), |_| true).expect("encrypt");
    assert!(!s.settings.sync_agreed.contains_key(&id), "the hash of the plain text stayed");
    sync_note_agreed(&mut s, vec![(id.clone(), 1, 2)]);
    assert!(!s.settings.sync_agreed.contains_key(&id), "written again");
}

#[test]
fn confidential_agreed_leftovers_go_with_the_next_sync_and_import() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    let mut s = rig.a.lock();
    s.prompts.iter_mut().for_each(|p| p.secret = true);
    assert!(sync_note_agreed(&mut s, Vec::new()), "no save owed for the dropped entry");
    assert!(!s.settings.sync_agreed.contains_key(&id));
    let mut incoming = Settings::default();
    incoming.sync_agreed.insert(id.clone(), (1, 2));
    let prompts = s.prompts.clone();
    apply_import(&mut s, Backup { prompts, settings: incoming }, true, true, &[]);
    assert!(!s.settings.sync_agreed.contains_key(&id), "a backup brought it back");
}

#[test]
fn confidential_agreed_file_does_not_return_after_the_prompt_is_plain_again() {
    let mut rig = Rig::new();
    let id = rig.a.add("Shared", "old");
    rig.settle();
    switch_sync(&rig.a, false);
    {
        let mut s = rig.a.lock();
        let agreed = s.settings.sync_agreed[&id];
        apply_prompt_secret(&mut s, &id, true, &confidential_key(), |_| true).expect("encrypt");
        sync_remove_forgotten(&rig.dir, &[(id.clone(), agreed)]);
        apply_prompt_secret(&mut s, &id, false, &confidential_key(), |_| true).expect("decrypt");
    }
    rig.a.edit(&id, |p| p.text = "newer".into());
    rig.a.restart();
    switch_sync(&rig.a, true);
    rig.a.activate(&rig.dir);
    assert_eq!(rig.a.get(&id).unwrap().text, "newer", "the old plain text came back");
    assert!(rig.conflict_copies().is_empty(), "{}", copy_texts(&rig));
}

// The commands and the load need an app handle, so their calls are read from the source.
#[test]
fn confidential_agreed_entries_are_cleaned_by_load_export_and_the_switch() {
    assert!(include_str!("../store_load.rs").contains("sync_forget_confidential(&mut store)"));
    assert!(include_str!("../vault_export.rs").contains("sync_forget_confidential(&mut store)"));
    let unlock = include_str!("../vault_unlock.rs");
    assert!(unlock.contains("sync_remove_forgotten(") && unlock.contains("save_settings(&app, &st.settings)"));
}

// Only the exact bytes the library agreed on are removed.
#[test]
fn a_forgotten_file_edited_outside_since_is_not_removed() {
    use super::md_sync_common::{sync_tmp_dir, write_ours};
    let dir = sync_tmp_dir("forgotten-edit");
    let path = dir.join("p1.md");
    write_ours(&dir, "p1.md", "as agreed");
    let agreed = sync_hash(&std::fs::read(&path).unwrap());
    write_ours(&dir, "p1.md", "edited outside");
    sync_remove_forgotten(&dir, &[("p1".to_string(), (agreed, 0))]);
    assert!(std::fs::read_to_string(&path).is_ok_and(|t| t.contains("edited outside")), "the outside edit was deleted");
    let _ = std::fs::remove_dir_all(&dir);
}

// A write over an older file, with another program saving `late` right before the replace.
fn write_with_late_save(dir: &Path, p: &Prompt, late: &[u8]) -> usize {
    super::md_sync_common::write_ours(dir, "p1.md", "older");
    sync_write_dir_hooked(
        dir,
        std::slice::from_ref(p),
        &Settings::default(),
        &|_| false,
        None,
        true,
        &|_, _, _| {},
        &|file| std::fs::write(file, late).unwrap(),
    )
}

#[test]
fn a_save_that_lands_right_before_the_replace_is_kept_as_a_copy() {
    let dir = super::md_sync_common::sync_tmp_dir("late-save");
    let p = super::md_sync_common::sync_test_prompt();
    assert_eq!(write_with_late_save(&dir, &p, b"late save"), 0);
    let late: Vec<Vec<u8>> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("-late"))
        .map(|e| std::fs::read(e.path()).unwrap())
        .collect();
    assert_eq!(late, vec![b"late save".to_vec()], "the save made meanwhile is gone");
    let written = prompt_to_md(&p, &sync_placement_for(&p, &Settings::default()));
    assert_eq!(std::fs::read_to_string(dir.join("p1.md")).unwrap(), written);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_grew_past_the_cap_before_the_replace_is_left_alone() {
    let dir = super::md_sync_common::sync_tmp_dir("late-large");
    let p = super::md_sync_common::sync_test_prompt();
    let large = vec![b'x'; MAX_SYNC_MD_BYTES as usize + 1];
    assert_eq!(write_with_late_save(&dir, &p, &large), 1, "the write is tried again");
    assert_eq!(std::fs::metadata(dir.join("p1.md")).unwrap().len(), large.len() as u64);
    let _ = std::fs::remove_dir_all(&dir);
}

// What the app's own round host keeps of a text a file replaces.
#[test]
fn a_replaced_name_text_or_variant_stays_as_a_restore_point() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE prompt_versions(id INTEGER PRIMARY KEY AUTOINCREMENT, prompt_id TEXT NOT NULL, ts INTEGER NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL, variants TEXT NOT NULL DEFAULT '');")
        .unwrap();
    let kept = |id: &str, history_off: bool, change: &dyn Fn(&mut Prompt)| -> i64 {
        let mut settings = Settings::default();
        if history_off {
            settings.ui_flags.insert("promptHistory".to_string(), false);
        }
        let mut old = sync_blank_prompt(id.to_string());
        old.text = "typed in the app".into();
        let mut updated = old.clone();
        change(&mut updated);
        sync_keep_replaced(|| Some(&conn), &settings, &old, &updated);
        conn.query_row("SELECT COUNT(*) FROM prompt_versions WHERE prompt_id = ?1", [id], |r| r.get(0)).unwrap()
    };
    assert_eq!(kept("text", false, &|p| p.text = "from the file".into()), 1);
    assert_eq!(kept("variant", false, &|p| p.variants = vec!["from the file".into()]), 1);
    assert_eq!(kept("tag", false, &|p| p.tags = vec!["from the file".into()]), 0);
    assert_eq!(kept("off", true, &|p| p.text = "from the file".into()), 0);
}

// The library turns out to be only partly readable after the files were read.
struct LockedMidRound<'a> {
    inst: &'a SyncInst,
}

impl SyncRoundHost for LockedMidRound<'_> {
    fn before_apply(&self) {
        self.inst.lock().prompts_locked = true;
    }
    fn on_replace(&self, _settings: &Settings, _old: &Prompt, _updated: &Prompt) {}
    fn save(&self, _store: &Store, _prompts_changed: bool, _settings_changed: bool, _trash_changed: bool) {}
    fn rows_owed(&self) -> bool {
        false
    }
    fn on_trashed(&self, _ids: &[String]) {}
    fn write_due(&self, _store: &Store) {}
    fn notify(&self, _refresh: StoreSyncRefresh<'_>) {}
}

#[test]
fn a_library_that_could_not_be_read_takes_no_file_and_reads_it_again_later() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    rig.b.edit(&id, |p| p.text = "from B".into());
    rig.b.step(&rig.dir);
    let file = rig.dir.join(format!("{id}.md"));
    let written = fs::read_to_string(&file).unwrap();
    rig.tick(30);
    rig.a.poll(&rig.dir);
    rig.tick(30);
    let host = LockedMidRound { inst: &rig.a };
    rig.a.run(|| sync_poll_core(&rig.a.db, &rig.dir, &host));
    assert!(rig.a.lock().prompts_locked, "the round reached the apply step");
    assert_eq!(rig.a.get(&id).unwrap().text, "start");
    // A round that starts with the library locked changes nothing either.
    rig.tick(30);
    rig.a.poll(&rig.dir);
    assert_eq!(rig.a.get(&id).unwrap().text, "start");
    assert_eq!(fs::read_to_string(&file).unwrap(), written);
    rig.a.lock().prompts_locked = false;
    rig.tick(30);
    rig.a.poll(&rig.dir);
    assert_eq!(rig.a.get(&id).unwrap().text, "from B");
}

// The user deletes the prompt while the round is reading the changed files.
struct DeleteMidRound<'a> {
    inst: &'a SyncInst,
    id: &'a str,
}

impl SyncRoundHost for DeleteMidRound<'_> {
    fn before_apply(&self) {
        self.inst.delete(self.id);
    }
    fn on_replace(&self, _settings: &Settings, _old: &Prompt, _updated: &Prompt) {}
    fn save(&self, _store: &Store, _prompts_changed: bool, _settings_changed: bool, _trash_changed: bool) {}
    fn rows_owed(&self) -> bool {
        false
    }
    fn on_trashed(&self, _ids: &[String]) {}
    fn write_due(&self, _store: &Store) {}
    fn notify(&self, _refresh: StoreSyncRefresh<'_>) {}
}

#[test]
fn an_outside_edit_outlives_a_delete_made_while_it_was_read() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    rig.b.edit(&id, |p| p.text = "from B".into());
    rig.b.step(&rig.dir);
    let file = rig.dir.join(format!("{id}.md"));
    rig.tick(30);
    rig.a.poll(&rig.dir);
    rig.tick(30);
    let host = DeleteMidRound { inst: &rig.a, id: &id };
    rig.a.run(|| sync_poll_core(&rig.a.db, &rig.dir, &host));
    assert!(rig.a.in_trash(&id), "the round reached the apply step");
    rig.a.flush(&rig.dir);
    assert!(fs::read_to_string(&file).is_ok_and(|t| t.contains("from B")), "the edit left the folder unread");
    rig.tick(30);
    rig.a.poll(&rig.dir);
    assert_eq!(rig.a.get(&id).map(|p| p.text), Some("from B".to_string()));
}

#[test]
fn a_folder_that_comes_back_is_read_before_it_is_written() {
    let mut rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    rig.a.restart();
    let away = rig.dir.with_extension("away");
    fs::rename(&rig.dir, &away).unwrap();
    rig.a.start(&rig.dir);
    fs::rename(&away, &rig.dir).unwrap();
    rig.b.edit(&id, |p| p.text = "from B".into());
    rig.b.step(&rig.dir);
    let file = rig.dir.join(format!("{id}.md"));
    // A save gets in ahead of the next round.
    assert_eq!(rig.a.flush(&rig.dir), 1, "the write waits");
    assert!(fs::read_to_string(&file).unwrap().contains("from B"), "the older text went over the newer file");
    assert!(rig.conflict_copies().is_empty());
    rig.tick(30);
    rig.a.poll(&rig.dir);
    rig.tick(30);
    rig.a.poll(&rig.dir);
    assert_eq!(rig.a.get(&id).unwrap().text, "from B");
    assert_eq!(rig.a.flush(&rig.dir), 0);
    // A folder that does not exist is still made by the write.
    let mut other = Rig::new();
    other.a.add("Mine", "text");
    other.a.restart();
    fs::remove_dir_all(&other.dir).unwrap();
    other.a.start(&other.dir);
    assert_eq!(other.a.flush(&other.dir), 0);
    assert!(other.dir.is_dir());
}

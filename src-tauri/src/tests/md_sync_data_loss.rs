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

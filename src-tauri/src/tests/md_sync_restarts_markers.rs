use super::*;
use super::md_sync_multi_common::*;

#[test]
fn multi_a_delete_made_just_before_closing_the_app_is_not_undone_on_the_next_start() {
    let mut rig = Rig::new();
    let id = rig.a.add("Doomed", "gone for good");
    rig.settle();
    assert!(leftover_of(&rig, &id).exists());
    // The user deletes it and the app closes before the folder write ran.
    rig.a.delete(&id);
    rig.a.restart();
    rig.a.start(&rig.dir);
    rig.settle();
    assert!(rig.a.in_trash(&id), "the deleted prompt left the trash after a restart");
    assert!(rig.a.get(&id).is_none(), "the deleted prompt came back into the grid");
    assert!(rig.b.get(&id).is_none(), "the deleted prompt is still live on B");
    assert!(!leftover_of(&rig, &id).exists(), "the file of a deleted prompt stayed in the folder");
}

#[test]
fn multi_a_delete_made_while_the_feature_was_off_is_not_undone_by_switching_it_on() {
    let mut rig = Rig::new();
    let id = rig.a.add("Old", "text");
    rig.settle();
    // The feature is switched off, the prompt deleted, the feature switched on again.
    rig.a.settings(|s| {
        s.ui_flags.insert("promptSync".to_string(), false);
    });
    rig.a.delete(&id);
    // The app ran without the feature, so nothing remembers the folder.
    rig.a.restart();
    rig.a.settings(|s| {
        s.ui_flags.insert("promptSync".to_string(), true);
    });
    rig.a.activate(&rig.dir);
    rig.settle();
    assert!(rig.a.in_trash(&id), "switching the feature on restored a deleted prompt");
    assert!(rig.a.get(&id).is_none());
}

#[test]
fn multi_a_machine_offline_for_over_thirty_days_does_not_pull_a_deleted_prompt_out_of_the_trash() {
    let rig = Rig::new();
    let id = rig.a.add("Old news", "same text");
    rig.settle();
    // A is off. B deletes the prompt and the marker is written.
    rig.b.delete(&id);
    rig.b.step(&rig.dir);
    rig.tick(3);
    rig.b.step(&rig.dir);
    assert!(rig.dir.join(format!("{id}.deleted")).exists());
    // Thirty-one days later B runs a round, the marker expires and is swept.
    rig.tick(31 * 86400);
    rig.b.settings(|_| {});
    rig.b.step(&rig.dir);
    rig.tick(3);
    rig.b.step(&rig.dir);
    assert!(!rig.dir.join(format!("{id}.deleted")).exists(), "the old marker was not swept");
    // A comes back, saves something, and writes the prompt's file again unchanged.
    rig.a.settings(|_| {});
    rig.a.step(&rig.dir);
    rig.tick(3);
    rig.b.step(&rig.dir);
    rig.tick(3);
    rig.b.step(&rig.dir);
    assert!(rig.b.in_trash(&id), "a stale machine's untouched file restored the prompt on B");
    assert!(rig.b.get(&id).is_none());
}

#[test]
fn multi_an_edit_of_a_prompt_the_other_side_deleted_long_ago_still_restores_it() {
    let rig = Rig::new();
    let id = rig.a.add("Old news", "same text");
    rig.settle();
    rig.b.delete(&id);
    rig.b.step(&rig.dir);
    rig.tick(3);
    rig.b.step(&rig.dir);
    rig.tick(31 * 86400);
    rig.b.settings(|_| {});
    rig.b.step(&rig.dir);
    rig.tick(3);
    rig.b.step(&rig.dir);
    // A edits the prompt after all that time: that is a decision, not a leftover.
    rig.a.edit(&id, |p| p.text = "new words".into());
    rig.settle();
    assert_eq!(rig.b.get(&id).map(|p| p.text), Some("new words".to_string()), "an edited file did not restore the prompt");
    assert!(!rig.b.in_trash(&id));
}

#[test]
fn multi_a_leftover_file_of_a_deleted_prompt_is_cleaned_up_when_its_owner_starts_again() {
    let mut rig = Rig::new();
    let id = rig.a.add("Crashed", "left over");
    rig.a.step(&rig.dir);
    let bytes = fs::read(leftover_of(&rig, &id)).unwrap();
    rig.a.delete(&id);
    rig.tick(3);
    rig.a.step(&rig.dir);
    rig.tick(3);
    rig.a.step(&rig.dir);
    fs::write(leftover_of(&rig, &id), &bytes).unwrap();
    rig.a.restart();
    rig.a.start(&rig.dir);
    rig.tick(3);
    rig.a.step(&rig.dir);
    rig.tick(3);
    rig.a.step(&rig.dir);
    assert!(!leftover_of(&rig, &id).exists(), "the leftover file stayed");
    assert!(rig.dir.join(format!("{id}.deleted")).exists(), "the delete marker went missing");
    assert!(rig.a.in_trash(&id));
}

#[test]
fn multi_a_save_in_the_first_seconds_after_start_keeps_the_newer_folder_text() {
    let mut rig = Rig::new();
    let x = rig.a.add("Shared", "yesterday");
    let y = rig.a.add("Other", "o");
    rig.settle();
    // B is closed over night and A changes X.
    rig.b.restart();
    rig.a.edit(&x, |p| p.text = "today".into());
    rig.a.step(&rig.dir);
    rig.tick(10);
    // B opens and saves something else before its first poll came round.
    rig.b.start(&rig.dir);
    rig.b.edit(&y, |p| p.text = "o2".into());
    rig.b.flush(&rig.dir);
    let file = fs::read_to_string(leftover_of(&rig, &x)).unwrap();
    assert!(file.contains("today"), "the older library overwrote the newer folder text:\n{file}");
    assert!(rig.conflict_copies().is_empty(), "the newer text was pushed into a conflict copy: {:?}", rig.conflict_copies());
    rig.settle();
    assert_eq!(rig.b.get(&x).map(|p| p.text), Some("today".to_string()));
    assert_eq!(rig.a.get(&x).map(|p| p.text), Some("today".to_string()));
    rig.assert_converged();
}

#[test]
fn multi_nothing_is_written_to_the_folder_before_its_first_read_is_done() {
    let rig = Rig::new();
    let id = rig.a.add("Held back", "x");
    rig.a.state.booting.store(true, Ordering::SeqCst);
    assert!(rig.a.flush(&rig.dir) > 0, "a write before the first read must count as failed so it is retried");
    assert!(!leftover_of(&rig, &id).exists(), "the folder was written before it was read");
    rig.a.state.booting.store(false, Ordering::SeqCst);
    assert_eq!(rig.a.flush(&rig.dir), 0);
    assert!(leftover_of(&rig, &id).exists());
}

#[test]
fn multi_a_writer_whose_clock_is_far_behind_still_deletes_on_the_other_machine() {
    let rig = Rig::new();
    let id = rig.a.add("Clocked", "x");
    rig.settle();
    // B's clock was reset: its delete marker is dated forty days before A's now.
    rig.b.skew(-40 * 86400);
    rig.b.delete(&id);
    rig.settle();
    assert!(rig.a.in_trash(&id), "A ignored a delete marker from a slow clock");
    assert!(rig.b.in_trash(&id), "B got the prompt back from a slow clock");
    assert!(rig.a.get(&id).is_none() && rig.b.get(&id).is_none());
    assert!(!leftover_of(&rig, &id).exists(), "the file of the deleted prompt came back");
}

#[test]
fn multi_a_reader_whose_clock_is_far_ahead_does_not_sweep_a_fresh_delete_marker() {
    let rig = Rig::new();
    let id = rig.a.add("Clocked", "x");
    rig.settle();
    rig.a.skew(40 * 86400);
    rig.b.delete(&id);
    rig.settle();
    assert!(rig.a.in_trash(&id), "A ignored a fresh delete marker because its own clock runs ahead");
    assert!(rig.dir.join(format!("{id}.deleted")).exists(), "A swept a fresh delete marker");
    assert!(!leftover_of(&rig, &id).exists());
}

#[test]
fn multi_a_file_left_beside_a_delete_marker_is_not_imported_by_a_machine_that_never_had_it() {
    let rig = Rig::new();
    let id = rig.a.add("Crashed", "left over");
    rig.a.step(&rig.dir);
    let bytes = fs::read(leftover_of(&rig, &id)).unwrap();
    rig.a.delete(&id);
    rig.tick(3);
    rig.a.step(&rig.dir);
    assert!(rig.dir.join(format!("{id}.deleted")).exists());
    assert!(!leftover_of(&rig, &id).exists());
    // A crash between writing the marker and removing the file leaves both.
    fs::write(leftover_of(&rig, &id), &bytes).unwrap();
    rig.tick(3);
    rig.b.step(&rig.dir);
    rig.tick(3);
    rig.b.step(&rig.dir);
    rig.tick(3);
    rig.b.step(&rig.dir);
    assert!(rig.b.get(&id).is_none(), "B imported a prompt that was deleted");
    assert_eq!(rig.b.count(), 0);
}

#[test]
fn multi_making_a_prompt_confidential_takes_it_off_the_other_machine_and_undoing_it_brings_it_back() {
    let rig = Rig::new();
    let id = rig.a.add("Maybe secret", "plain words");
    rig.settle();
    assert!(rig.b.get(&id).is_some());
    rig.a.edit(&id, |p| p.secret = true);
    rig.settle();
    assert!(!leftover_of(&rig, &id).exists(), "a confidential prompt has a file in the folder");
    assert!(rig.b.get(&id).is_none(), "B kept a prompt A made confidential");
    assert!(rig.b.in_trash(&id), "B dropped the prompt instead of trashing it");
    assert!(rig.a.get(&id).is_some_and(|p| p.secret));
    rig.a.edit(&id, |p| p.secret = false);
    rig.settle();
    assert!(rig.b.get(&id).is_some(), "B did not get the prompt back after A made it plain again");
    assert!(!rig.b.in_trash(&id));
    rig.assert_converged();
}

#[test]
fn multi_two_machines_that_name_their_first_view_differently_agree_on_one_id() {
    let rig = Rig::new();
    rig.b.settings(|s| {
        s.views[0].id = "bmain".to_string();
        s.active_view = "bmain".to_string();
    });
    let ia = rig.a.add("Tile A", "a");
    put_in_view(&rig.a, "main", &ia, [0, 0]);
    let ib = rig.b.add("Tile B", "b");
    put_in_view(&rig.b, "bmain", &ib, [1, 0]);
    // Both write their files, and both read the other's before either writes again.
    rig.a.flush(&rig.dir);
    rig.b.flush(&rig.dir);
    rig.tick(3);
    rig.a.poll(&rig.dir);
    rig.b.poll(&rig.dir);
    rig.tick(3);
    rig.a.poll(&rig.dir);
    rig.b.poll(&rig.dir);
    rig.a.flush(&rig.dir);
    rig.b.flush(&rig.dir);
    rig.settle();
    assert_eq!(view_names(&rig.a), vec!["Main".to_string()]);
    assert_eq!(view_names(&rig.b), vec!["Main".to_string()]);
    // The files carry one view id, and it stays put once the machines have agreed.
    let ids_in_files = |rig: &Rig| -> Vec<String> {
        [&ia, &ib]
            .iter()
            .map(|id| {
                let text = std::fs::read_to_string(rig.dir.join(format!("{id}.md"))).unwrap_or_default();
                text.lines().find(|l| l.starts_with("view_id:")).unwrap_or("").to_string()
            })
            .collect()
    };
    let first = ids_in_files(&rig);
    assert!(!first[0].is_empty() && first[0] == first[1], "the two files name different view ids: {first:?}");
    for _ in 0..3 {
        rig.settle();
    }
    assert_eq!(ids_in_files(&rig), first, "the view id kept changing between the machines");
    rig.assert_converged();
}

#[test]
fn multi_two_machines_switching_the_feature_on_at_the_same_moment_end_up_with_both_libraries() {
    let rig = Rig::new();
    let x = rig.a.add("From A", "a");
    let y = rig.b.add("From B", "b");
    rig.a.activate(&rig.dir);
    rig.b.activate(&rig.dir);
    rig.settle();
    assert!(rig.a.get(&y).is_some() && rig.b.get(&x).is_some(), "a library did not arrive on the other machine");
    rig.assert_converged();
}

#[test]
fn multi_delete_markers_that_did_not_change_are_not_read_again_every_round() {
    let rig = Rig::new();
    let ids: Vec<String> = (0..5).map(|n| rig.a.add(&format!("Prompt {n}"), "text")).collect();
    rig.settle();
    for id in &ids {
        rig.a.delete(id);
    }
    rig.settle();
    for id in &ids {
        assert!(rig.b.in_trash(id), "B did not follow the delete");
    }
    let reads = |inst: &SyncInst| inst.run(|| sync_state().tomb_reads.load(Ordering::SeqCst));
    let (a0, b0) = (reads(&rig.a), reads(&rig.b));
    for _ in 0..3 {
        rig.cycle();
    }
    assert_eq!(reads(&rig.a), a0, "A read unchanged delete markers again");
    assert_eq!(reads(&rig.b), b0, "B read unchanged delete markers again");
}

#[test]
fn multi_a_prompt_purged_before_its_delete_marker_was_written_stays_gone_after_a_restart() {
    let mut rig = Rig::new();
    let id = rig.a.add("Doomed", "gone for good");
    rig.settle();
    assert!(leftover_of(&rig, &id).exists());
    // Deleted and purged while no folder write ran (the folder was away), then a poll round.
    rig.a.delete(&id);
    purge_from_trash(&rig.a, &id);
    rig.tick(3);
    rig.a.poll(&rig.dir);
    // Closed and opened again, folder back.
    rig.a.restart();
    rig.a.start(&rig.dir);
    rig.settle();
    assert!(rig.a.get(&id).is_none(), "the purged prompt came back on A as a new prompt");
    assert!(rig.b.get(&id).is_none(), "the purged prompt came back on B");
    assert!(!leftover_of(&rig, &id).exists(), "the file of a purged prompt stayed in the folder");
    assert!(rig.dir.join(format!("{id}.deleted")).exists(), "the delete marker of a purged prompt was never written");
    assert!(!rig.a.lock().settings.sync_trash_marks.contains_key(&id), "an owed mark outlived its marker");
}

#[test]
fn multi_an_owed_mark_of_a_purged_prompt_with_no_file_left_is_let_go() {
    let rig = Rig::new();
    let id = rig.a.add("Short lived", "never written");
    rig.a.delete(&id);
    purge_from_trash(&rig.a, &id);
    assert_eq!(rig.a.lock().settings.sync_trash_marks.get(&id), Some(&0));
    rig.tick(3);
    rig.a.poll(&rig.dir);
    assert!(!rig.a.lock().settings.sync_trash_marks.contains_key(&id), "an owed mark with nothing to mark stayed");
}

// ---- a delete marker's first sighting survives restarts ----

#[test]
fn multi_a_delete_marker_expires_on_a_machine_that_restarts_every_few_weeks() {
    let mut rig = Rig::new();
    let id = rig.a.add("Old news", "text");
    rig.settle();
    rig.b.delete(&id);
    rig.settle();
    let marker = rig.dir.join(format!("{id}.deleted"));
    assert!(marker.exists());
    // A is restarted every twenty days and saves something each time.
    for n in 1..=4 {
        rig.tick(20 * 86400);
        rig.a.restart();
        rig.a.start(&rig.dir);
        rig.a.settings(|_| {});
        rig.a.step(&rig.dir);
        rig.tick(3);
        rig.a.step(&rig.dir);
        if n == 1 {
            assert!(marker.exists(), "the marker went before it was thirty days old");
        }
    }
    assert!(!marker.exists(), "a restart every few weeks kept the delete marker for good");
}

// ---- a marker that cannot be removed holds the write back ----

#[cfg(windows)]
#[test]
fn multi_a_restored_prompt_is_not_written_while_its_old_delete_marker_cannot_be_removed() {
    use std::os::windows::fs::OpenOptionsExt;
    let rig = Rig::new();
    let id = rig.a.add("Back again", "text");
    rig.settle();
    rig.b.delete(&id);
    rig.settle();
    let marker = rig.dir.join(format!("{id}.deleted"));
    assert!(marker.exists() && rig.a.in_trash(&id));
    rig.a.restore(&id);
    // Something holds the marker open without letting it be deleted (a virus scanner, a sync client).
    let held = fs::OpenOptions::new().read(true).share_mode(3).open(&marker).unwrap();
    rig.tick(3);
    let failed = rig.a.flush(&rig.dir);
    assert!(failed > 0, "a write that could not clear the marker was counted as done");
    assert!(!leftover_of(&rig, &id).exists(), "the prompt was written beside a marker that was still there");
    drop(held);
    rig.tick(3);
    assert_eq!(rig.a.flush(&rig.dir), 0);
    assert!(leftover_of(&rig, &id).exists(), "the write did not go through once the marker could be removed");
    assert!(!marker.exists());
}

// ---- a restored backup wins over the folder once ----

#[test]
fn multi_a_restored_library_is_not_undone_by_the_folder() {
    let mut rig = Rig::new();
    let edited = rig.a.add("Edited", "old text");
    let deleted = rig.a.add("Deleted", "bring me back");
    rig.settle();
    let backup = rig.a.lock().prompts.clone();
    rig.a.edit(&edited, |p| p.text = "newer text".to_string());
    rig.a.delete(&deleted);
    rig.settle();
    let marker = sync_tomb_path(&rig.dir, &deleted);
    assert!(marker.exists());
    // What a restore leaves behind for the next start.
    {
        let mut s = rig.a.lock();
        s.prompts = backup;
        s.trash.clear();
        s.settings.sync_tomb_seen.clear();
        s.settings.sync_trash_marks.clear();
        s.settings.sync_restore_owed = true;
    }
    rig.a.restart();
    rig.a.start(&rig.dir);
    assert_eq!(rig.a.get(&edited).unwrap().text, "old text", "the newer file undid the restore");
    assert!(rig.a.get(&deleted).is_some(), "the delete marker undid the restore");
    assert!(!rig.a.in_trash(&deleted));
    assert!(!marker.exists(), "the marker of a restored prompt stayed");
    assert!(!rig.a.lock().settings.sync_restore_owed);
    let kept = std::fs::read_dir(&rig.dir)
        .unwrap()
        .flatten()
        .filter(|e| sync_is_conflict_copy_of(&e.file_name().to_string_lossy(), &edited))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect::<Vec<_>>();
    assert!(kept.iter().any(|c| c.contains("newer text")), "the replaced text was not kept: {kept:?}");
    rig.settle();
    assert_eq!(rig.a.get(&edited).unwrap().text, "old text");
    assert_eq!(rig.b.get(&edited).unwrap().text, "old text");
    assert!(rig.b.get(&deleted).is_some(), "B did not get the restored prompt back");
}

#[test]
fn multi_a_restore_that_cannot_reach_the_folder_reads_nothing_until_it_has_written() {
    let mut rig = Rig::new();
    let id = rig.a.add("Edited", "old text");
    rig.settle();
    let backup = rig.a.lock().prompts.clone();
    rig.a.edit(&id, |p| p.text = "newer text".to_string());
    rig.settle();
    {
        let mut s = rig.a.lock();
        s.prompts = backup;
        s.settings.sync_restore_owed = true;
    }
    rig.a.restart();
    // Another program holds the file's lock, so the write over it cannot happen yet.
    let lock = sync_lock_path(&leftover_of(&rig, &id));
    std::fs::write(&lock, lock_text(&local_host_name(), std::process::id(), unix_ns_now())).unwrap();
    rig.a.start(&rig.dir);
    assert!(rig.a.lock().settings.sync_restore_owed, "the debt was let go without the write");
    assert_eq!(rig.a.get(&id).unwrap().text, "old text", "the folder was read before it was written");
    std::fs::remove_file(&lock).unwrap();
    rig.a.poll(&rig.dir);
    assert!(!rig.a.lock().settings.sync_restore_owed);
    assert_eq!(rig.a.get(&id).unwrap().text, "old text");
}

#[test]
fn multi_a_restore_the_folder_keeps_refusing_is_tried_less_often() {
    let mut rig = Rig::new();
    let id = rig.a.add("Edited", "old text");
    rig.settle();
    let backup = rig.a.lock().prompts.clone();
    rig.a.edit(&id, |p| p.text = "newer text".to_string());
    rig.settle();
    {
        let mut s = rig.a.lock();
        s.prompts = backup;
        s.settings.sync_restore_owed = true;
    }
    rig.a.restart();
    let lock = sync_lock_path(&leftover_of(&rig, &id));
    std::fs::write(&lock, lock_text(&local_host_name(), std::process::id(), unix_ns_now())).unwrap();
    rig.a.start(&rig.dir);
    let stuck = |rig: &Rig| rig.a.run(|| sync_restore_stuck(&rig.a.lock().settings));
    assert!(!stuck(&rig), "one refused write is no reason for a message yet");
    for _ in 0..SYNC_FAIL_MAX {
        rig.a.poll(&rig.dir);
    }
    assert!(stuck(&rig), "the settings never learn that the folder refuses the restored library");
    std::fs::remove_file(&lock).unwrap();
    rig.a.poll(&rig.dir);
    assert!(rig.a.lock().settings.sync_restore_owed, "a refused write was still tried every round");
    for _ in 0..SYNC_PAUSED_FACTOR {
        rig.a.poll(&rig.dir);
    }
    assert!(!rig.a.lock().settings.sync_restore_owed, "the write was never tried again");
    assert!(!stuck(&rig), "the message outlives the write");
    assert_eq!(rig.a.get(&id).unwrap().text, "old text");
}

#[test]
fn multi_a_restore_blocked_by_an_open_file_keeps_only_one_copy_of_it() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut rig = Rig::new();
    let id = rig.a.add("Edited", "old text");
    rig.settle();
    let backup = rig.a.lock().prompts.clone();
    rig.a.edit(&id, |p| p.text = "newer text".to_string());
    rig.settle();
    {
        let mut s = rig.a.lock();
        s.prompts = backup;
        s.settings.sync_restore_owed = true;
    }
    rig.a.restart();
    // Readable by others, but not replaceable while this handle is open.
    let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(leftover_of(&rig, &id)).unwrap();
    rig.a.start(&rig.dir);
    rig.a.poll(&rig.dir);
    rig.a.poll(&rig.dir);
    assert!(rig.a.lock().settings.sync_restore_owed);
    assert_eq!(rig.conflict_copies().len(), 1, "every try kept another copy");
    drop(held);
    rig.a.poll(&rig.dir);
    assert!(!rig.a.lock().settings.sync_restore_owed);
    assert_eq!(rig.a.get(&id).unwrap().text, "old text");
}

#[test]
fn multi_switching_sync_on_drops_a_restore_still_owed() {
    let mut rig = Rig::new();
    let id = rig.a.add("Edited", "old text");
    rig.settle();
    let backup = rig.a.lock().prompts.clone();
    rig.a.edit(&id, |p| p.text = "newer text".to_string());
    rig.settle();
    // Restored while the folder refused the write, then the feature was switched off.
    {
        let mut s = rig.a.lock();
        s.prompts = backup;
        s.settings.sync_restore_owed = true;
    }
    rig.a.restart();
    assert_eq!(rig.a.activate(&rig.dir), 0);
    assert!(!rig.a.lock().settings.sync_restore_owed);
    assert_eq!(rig.a.get(&id).unwrap().text, "newer text", "the old library was written over the folder");
}

#[test]
fn multi_a_folder_change_drops_the_restore_owed_to_the_old_folder() {
    let rig = Rig::new();
    let dir_of = |s: &Settings| PathBuf::from(s.ui_texts.get("syncDir").cloned().unwrap_or_default());
    {
        let mut s = rig.a.lock();
        s.settings.ui_texts.insert("syncDir".into(), "C:/sync-old".into());
        s.settings.sync_restore_owed = true;
    }
    let set = |dir: &str, saved: bool| set_sync_dir_core(&rig.a.db, dir, &|_| saved, &dir_of, |_, _| 0);
    // Picking the same folder again, as after its drive came back, keeps the debt.
    set("C:/Sync-Old", true).unwrap();
    assert!(rig.a.lock().settings.sync_restore_owed, "the same folder lost the restore");
    assert!(set("C:/sync-new", false).is_err());
    assert!(rig.a.lock().settings.sync_restore_owed, "a change that was not saved lost the restore");
    set("C:/sync-new", true).unwrap();
    assert!(!rig.a.lock().settings.sync_restore_owed, "the restored library would overwrite the new folder");
}

#[test]
fn multi_a_start_and_a_switch_on_copy_no_picture_data() {
    let rig = Rig::new();
    let id = rig.a.add("Shot", "with a picture");
    rig.a.edit(&id, |p| p.image = "data:image/png;base64,QUJD".into());
    let pictures = std::cell::Cell::new(None);
    rig.a.run(|| {
        sync_activate_core(&rig.a.db, &rig.dir, &RigHost(&rig.a), &|prompts, _| {
            pictures.set(Some(prompts.iter().filter(|p| !p.image.is_empty()).count()));
            0
        })
    });
    assert_eq!(pictures.get(), Some(0), "the switch-on copied picture data");
    assert!(!rig.a.get(&id).unwrap().image.is_empty());
    let src = include_str!("../md_sync_activate.rs");
    assert!(!src.contains("prompts.clone()") && !src.contains("trash.clone()"), "picture data is copied under the store lock");
}

// ---- a library that is ahead of its file ----

// The shared folder cannot be reached: it is moved aside and a file sits where it was, so
// nothing can be written there either.
fn take_folder_away(dir: &Path) -> PathBuf {
    let away = dir.with_extension("away");
    std::fs::rename(dir, &away).unwrap();
    std::fs::write(dir, "not a folder").unwrap();
    away
}

fn bring_folder_back(dir: &Path, away: &Path) {
    std::fs::remove_file(dir).unwrap();
    std::fs::rename(away, dir).unwrap();
}

fn file_text(rig: &Rig, id: &str) -> String {
    std::fs::read_to_string(leftover_of(rig, id)).unwrap()
}

// An edit that never reached the folder, then the app is closed: the text and notes on A.
fn edit_that_never_reaches_the_folder() -> (Rig, String, PathBuf) {
    let mut rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    let away = take_folder_away(&rig.dir);
    rig.a.edit(&id, |p| {
        p.text = "edited in the app".into();
        p.notes = "a new note".into();
    });
    assert!(rig.a.flush(&rig.dir) > 0, "the folder is away, the write must fail");
    rig.a.restart();
    (rig, id, away)
}

fn assert_the_edit_won(rig: &Rig, id: &str) {
    let kept = rig.a.get(id).unwrap();
    assert_eq!(kept.text, "edited in the app", "the old file replaced the newer edit");
    assert_eq!(kept.notes, "a new note", "the old file replaced the newer notes");
    let file = file_text(rig, id);
    assert!(file.contains("edited in the app") && file.contains("a new note"), "the edit never reached the folder:\n{file}");
    assert_eq!(rig.b.get(id).unwrap().text, "edited in the app");
    rig.assert_converged();
}

#[test]
fn multi_an_edit_that_never_reached_the_folder_survives_the_next_start() {
    let (rig, id, away) = edit_that_never_reaches_the_folder();
    bring_folder_back(&rig.dir, &away);
    rig.a.start(&rig.dir);
    rig.settle();
    assert_the_edit_won(&rig, &id);
}

#[test]
fn multi_an_edit_survives_a_folder_that_is_back_only_after_the_start() {
    let (rig, id, away) = edit_that_never_reaches_the_folder();
    rig.a.start(&rig.dir);
    bring_folder_back(&rig.dir, &away);
    rig.settle();
    assert_the_edit_won(&rig, &id);
}

// The app is gone right after the save, before the folder write ran.
#[test]
fn multi_a_crash_before_the_folder_write_keeps_the_moved_tile_and_the_edit() {
    let mut rig = Rig::new();
    let id = rig.a.add("Tile", "start");
    let place = |s: &mut Settings, cell: [u32; 2]| {
        let view = &mut s.views[0];
        if !view.members.contains(&id) {
            view.members.push(id.clone());
        }
        view.layouts.entry(grid_key(view.cols, view.rows)).or_default().insert(id.clone(), cell);
    };
    let cell_of = |inst: &SyncInst| {
        let s = inst.lock();
        let view = &s.settings.views[0];
        view.layouts[&grid_key(view.cols, view.rows)][&id]
    };
    rig.a.settings(|s| place(s, [0, 0]));
    rig.settle();
    rig.a.settings(|s| place(s, [2, 1]));
    rig.a.edit(&id, |p| p.text = "edited before the crash".into());
    rig.a.restart();
    rig.a.start(&rig.dir);
    rig.settle();
    assert_eq!(cell_of(&rig.a), [2, 1], "the next start moved the tile back");
    assert_eq!(rig.a.get(&id).unwrap().text, "edited before the crash");
    assert_eq!(cell_of(&rig.b), [2, 1], "the move never reached the other machine");
    assert_eq!(rig.b.get(&id).unwrap().text, "edited before the crash");
    rig.assert_converged();
}

#[test]
fn multi_edits_made_while_the_sync_was_off_survive_switching_it_on() {
    let mut rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    rig.a.settings(|s| {
        s.ui_flags.insert("promptSync".to_string(), false);
    });
    rig.a.edit(&id, |p| {
        p.text = "edited in the app".into();
        p.notes = "a new note".into();
    });
    rig.a.restart();
    rig.a.settings(|s| {
        s.ui_flags.insert("promptSync".to_string(), true);
    });
    assert_eq!(rig.a.activate(&rig.dir), 0);
    rig.settle();
    assert_the_edit_won(&rig, &id);
}

// Another program changes the file while the app holds an edit the folder never got.
#[test]
fn multi_an_outside_change_beside_an_unsynced_edit_loses_neither_text() {
    for restart in [false, true] {
        let mut rig = Rig::new();
        let id = rig.a.add("Shared", "start");
        rig.settle();
        rig.a.edit(&id, |p| p.text = "edited in the app".into());
        rig.a.dirty.store(false, Ordering::SeqCst);
        let outside = file_text(&rig, &id).replace("start", "changed by another program");
        std::fs::write(leftover_of(&rig, &id), outside).unwrap();
        if restart {
            rig.a.restart();
            rig.a.start(&rig.dir);
        }
        rig.settle();
        assert!(rig.holds_text("edited in the app"), "the app's text is gone (restart: {restart})");
        assert!(rig.holds_text("changed by another program"), "the outside text is gone (restart: {restart})");
    }
}

#[test]
fn multi_the_agreed_versions_stay_with_a_settings_reset_and_go_with_the_folder() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    let held = rig.a.lock().settings.clone();
    assert!(held.sync_agreed.contains_key(&id), "a written file left no agreed version");
    assert!(settings_after_reset(&held).sync_agreed.contains_key(&id), "a reset forgot the agreed versions");
    let elsewhere = sync_tmp_dir("multi-agreed-elsewhere");
    let to = elsewhere.to_string_lossy().into_owned();
    let dir_of = |s: &Settings| s.ui_texts.get("syncDir").map(PathBuf::from).unwrap_or_else(|| rig.dir.clone());
    assert!(set_sync_dir_core(&rig.a.db, &to, &|_| false, &dir_of, |_, _| 0).is_err());
    assert!(rig.a.lock().settings.sync_agreed.contains_key(&id), "a switch that failed dropped them");
    set_sync_dir_core(&rig.a.db, &to, &|_| true, &dir_of, |_, _| 0).unwrap();
    assert!(rig.a.lock().settings.sync_agreed.is_empty(), "nothing is agreed with another folder");
    let _ = std::fs::remove_dir_all(&elsewhere);
}

// ---- deletes made while the feature is off ----

fn switch_feature(inst: &SyncInst, on: bool) {
    inst.lock().settings.ui_flags.insert("promptSync".to_string(), on);
}

fn off_deletes(inst: &SyncInst) -> usize {
    let settings = serde_json::to_value(&inst.lock().settings).unwrap();
    settings.get("sync_off_deletes").and_then(|v| v.as_array()).map_or(0, |a| a.len())
}

#[test]
fn multi_a_prompt_deleted_and_purged_while_the_feature_was_off_stays_deleted() {
    let mut rig = Rig::new();
    let id = rig.a.add("Old", "text");
    rig.settle();
    switch_feature(&rig.a, false);
    rig.a.delete(&id);
    purge_from_trash(&rig.a, &id);
    rig.a.restart();
    switch_feature(&rig.a, true);
    rig.a.activate(&rig.dir);
    rig.settle();
    assert!(rig.a.get(&id).is_none(), "a purged prompt came back from the folder");
    assert!(!leftover_of(&rig, &id).exists(), "the file of a deleted prompt stayed in the folder");
    assert!(rig.dir.join(format!("{id}.deleted")).exists(), "no delete marker replaced the file");
    assert!(rig.b.get(&id).is_none(), "the deleted prompt is still live on B");
    assert_eq!(off_deletes(&rig.a), 0);
}

#[test]
fn multi_a_prompt_in_the_trash_at_switch_on_does_not_return_after_its_purge() {
    let mut rig = Rig::new();
    let id = rig.a.add("Old", "text");
    rig.settle();
    switch_feature(&rig.a, false);
    // Edited and then deleted while off: the file still holds the text from before.
    rig.a.edit(&id, |p| p.text = "edited while off".into());
    rig.a.delete(&id);
    rig.a.restart();
    switch_feature(&rig.a, true);
    rig.a.activate(&rig.dir);
    rig.settle();
    assert!(rig.a.get(&id).is_none(), "the old file restored a deleted prompt");
    assert!(rig.a.in_trash(&id));
    assert!(!leftover_of(&rig, &id).exists(), "the file of a deleted prompt stayed in the folder");
    purge_from_trash(&rig.a, &id);
    rig.a.restart();
    rig.a.start(&rig.dir);
    rig.settle();
    assert!(rig.a.get(&id).is_none(), "a purged prompt came back from the folder");
}

#[test]
fn multi_a_prompt_restored_while_the_feature_was_off_keeps_its_file() {
    let rig = Rig::new();
    let id = rig.a.add("Back", "text");
    let other = rig.a.add("Back too", "more");
    rig.settle();
    switch_feature(&rig.a, false);
    rig.a.delete(&id);
    rig.a.delete(&other);
    crate::trash::restore_trashed_core(&mut rig.a.lock(), &id, |_| true).unwrap();
    let placed = vec![PromptPlacement { id: other.clone(), ..Default::default() }];
    crate::trash::restore_placed_core(&mut rig.a.lock(), &placed, |_| true).unwrap();
    assert_eq!(off_deletes(&rig.a), 0, "a restored prompt is still remembered as deleted");
    switch_feature(&rig.a, true);
    rig.a.activate(&rig.dir);
    rig.settle();
    for id in [&id, &other] {
        assert!(rig.a.get(id).is_some());
        assert!(leftover_of(&rig, id).exists());
    }
}

#[test]
fn multi_a_folder_that_is_away_keeps_the_deletes_for_the_next_switch_on() {
    let rig = Rig::new();
    let id = rig.a.add("Old", "text");
    rig.settle();
    switch_feature(&rig.a, false);
    rig.a.delete(&id);
    switch_feature(&rig.a, true);
    rig.a.run(|| sync_start_core(&rig.a.db, &rig.dir.join("away"), &RigHost(&rig.a)));
    assert_eq!(off_deletes(&rig.a), 1, "an unreachable folder dropped the remembered delete");
}

#[test]
fn the_deletes_remembered_while_off_are_capped_and_skip_confidential_prompts() {
    let mut settings = Settings::default();
    let mut hidden = sync_blank_prompt("hidden".to_string());
    hidden.secret = true;
    sync_owe_marker(&mut settings, &hidden);
    for i in 0..2005 {
        sync_owe_marker(&mut settings, &sync_blank_prompt(format!("p{i}")));
    }
    let kept = serde_json::to_value(&settings).unwrap();
    let ids = kept["sync_off_deletes"].as_array().expect("nothing remembered");
    assert_eq!(ids.len(), 2000);
    assert_eq!(ids[0], "p5", "the oldest ids drop out first");
    assert_eq!(ids[1999], "p2004");
    assert!(settings.sync_trash_marks.is_empty());
    let reset = serde_json::to_value(crate::settings_cmds::settings_after_reset(&settings)).unwrap();
    assert_eq!(reset["sync_off_deletes"], kept["sync_off_deletes"], "a settings reset forgot the deletes");
}

#[test]
fn multi_a_start_with_the_feature_off_does_not_forget_what_was_deleted() {
    let mut rig = Rig::new();
    let id = rig.a.add("Old", "text");
    rig.settle();
    switch_feature(&rig.a, false);
    rig.a.edit(&id, |p| p.text = "edited while off".into());
    rig.a.delete(&id);
    // The app is opened once more before the feature is switched on again.
    rig.a.restart();
    rig.a.start(&rig.dir);
    switch_feature(&rig.a, true);
    rig.a.activate(&rig.dir);
    rig.settle();
    assert!(rig.a.get(&id).is_none(), "the old file restored a deleted prompt");
    assert!(rig.a.in_trash(&id));
    assert!(!leftover_of(&rig, &id).exists());
}

// The folder is on a drive that is missing when the app starts and comes back later.
fn start_without_the_folder(rig: &mut Rig) {
    let away = rig.dir.with_extension("away");
    fs::rename(&rig.dir, &away).unwrap();
    rig.a.restart();
    rig.a.start(&rig.dir);
    rig.a.poll(&rig.dir);
    fs::rename(&away, &rig.dir).unwrap();
    rig.settle();
}

#[test]
fn multi_a_folder_that_returns_while_the_app_runs_does_not_bring_deletes_back() {
    for off in [true, false] {
        let mut rig = Rig::new();
        let id = rig.a.add("Old", "text");
        rig.settle();
        switch_feature(&rig.a, !off);
        rig.a.delete(&id);
        purge_from_trash(&rig.a, &id);
        switch_feature(&rig.a, true);
        start_without_the_folder(&mut rig);
        assert!(rig.a.get(&id).is_none(), "a purged prompt came back with the folder (off: {off})");
        assert!(rig.b.get(&id).is_none(), "the deleted prompt is still live on B (off: {off})");
        assert!(!leftover_of(&rig, &id).exists(), "the file stayed (off: {off})");
        assert_eq!(off_deletes(&rig.a), 0);
    }
}

#[test]
fn multi_a_file_edited_after_the_purge_is_kept_as_a_copy() {
    for start_while_off in [false, true] {
        let mut rig = Rig::new();
        let id = rig.a.add("Old", "text");
        let plain = rig.a.add("Plain", "plain text");
        rig.settle();
        switch_feature(&rig.a, false);
        for id in [&id, &plain] {
            rig.a.delete(id);
            purge_from_trash(&rig.a, id);
        }
        let file = leftover_of(&rig, &id);
        let edited = fs::read_to_string(&file).unwrap().replace("text", "written in the folder");
        fs::write(&file, edited).unwrap();
        rig.a.restart();
        if start_while_off {
            rig.a.start(&rig.dir);
        }
        switch_feature(&rig.a, true);
        rig.a.activate(&rig.dir);
        let texts: Vec<String> = fs::read_dir(&rig.dir).unwrap().flatten().filter_map(|e| fs::read_to_string(e.path()).ok()).collect();
        let held = texts.iter().any(|t| t.contains("written in the folder")) || rig.a.texts().iter().any(|t| t.contains("written in the folder"));
        assert!(held, "the edit is gone (started while off: {start_while_off})");
        assert!(!texts.iter().any(|t| t.contains("plain text")), "an untouched file left a copy");
    }
}

#[test]
fn multi_a_restored_file_that_arrives_before_its_marker_is_removed_is_read_later() {
    let rig = Rig::new();
    let id = rig.a.add("Back", "comes back");
    rig.settle();
    let content = file_text(&rig, &id);
    rig.a.delete(&id);
    rig.settle();
    assert!(rig.b.in_trash(&id));
    fs::write(leftover_of(&rig, &id), content).unwrap();
    for _ in 0..3 {
        rig.tick(3);
        rig.b.poll(&rig.dir);
    }
    assert!(rig.b.get(&id).is_none(), "a file beside a live marker was imported");
    fs::remove_file(sync_tomb_path(&rig.dir, &id)).unwrap();
    for _ in 0..3 {
        rig.tick(3);
        rig.b.poll(&rig.dir);
    }
    assert!(rig.b.get(&id).is_some(), "the file skipped beside the marker was never read again");
}

#[test]
fn multi_a_write_given_up_while_the_folder_was_away_is_made_when_it_returns() {
    let rig = Rig::new();
    rig.a.add("There", "already written");
    rig.settle();
    let away = take_folder_away(&rig.dir);
    let id = rig.a.add("New", "made while away");
    for _ in 0..SYNC_WRITE_RETRIES + 3 {
        rig.tick(3);
        rig.a.step(&rig.dir);
    }
    bring_folder_back(&rig.dir, &away);
    for _ in 0..3 {
        rig.tick(3);
        rig.a.step(&rig.dir);
    }
    assert!(leftover_of(&rig, &id).exists(), "the write was dropped for good");
}

#[test]
fn multi_a_file_deleted_by_hand_is_written_again() {
    let rig = Rig::new();
    let id = rig.a.add("Kept", "its tile stays");
    rig.settle();
    fs::remove_file(leftover_of(&rig, &id)).unwrap();
    for _ in 0..4 {
        rig.tick(3);
        rig.a.step(&rig.dir);
    }
    assert!(leftover_of(&rig, &id).exists());
    assert!(rig.a.get(&id).is_some());
}

#[test]
fn multi_a_restore_made_while_the_folder_was_away_survives_a_restart() {
    for batch in [false, true] {
        let mut rig = Rig::new();
        let id = rig.a.add("Back", "restored while away");
        rig.settle();
        rig.a.delete(&id);
        rig.settle();
        let away = take_folder_away(&rig.dir);
        if batch {
            let placed = vec![PromptPlacement { id: id.clone(), ..Default::default() }];
            crate::trash::restore_placed_core(&mut rig.a.lock(), &placed, |_| true).unwrap();
        } else {
            crate::trash::restore_trashed_core(&mut rig.a.lock(), &id, |_| true).unwrap();
        }
        rig.a.restart();
        rig.a.start(&rig.dir);
        bring_folder_back(&rig.dir, &away);
        rig.settle();
        assert!(rig.a.get(&id).is_some(), "the restore was undone (batch: {batch})");
        assert!(rig.b.get(&id).is_some(), "the other machine never got the restore (batch: {batch})");
        assert!(rig.a.lock().settings.sync_unmarks.is_empty(), "the marker removal stayed owed");
    }
}

#[test]
fn multi_the_plain_file_of_a_deleted_confidential_prompt_goes_at_the_next_start() {
    for purged in [false, true] {
        let mut rig = Rig::new();
        let id = rig.a.add("Secret now", "readable text");
        rig.settle();
        // Made confidential and deleted before any write could remove the file.
        rig.a.edit(&id, |p| p.secret = true);
        rig.a.delete(&id);
        if purged {
            rig.a.lock().trash.retain(|p| p.id != id);
        }
        rig.a.restart();
        rig.a.start(&rig.dir);
        assert!(!leftover_of(&rig, &id).exists(), "purged {purged}: the readable file stayed in the folder");
        assert!(rig.a.get(&id).is_none(), "purged {purged}: the file was read back as a new prompt");
        assert!(rig.a.lock().settings.sync_secret_files.is_empty());
    }
}

// Deletes a prompt under the rig's folder while a second folder holds an older copy of its file.
fn deleted_with_an_old_copy_elsewhere(rig: &mut Rig, other: &Path) -> String {
    let id = rig.a.add("Doomed", "gone for good");
    rig.settle();
    let copy = other.join(format!("{id}.md"));
    fs::copy(leftover_of(rig, &id), &copy).unwrap();
    age_file(&copy, 3600);
    rig.a.delete(&id);
    rig.settle();
    id
}

fn one_machine_rounds(rig: &Rig, dir: &Path) {
    for _ in 0..4 {
        rig.tick(3);
        rig.a.step(dir);
    }
}

#[test]
fn multi_another_folder_with_an_old_copy_does_not_bring_a_deleted_prompt_back() {
    let mut rig = Rig::new();
    let other = sync_tmp_dir("other-folder");
    let id = deleted_with_an_old_copy_elsewhere(&mut rig, &other);
    rig.a.activate(&other);
    one_machine_rounds(&rig, &other);
    assert!(rig.a.in_trash(&id), "the old copy in another folder restored the prompt");
    assert!(!other.join(format!("{id}.md")).exists(), "the old copy stayed in the folder");
    assert!(other.join(format!("{id}.deleted")).exists(), "the other folder got no delete marker");
    assert!(rig.conflict_copies().is_empty());
    rig.a.activate(&rig.dir);
    one_machine_rounds(&rig, &rig.dir);
    assert!(rig.a.in_trash(&id), "going back to the first folder restored the prompt");
    let _ = fs::remove_dir_all(&other);
}

#[test]
fn multi_a_file_edited_after_the_delete_in_another_folder_restores_the_prompt() {
    let mut rig = Rig::new();
    let other = sync_tmp_dir("newer-folder");
    let id = deleted_with_an_old_copy_elsewhere(&mut rig, &other);
    let copy = other.join(format!("{id}.md"));
    let text = fs::read_to_string(&copy).unwrap().replace("gone for good", "edited since");
    fs::write(&copy, text).unwrap();
    let later = SystemTime::now() + Duration::from_secs(3600);
    fs::OpenOptions::new().write(true).open(&copy).unwrap().set_modified(later).unwrap();
    rig.a.activate(&other);
    one_machine_rounds(&rig, &other);
    assert_eq!(rig.a.get(&id).map(|p| p.text), Some("edited since".to_string()));
    let _ = fs::remove_dir_all(&other);
}

#[test]
fn multi_a_restore_made_in_another_folder_removes_the_marker_on_return() {
    let mut rig = Rig::new();
    let other = sync_tmp_dir("elsewhere");
    let id = deleted_with_an_old_copy_elsewhere(&mut rig, &other);
    let marker = rig.dir.join(format!("{id}.deleted"));
    assert!(marker.exists());
    rig.a.activate(&other);
    one_machine_rounds(&rig, &other);
    crate::trash::restore_trashed_core(&mut rig.a.lock(), &id, |_| true).unwrap();
    one_machine_rounds(&rig, &other);
    rig.a.activate(&rig.dir);
    one_machine_rounds(&rig, &rig.dir);
    assert!(rig.a.get(&id).is_some(), "the marker of the first folder trashed the restored prompt again");
    assert!(!marker.exists(), "the marker stayed in the first folder");
    let _ = fs::remove_dir_all(&other);
}

#[test]
fn multi_the_same_folder_at_a_new_path_keeps_its_marks() {
    let rig = Rig::new();
    let moved = sync_tmp_dir("moved");
    let id = rig.a.add("Doomed", "gone for good");
    rig.settle();
    rig.a.delete(&id);
    rig.settle();
    for e in fs::read_dir(&rig.dir).unwrap().flatten() {
        fs::copy(e.path(), moved.join(e.file_name())).unwrap();
    }
    let marks = rig.a.lock().settings.sync_trash_marks.clone();
    rig.a.activate(&moved);
    one_machine_rounds(&rig, &moved);
    assert!(rig.a.in_trash(&id));
    assert_eq!(rig.a.lock().settings.sync_trash_marks, marks);
    let _ = fs::remove_dir_all(&moved);
}

// A delete still owed when the folder gets its id for the first time: the update from a version
// without ids, and a sync switched on while the folder was away.
#[test]
fn multi_a_delete_owed_before_the_folder_had_an_id_still_reaches_it() {
    for before in ["", "unknown"] {
        let mut rig = Rig::new();
        let id = rig.a.add("Doomed", "gone for good");
        rig.settle();
        rig.a.delete(&id);
        {
            let mut store = rig.a.lock();
            store.settings.sync_folder.id = if before.is_empty() { String::new() } else { "?".to_string() };
            store.settings.sync_folder.others.clear();
            store.settings.sync_trash_marks.insert(id.clone(), 0);
        }
        rig.a.restart();
        rig.a.start(&rig.dir);
        rig.settle();
        assert!(rig.a.in_trash(&id), "{before}: the file in the folder restored the prompt");
        assert!(rig.b.get(&id).is_none(), "{before}: the delete never reached the other machine");
    }
}

#[test]
fn multi_a_file_renamed_only_in_case_stays_one_prompt() {
    let rig = Rig::new();
    let id = rig.a.add("Renamed", "one text");
    rig.settle();
    let upper = id.to_ascii_uppercase();
    assert_ne!(upper, id);
    fs::rename(rig.dir.join(format!("{id}.md")), rig.dir.join(format!("{upper}.md"))).unwrap();
    rig.settle();
    assert_eq!((rig.a.count(), rig.b.count()), (1, 1), "the renamed file became a second prompt");
    rig.a.flush(&rig.dir);
    assert_eq!(rig.files().len(), 1, "the sweep removed the renamed file of a live prompt");
    rig.a.edit(&id, |p| p.text = "two".to_string());
    rig.settle();
    assert_eq!(rig.b.get(&id).map(|p| p.text), Some("two".to_string()));
    assert_eq!((rig.a.count(), rig.b.count()), (1, 1));
    assert!(!rig.dir.join(format!("{id}.deleted")).exists());
}

#[test]
fn multi_an_old_copy_that_arrives_after_the_folder_switch_stays_deleted() {
    let mut rig = Rig::new();
    let other = sync_tmp_dir("late-copy");
    let id = deleted_with_an_old_copy_elsewhere(&mut rig, &other);
    let copy = other.join(format!("{id}.md"));
    let held = other.join("held-back");
    fs::rename(&copy, &held).unwrap();
    rig.a.activate(&other);
    one_machine_rounds(&rig, &other);
    // The cloud client delivers it only now, with a text the trashed prompt does not have.
    let text = fs::read_to_string(&held).unwrap().replace("gone for good", "an older text");
    fs::write(&held, text).unwrap();
    age_file(&held, 3600);
    fs::rename(&held, &copy).unwrap();
    one_machine_rounds(&rig, &other);
    assert!(rig.a.in_trash(&id), "the late old copy restored the prompt");
    assert!(!copy.exists(), "the old copy stayed in the folder");
    assert!(other.join(format!("{id}.deleted")).exists(), "the folder got no delete marker");
    let kept = fs::read_dir(&other)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(".conflict-"))
        .any(|e| fs::read_to_string(e.path()).is_ok_and(|c| c.contains("an older text")));
    assert!(kept, "the differing text was not kept beside it");
    let _ = fs::remove_dir_all(&other);
}

#[test]
fn multi_a_restore_survives_a_restart_before_the_next_write() {
    let mut rig = Rig::new();
    let id = rig.a.add("Back again", "text");
    rig.settle();
    rig.b.delete(&id);
    rig.settle();
    let marker = rig.dir.join(format!("{id}.deleted"));
    assert!(marker.exists() && rig.a.in_trash(&id));
    rig.a.restore(&id);
    // Closed before the queued write ran: the delete marker is still in the folder.
    rig.a.restart();
    rig.tick(3);
    rig.a.start(&rig.dir);
    rig.settle();
    assert!(rig.a.get(&id).is_some(), "the restored prompt went back to the trash");
    assert!(!marker.exists(), "the old delete marker stayed in the folder");
}

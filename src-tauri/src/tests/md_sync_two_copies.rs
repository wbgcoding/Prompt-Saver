use super::*;
use super::md_sync_multi_common::*;

#[test]
fn multi_a_prompt_created_on_a_appears_on_b() {
    let rig = Rig::new();
    let id = rig.a.add("Greeting", "Hello there");
    rig.settle();
    let on_b = rig.b.get(&id).expect("B should have imported the prompt");
    assert_eq!(on_b.name, "Greeting");
    assert_eq!(on_b.text, "Hello there");
    rig.assert_converged();
}

#[test]
fn multi_an_edit_on_one_side_reaches_the_other() {
    let rig = Rig::new();
    let id = rig.a.add("Greeting", "Hello there");
    rig.settle();
    rig.b.edit(&id, |p| p.text = "Hello again".into());
    rig.settle();
    assert_eq!(rig.a.get(&id).unwrap().text, "Hello again");
    rig.assert_converged();
}

#[test]
fn multi_both_edit_the_same_prompt_in_one_round_and_no_text_is_lost() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    rig.a.edit(&id, |p| p.text = "version from A".into());
    rig.b.edit(&id, |p| p.text = "version from B".into());
    rig.settle();
    assert!(rig.holds_text("version from A"), "A's edit is gone");
    assert!(rig.holds_text("version from B"), "B's edit is gone");
    rig.assert_converged();
}

#[test]
fn multi_a_prompt_moved_to_another_folder_on_a_follows_on_b() {
    let rig = Rig::new();
    rig.a.settings(|s| s.views.push(test_view("v1")));
    let id = rig.a.add("Movable", "text");
    rig.a.settings(|s| {
        assert!(sync_join_tile_folder(s, &id, "Work", "#ff0000", "v1", Some([1, 1])));
    });
    rig.settle();
    let tile_folder = |inst: &SyncInst| {
        let s = inst.lock();
        sync_placement_for(&s.prompts[0], &s.settings).tile_folder
    };
    assert_eq!(tile_folder(&rig.b), "Work");
    rig.a.settings(|s| {
        assert!(sync_join_tile_folder(s, &id, "Home", "#00ff00", "v1", Some([3, 3])));
    });
    rig.settle();
    assert_eq!(tile_folder(&rig.b), "Home", "B did not follow the move");
    assert_eq!(tile_folder(&rig.a), "Home");
    rig.assert_converged();
}

#[test]
fn multi_two_prompts_with_the_same_title_stay_two_prompts() {
    let rig = Rig::new();
    let x = rig.a.add("Same title", "from A");
    let y = rig.b.add("Same title", "from B");
    rig.settle();
    assert_eq!(rig.a.count(), 2);
    assert_eq!(rig.b.count(), 2);
    assert_eq!(rig.a.get(&y).unwrap().text, "from B");
    assert_eq!(rig.b.get(&x).unwrap().text, "from A");
    rig.assert_converged();
}

#[test]
fn multi_a_file_cut_inside_its_header_is_never_imported() {
    let rig = Rig::new();
    rig.a.add("Real", "fine");
    rig.settle();
    fs::write(rig.dir.join("halfbaked.md"), "---\nname: Half\ncolor: \ntags: \nno").unwrap();
    rig.settle();
    assert!(rig.a.get("halfbaked").is_none() && rig.b.get("halfbaked").is_none());
    assert_eq!(rig.a.count(), 1);
}

#[test]
fn multi_two_hundred_prompts_cross_in_one_go() {
    let rig = Rig::new();
    for i in 0..200 {
        rig.a.add(&format!("Prompt {i}"), &format!("body {i}\nsecond line"));
    }
    rig.settle();
    assert_eq!(rig.b.count(), 200);
    rig.assert_converged();
}

#[test]
fn multi_a_rename_that_only_changes_the_case_crosses() {
    let rig = Rig::new();
    rig.a.settings(|s| s.views.push(test_view("v1")));
    let id = rig.a.add("hello world", "text");
    rig.a.settings(|s| {
        assert!(sync_join_tile_folder(s, &id, "work", "#ff0000", "v1", Some([1, 1])));
    });
    rig.settle();
    rig.a.edit(&id, |p| p.name = "Hello World".into());
    rig.a.settings(|s| {
        assert!(sync_join_tile_folder(s, &id, "Work", "#ff0000", "v1", Some([1, 1])));
    });
    rig.settle();
    assert_eq!(rig.b.get(&id).unwrap().name, "Hello World");
    let folders = rig.b.lock().settings.tile_folders.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
    assert_eq!(folders.len(), 1, "a case-only rename made a second folder: {folders:?}");
    rig.assert_converged();
}

#[test]
fn multi_an_editor_that_saves_with_a_bom_is_read() {
    let rig = Rig::new();
    let id = rig.a.add("Plain", "before");
    rig.settle();
    let path = rig.dir.join(format!("{id}.md"));
    let text = fs::read_to_string(&path).unwrap().replace("before", "after the editor");
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(text.as_bytes());
    fs::write(&path, bytes).unwrap();
    rig.settle();
    assert_eq!(rig.a.get(&id).unwrap().text, "after the editor");
    assert_eq!(rig.b.get(&id).unwrap().text, "after the editor");
    rig.assert_converged();
}

#[test]
fn multi_a_file_in_another_encoding_is_kept_not_overwritten_silently() {
    let rig = Rig::new();
    let id = rig.a.add("Plain", "before");
    rig.settle();
    let path = rig.dir.join(format!("{id}.md"));
    // An editor that saved the file as UTF-16.
    let text = fs::read_to_string(&path).unwrap().replace("before", "utf sixteen words");
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(text.encode_utf16().flat_map(|u| u.to_le_bytes()));
    fs::write(&path, &bytes).unwrap();
    rig.a.edit(&id, |p| p.text = "changed in the app".into());
    rig.settle();
    let kept = rig.conflict_copies().iter().any(|n| fs::read(rig.dir.join(n)).map(|b| b == bytes).unwrap_or(false));
    assert!(kept, "the file the poll could not read was overwritten without a copy");
    rig.assert_converged();
}

#[test]
fn multi_a_read_only_file_is_written_once_it_is_writable_again() {
    let rig = Rig::new();
    let id = rig.a.add("Guarded", "first");
    rig.settle();
    let path = rig.dir.join(format!("{id}.md"));
    let mut perm = fs::metadata(&path).unwrap().permissions();
    perm.set_readonly(true);
    fs::set_permissions(&path, perm.clone()).unwrap();
    rig.a.edit(&id, |p| p.text = "second".into());
    for _ in 0..3 {
        rig.cycle();
    }
    // Whatever happened meanwhile, nothing half-written may sit in the folder.
    let on_disk = fs::read_to_string(&path).unwrap();
    assert!(on_disk.ends_with('\n') && on_disk.starts_with("---\n"), "damaged file: {on_disk:?}");
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    fs::set_permissions(&path, perm).unwrap();
    rig.settle();
    assert_eq!(rig.b.get(&id).unwrap().text, "second");
    rig.assert_converged();
}

#[test]
fn multi_a_folder_that_vanishes_and_returns_loses_nothing() {
    let rig = Rig::new();
    let x = rig.a.add("One", "first");
    let y = rig.b.add("Two", "second");
    rig.settle();
    let hold = sync_tmp_dir("multi-hold");
    for e in fs::read_dir(&rig.dir).unwrap().flatten() {
        fs::copy(e.path(), hold.join(e.file_name())).unwrap();
    }
    fs::remove_dir_all(&rig.dir).unwrap();
    for _ in 0..8 {
        rig.cycle();
    }
    assert!(rig.a.get(&x).is_some() && rig.a.get(&y).is_some(), "A dropped prompts when the folder vanished");
    assert!(rig.b.get(&x).is_some() && rig.b.get(&y).is_some(), "B dropped prompts when the folder vanished");
    fs::create_dir_all(&rig.dir).unwrap();
    for e in fs::read_dir(&hold).unwrap().flatten() {
        fs::copy(e.path(), rig.dir.join(e.file_name())).unwrap();
    }
    rig.settle();
    assert_eq!(rig.a.count(), 2);
    rig.assert_converged();
    let _ = fs::remove_dir_all(&hold);
}

#[test]
fn multi_a_folder_that_vanishes_is_rewritten_by_an_edit_and_the_other_side_follows() {
    let rig = Rig::new();
    let x = rig.a.add("One", "first");
    let y = rig.b.add("Two", "second");
    rig.settle();
    fs::remove_dir_all(&rig.dir).unwrap();
    rig.a.edit(&x, |p| p.text = "first, edited".into());
    rig.settle();
    assert_eq!(rig.b.get(&x).unwrap().text, "first, edited");
    assert!(rig.a.get(&y).is_some() && rig.b.get(&y).is_some());
    rig.assert_converged();
}

#[test]
fn multi_a_save_on_b_does_not_push_back_a_file_that_is_still_arriving() {
    let rig = Rig::new();
    let p1 = rig.a.add("One", "one");
    let p2 = rig.a.add("Two", "two");
    let p3 = rig.a.add("Three", "three");
    rig.settle();
    // A edits three prompts; over a cloud folder p3 lands and settles on B before p1 does.
    rig.a.edit(&p3, |p| p.text = "three from A".into());
    rig.tick(3);
    rig.a.step(&rig.dir);
    rig.tick(3);
    rig.b.poll(&rig.dir);
    rig.tick(3);
    rig.a.edit(&p1, |p| p.text = "one from A".into());
    rig.a.step(&rig.dir);
    // An unrelated save on B while p1 has not been read yet.
    rig.b.edit(&p2, |p| p.text = "two from B".into());
    rig.tick(3);
    rig.b.step(&rig.dir);
    rig.settle();
    assert_eq!(rig.b.get(&p1).unwrap().text, "one from A", "B reverted A's edit");
    assert_eq!(rig.a.get(&p1).unwrap().text, "one from A");
    assert_eq!(rig.a.get(&p3).unwrap().text, "three from A");
    assert_eq!(rig.a.get(&p2).unwrap().text, "two from B", "B's own change was lost");
    assert!(rig.conflict_copies().is_empty(), "a conflict copy appeared: {:?}", rig.conflict_copies());
    rig.assert_converged();
}

#[test]
fn multi_activating_with_an_older_library_does_not_push_it_back_into_the_folder() {
    let mut rig = Rig::new();
    let id = rig.a.add("Shared", "old text");
    rig.settle();
    // B's copy of the app is restored from an older state and switches the feature on
    // against a folder that already moved on.
    rig.b.restart();
    rig.a.edit(&id, |p| p.text = "new text".into());
    rig.tick(3);
    rig.a.step(&rig.dir);
    rig.tick(3);
    assert_eq!(rig.b.activate(&rig.dir), 0);
    rig.settle();
    assert_eq!(rig.b.get(&id).unwrap().text, "new text", "the folder's newer text was overwritten");
    assert_eq!(rig.a.get(&id).unwrap().text, "new text");
    assert!(rig.conflict_copies().is_empty(), "a conflict copy appeared: {:?}", rig.conflict_copies());
    rig.assert_converged();
}

#[test]
fn multi_a_prompt_deleted_on_a_is_gone_on_b_and_never_comes_back() {
    let rig = Rig::new();
    let id = rig.a.add("Doomed", "short lived");
    let keep = rig.a.add("Stays", "survivor");
    rig.settle();
    assert!(rig.b.get(&id).is_some());
    rig.a.delete(&id);
    rig.settle();
    assert!(rig.b.get(&id).is_none(), "B still has the deleted prompt");
    assert!(rig.a.get(&id).is_none(), "the deleted prompt came back on A");
    assert!(rig.b.in_trash(&id), "B should have trashed its copy, not dropped it");
    assert!(rig.b.get(&keep).is_some());
    rig.assert_converged();
}

#[test]
fn multi_b_edits_a_prompt_a_has_deleted_and_the_edit_survives() {
    let rig = Rig::new();
    let id = rig.a.add("Contested", "original");
    rig.settle();
    rig.a.delete(&id);
    rig.a.step(&rig.dir);
    rig.tick(3);
    // B has not seen the delete yet and edits.
    rig.b.edit(&id, |p| p.text = "edited after the delete".into());
    rig.settle();
    assert!(rig.holds_text("edited after the delete"), "B's edit was lost");
    // Whichever side wins, both end in the same state.
    rig.assert_converged();
}

#[test]
fn multi_clocks_ten_minutes_apart_still_converge() {
    let rig = Rig::new();
    rig.a.skew(-600);
    rig.b.skew(600);
    let id = rig.a.add("Skewed", "one");
    rig.settle();
    rig.b.edit(&id, |p| p.text = "two".into());
    rig.settle();
    rig.a.edit(&id, |p| p.text = "three".into());
    rig.settle();
    assert_eq!(rig.b.get(&id).unwrap().text, "three");
    let gone = rig.a.add("Skewed away", "x");
    rig.settle();
    rig.b.delete(&gone);
    rig.settle();
    assert!(rig.a.get(&gone).is_none(), "the delete did not cross the skew");
    rig.assert_converged();
}

#[test]
fn multi_a_restored_prompt_comes_back_on_b_although_b_trashed_it() {
    let rig = Rig::new();
    let id = rig.a.add("Back again", "restored text");
    rig.settle();
    rig.a.delete(&id);
    rig.settle();
    assert!(rig.b.in_trash(&id));
    rig.a.restore(&id);
    rig.settle();
    assert!(rig.a.get(&id).is_some(), "the restored prompt vanished again on A");
    assert!(rig.dir.join(format!("{id}.md")).exists(), "the restored prompt has no file");
    assert!(!rig.dir.join(format!("{id}.deleted")).exists(), "the old delete marker stayed and would trash it elsewhere");
    // A restore is newer than the delete marker B acted on: B takes the prompt out of its trash.
    assert!(!rig.b.in_trash(&id), "B kept the prompt in its trash after A restored it");
    assert_eq!(rig.b.get(&id).map(|p| p.text), Some("restored text".to_string()));
    rig.assert_converged();
}

#[test]
fn multi_a_prompt_trashed_on_b_alone_stays_there_while_nobody_touches_its_file() {
    let rig = Rig::new();
    let id = rig.a.add("Mine", "x");
    rig.settle();
    rig.b.delete(&id);
    rig.settle();
    rig.settle();
    assert!(rig.a.in_trash(&id), "A kept a prompt B deleted");
    assert!(rig.b.in_trash(&id), "B's delete was undone by a file nobody changed");
    assert!(!rig.dir.join(format!("{id}.md")).exists());
}

#[test]
fn multi_a_delete_marker_expires_after_thirty_days_and_a_young_one_stays() {
    let rig = Rig::new();
    let id = rig.a.add("Gone", "x");
    rig.settle();
    rig.a.delete(&id);
    rig.settle();
    let tomb = rig.dir.join(format!("{id}.deleted"));
    assert!(tomb.exists(), "the delete left no marker");
    rig.tick(29 * 86400);
    rig.settle();
    assert!(tomb.exists(), "the marker went before its time");
    rig.tick(2 * 86400);
    rig.a.settings(|_| {});
    rig.settle();
    assert!(!tomb.exists(), "the marker outlived its thirty days");
    rig.assert_converged();
}

#[test]
fn multi_a_delete_marker_does_not_trash_a_confidential_prompt_of_the_same_id() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "x");
    rig.settle();
    rig.b.edit(&id, |p| p.secret = true);
    rig.a.delete(&id);
    rig.settle();
    assert!(rig.b.get(&id).is_some_and(|p| p.secret), "B's confidential prompt was trashed by a remote delete");
}

#[test]
fn multi_leaving_a_folder_removes_the_delete_markers_it_holds_and_names_a_stranger() {
    let rig = Rig::new();
    let id = rig.a.add("Gone", "x");
    rig.settle();
    rig.a.delete(&id);
    rig.settle();
    fs::write(rig.dir.join("abc.deleted"), "not a time").unwrap();
    let scan = sync_dir_scan(&rig.dir);
    assert_eq!(scan.foreign, vec!["abc.deleted".to_string()]);
    assert!(scan.ours.iter().any(|p| p.file_name().is_some_and(|n| n.to_string_lossy() == format!("{id}.deleted"))));
}

#[test]
fn multi_a_rig_removes_its_shared_folder_when_it_goes_away() {
    let rig = Rig::new();
    rig.a.add("Scratch", "x");
    rig.settle();
    let dir = rig.dir.clone();
    assert!(dir.is_dir());
    drop(rig);
    assert!(!dir.exists(), "the rig left its folder in the temp dir");
}

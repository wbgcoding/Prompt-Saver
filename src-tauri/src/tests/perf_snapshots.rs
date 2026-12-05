// Per-round work that used to scale with the whole library: the missing-files snapshot and the
// delete marker pass.
use super::*;

fn plain(id: String) -> Prompt {
    let mut p = sync_blank_prompt(id.clone());
    p.name = format!("Prompt {id}");
    p
}

#[test]
fn the_missing_files_snapshot_holds_only_prompts_with_a_path() {
    let mut prompts: Vec<Prompt> = (0..1000).map(|i| plain(format!("m{i:04}"))).collect();
    prompts[10].file_path = r"C:\docs\a.pdf".into();
    prompts[500].icon_path = r"C:\icons\b.gif".into();
    prompts[999].file_path = r"C:\docs\c.pdf".into();
    prompts[999].icon_path = r"C:\icons\c.gif".into();
    let entries = missing_file_entries(&prompts);
    let ids: Vec<&str> = entries.iter().map(|(id, _, _)| id.as_str()).collect();
    assert_eq!(ids, ["m0010", "m0500", "m0999"]);
    assert_eq!(entries[0], ("m0010".to_string(), r"C:\docs\a.pdf".to_string(), String::new()));
    assert_eq!(entries[2].2, r"C:\icons\c.gif");
    // The answer is the one the full snapshot gave: a prompt without a path is never missing.
    let full: Vec<(String, String, String)> = prompts.iter().map(|p| (p.id.clone(), p.file_path.clone(), p.icon_path.clone())).collect();
    let probe = |_: &str| false;
    assert_eq!(missing_ids(entries, &[], probe), missing_ids(full, &[], probe));
}

#[test]
fn five_hundred_delete_markers_trash_exactly_their_prompts() {
    let inst = SyncInst::new("a");
    let dir = sync_tmp_dir("tomb-500");
    let now = inst.now();
    {
        let mut s = inst.lock();
        for i in 0..1000 {
            let mut p = plain(format!("t{i:04}"));
            p.secret = i == 3; // a confidential prompt is not part of the folder
            s.prompts.push(p);
        }
        for i in 1000..1003 {
            let mut p = plain(format!("t{i:04}"));
            p.trashed_at = now;
            s.trash.push(p);
        }
    }
    for i in (0..500).chain(1000..1001) {
        fs::write(dir.join(format!("t{i:04}.deleted")), now.to_string()).unwrap();
    }
    inst.poll(&dir);
    {
        let s = inst.lock();
        assert_eq!(s.prompts.len(), 1000 - 499, "499 prompts went, the confidential one stayed");
        assert!(s.prompts.iter().any(|p| p.id == "t0003"));
        assert!(!s.prompts.iter().any(|p| p.id == "t0004"));
        assert!(s.prompts.iter().any(|p| p.id == "t0500"));
        assert_eq!(s.trash.len(), 3 + 499);
        for i in (0..500).filter(|i| *i != 3) {
            assert!(s.trash.iter().any(|p| p.id == format!("t{i:04}")), "t{i:04} is in the trash");
        }
        assert!(s.settings.sync_trash_marks.get("t1000").is_some_and(|&m| m > 0), "a marker beside a trashed prompt is noted");
        assert!(s.settings.sync_trash_marks.get("t0004").is_some_and(|&m| m > 0));
        assert!(!s.settings.sync_trash_marks.contains_key("t0003"));
        assert!(!s.settings.sync_trash_marks.contains_key("t1001"), "no marker, no mark");
    }
    // A second round has nothing left to do.
    inst.poll(&dir);
    let s = inst.lock();
    assert_eq!((s.prompts.len(), s.trash.len()), (1000 - 499, 3 + 499));
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

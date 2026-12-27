use super::*;
use super::md_sync_common::*;

// A scenario worth calling out by name: a cloud provider gives no
// ordering/batching guarantee between two files it propagates to a second
// machine. Instance A groups two prompts into a folder and writes both files;
// instance B's poll only sees the first one, then the second "arrives" a cycle
// later. Must end up with ONE folder holding both members, on a view B never
// had until this ran - never two folders, and never a folder that got
// dissolved before the second member could join.
#[test]
fn multi_instance_staggered_folder_arrival_never_loses_or_duplicates_the_folder() {
    let dir = std::env::temp_dir().join(format!("ps-multi-inst-{}", gen_id()));
    fs::create_dir_all(&dir).unwrap();

    let mut a_prompts = vec![sync_test_prompt(), {
        let mut p = sync_test_prompt();
        p.id = "p2".into();
        p
    }];
    for p in a_prompts.iter_mut() {
        p.name = format!("Prompt {}", p.id);
    }
    let mut a_settings = Settings::default();
    a_settings.views.push(test_view("v1"));
    a_settings.tile_folders.push({
        let mut f = test_tile_folder("f1", "v1", [0, 0], &["p1", "p2"]);
        f.name = "Team".to_string();
        f
    });
    for p in &a_prompts {
        let content = prompt_to_md(p, &sync_placement_for(p, &a_settings));
        fs::write(dir.join(format!("{}.md", p.id)), content).unwrap();
    }

    // Instance B starts from nothing - no matching view either, so this also
    // exercises auto-creating the view by name.
    let mut b_prompts: Vec<Prompt> = Vec::new();
    let mut b_settings = Settings::default();

    let p1_content = fs::read_to_string(dir.join("p1.md")).unwrap();
    poll_apply(&mut b_prompts, &mut b_settings, &p1_content, "p1");
    assert_eq!(b_settings.views.len(), 1, "the missing view must be auto-created by name");
    assert_eq!(b_settings.views[0].name, "V1");
    assert_eq!(b_settings.tile_folders.len(), 1, "a still-forming folder must survive its first poll");
    assert_eq!(b_settings.tile_folders[0].members, vec!["p1".to_string()]);

    // p2.md "arrives" one poll cycle later.
    let p2_content = fs::read_to_string(dir.join("p2.md")).unwrap();
    poll_apply(&mut b_prompts, &mut b_settings, &p2_content, "p2");
    assert_eq!(b_settings.views.len(), 1, "must reuse the view it already created, not duplicate it");
    assert_eq!(b_settings.tile_folders.len(), 1, "the second member must join the SAME folder, never create a second one");
    assert_eq!(b_settings.tile_folders[0].name, "Team");
    let mut members = b_settings.tile_folders[0].members.clone();
    members.sort();
    assert_eq!(members, vec!["p1".to_string(), "p2".to_string()]);

    let _ = fs::remove_dir_all(&dir);
}

// The other half of the crash-simulation requirement: a file
// cut off mid-write (crash between lock acquire and the write completing)
// never has a closing "---" at all. Must be skipped outright, never applied
// partially - no half-updated name, no fabricated placement from whatever
// fragment of the header made it to disk.
#[test]
fn a_file_truncated_by_a_simulated_crash_mid_write_is_skipped_not_misapplied() {
    let p = sync_test_prompt();
    let settings = Settings::default();
    let full = prompt_to_md(&p, &sync_placement_for(&p, &settings));
    let truncated = &full[..full.len() / 3];
    assert!(parse_frontmatter(truncated).is_none(), "an unclosed header must never parse as valid frontmatter");

    let mut prompts = vec![p.clone()];
    let mut target_settings = Settings::default();
    poll_apply(&mut prompts, &mut target_settings, truncated, "p1");
    assert_eq!(prompts[0].name, p.name, "a truncated file must never overwrite the prompt with garbage");
    assert!(target_settings.views.is_empty(), "a truncated file must never fabricate a placement either");
}

#[test]
fn md_escape_line_strips_embedded_newlines() {
    assert_eq!(md_escape_line("a\nb\r\nc"), "a b  c");
}

#[test]
fn parse_frontmatter_rejects_a_file_with_no_header() {
    assert!(parse_frontmatter("just some text\nwith no header").is_none());
    assert!(apply_md_to_prompt(&sync_blank_prompt("x".into()), "no header here").is_none());
}

#[test]
fn parse_frontmatter_rejects_an_unclosed_header() {
    // Opens with --- but never closes it: must not silently swallow the rest
    // of the file as a giant, wrong "field".
    assert!(parse_frontmatter("---\nname: x\nstill going...").is_none());
}

#[test]
fn frontmatter_tags_dedupe_case_insensitively_and_drop_blanks() {
    let base = sync_blank_prompt("p2".into());
    let content = "---\nname: x\ncolor: \ntags: Work, work, , Draft\nnotes: \n---\nbody\n";
    let updated = apply_md_to_prompt(&base, content).unwrap();
    assert_eq!(updated.tags, vec!["Work".to_string(), "Draft".to_string()]);
}

#[test]
fn sync_eligible_takes_media_prompts_but_still_refuses_an_unsafe_id() {
    let mut p = sync_test_prompt();
    assert!(sync_eligible(&p));
    // Attachments no longer disqualify a prompt: they sync as path references.
    p.image = "data:image/png;base64,x".into();
    p.file_path = "C:\\x.pdf".into();
    p.icon_path = "C:\\x.gif".into();
    assert!(sync_eligible(&p));
    // The id is still the file name, so it still has to be a safe token.
    let mut bad = sync_test_prompt();
    bad.id = "../evil".into();
    assert!(!sync_eligible(&bad));
}

#[test]
fn media_paths_round_trip_through_the_markdown_file() {
    let mut p = sync_test_prompt();
    p.file_path = "C:\\docs\\manual.pdf".into();
    p.icon_path = "C:\\icons\\book.png".into();
    p.pdf_page = 7;
    // The embedded copy has no path to write, so it must not appear in the file
    // at all: and must survive the round trip untouched.
    p.image = "data:image/png;base64,AAA".into();
    let md = prompt_to_md(&p, &SyncPlacement::default());
    assert!(md.contains("\nfile: C:\\docs\\manual.pdf\n"));
    assert!(md.contains("\nicon: C:\\icons\\book.png\n"));
    assert!(md.contains("\npdf_page: 7\n"));
    assert!(!md.contains("base64"));
    let back = apply_md_to_prompt(&p, &md).unwrap();
    assert_eq!(back.file_path, p.file_path);
    assert_eq!(back.icon_path, p.icon_path);
    assert_eq!(back.pdf_page, 7);
    assert_eq!(back.image, p.image);
}

#[test]
fn a_media_field_is_only_cleared_when_the_file_actually_says_so() {
    let mut p = sync_test_prompt();
    p.file_path = "C:\\docs\\manual.pdf".into();
    p.pdf_page = 3;
    // An older/hand-written file without the media headers leaves them alone…
    let legacy = "---\nname: x\ncolor: \ntags: \nnotes: \n---\nbody\n";
    let kept = apply_md_to_prompt(&p, legacy).unwrap();
    assert_eq!(kept.file_path, "C:\\docs\\manual.pdf");
    assert_eq!(kept.pdf_page, 3);
    // …while an explicitly empty one really does detach the file.
    let cleared = "---\nname: x\ncolor: \ntags: \nnotes: \nfile: \nicon: \n---\nbody\n";
    let out = apply_md_to_prompt(&p, cleared).unwrap();
    assert_eq!(out.file_path, "");
    assert_eq!(out.icon_path, "");
    // A garbled page number is ignored, never reset to the front page.
    let garbled = "---\nname: x\ncolor: \ntags: \nnotes: \npdf_page: seven\n---\nbody\n";
    assert_eq!(apply_md_to_prompt(&p, garbled).unwrap().pdf_page, 3);
}

#[test]
fn sync_write_all_is_a_no_op_when_the_feature_is_off() {
    let dir = sync_tmp_dir("off");
    let prompts = vec![sync_test_prompt()];
    let db = Mutex::new(Store {
        prompts: prompts.clone(),
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    });
    // The write as the app queues it: whether the folder is still the target is asked at its turn.
    let write = || {
        let settings = db.lock().unwrap().settings.clone();
        sync_write_all_now_core(&dir, &prompts, &settings, &|_| true, &|| sync_target_current_in(&db, &dir, |_| dir.clone()), &|_, _, _| {})
    };
    let md_files = || fs::read_dir(&dir).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "md")).count();

    assert!(!sync_target_current_in(&db, &dir, |_| dir.clone()), "off by default");
    assert_eq!(write(), 0);
    assert_eq!(md_files(), 0, "nothing is written into a folder the user switched off");

    db.lock().unwrap().settings.ui_flags.insert("promptSync".to_string(), true);
    assert_eq!(write(), 0);
    assert!(md_files() > 0, "the same call writes once the feature is on");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_lock_is_exclusive_until_released() {
    let dir = std::env::temp_dir().join(format!("ps-sync-lock-test-{}", gen_id()));
    fs::create_dir_all(&dir).unwrap();
    let md_path = dir.join("p1.md");
    fs::write(&md_path, "x").unwrap();
    assert!(sync_lock_acquire(&md_path), "first acquire must succeed");
    assert!(!sync_lock_acquire(&md_path), "a fresh lock must never look stale");
    sync_lock_release(&md_path);
    assert!(sync_lock_acquire(&md_path), "must be acquirable again after release");
    sync_lock_release(&md_path);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_agents_md_is_written_once_and_never_overwritten() {
    let dir = std::env::temp_dir().join(format!("ps-sync-agents-test-{}", gen_id()));
    fs::create_dir_all(&dir).unwrap();
    sync_write_agents_md(&dir);
    let first = fs::read_to_string(dir.join("AGENTS.md")).unwrap();
    // Whatever this build is called: a literal here would have to be rewritten
    // for every fork, which is exactly what the brand layer exists to avoid.
    assert!(first.contains(brand::DISPLAY_NAME));
    assert!(first.contains(brand::ITEM));
    fs::write(dir.join("AGENTS.md"), "user's own edit, must survive").unwrap();
    sync_write_agents_md(&dir);
    assert_eq!(fs::read_to_string(dir.join("AGENTS.md")).unwrap(), "user's own edit, must survive");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_agents_md_tells_to_keep_the_delete_markers_and_the_folder_id() {
    let text = sync_agents_md();
    assert!(text.contains(".deleted"), "{text}");
    assert!(text.contains(SYNC_FOLDER_ID_FILE), "{text}");
}

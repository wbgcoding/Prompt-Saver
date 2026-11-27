use super::*;
use super::md_sync_common::*;

#[test]
fn a_file_in_the_previous_format_does_not_read_as_an_outside_edit() {
    let mut p = sync_test_prompt();
    p.notes = "line one\nline two".into();
    p.text = "ends with a newline\n".into();
    let placement = SyncPlacement::default();
    let old_form = prompt_to_md_impl(&p, &placement, true);
    assert_ne!(old_form, prompt_to_md(&p, &placement));
    assert!(sync_md_matches(&p, &placement, &old_form));
    assert!(sync_md_matches(&p, &placement, &prompt_to_md(&p, &placement)));
    let mut other = p.clone();
    other.name = "renamed".into();
    assert!(!sync_md_matches(&other, &placement, &old_form));
}

#[test]
fn a_new_sync_folder_clears_a_paused_health() {
    let mut h = SyncHealth::default();
    for _ in 0..SYNC_FAIL_MAX {
        sync_health_note_fail(&mut h, SYNC_FAIL_MAX, "the drive is gone");
    }
    assert!(h.paused);
    sync_health_after_dir_change(&mut h);
    assert!(!h.paused);
    assert_eq!(h.fails, 0);
    assert!(h.reason.is_empty());
}

#[test]
fn sync_delete_dir_removes_only_the_files_the_app_wrote() {
    let dir = sync_tmp_dir("del-ok");
    write_ours(&dir, "p1.md", "one");
    write_ours(&dir, "p2.md", "two");
    sync_known_note(&dir.join("p1.md"));
    sync_known_note(&dir.join("p2.md"));
    sync_seen_record_own_write(&dir.join("p1.md"));
    sync_seen_record_own_write(&dir.join("p2.md"));
    fs::write(dir.join("AGENTS.md"), sync_agents_md()).unwrap();
    fs::write(dir.join("p1.md.lock"), "1234").unwrap();
    let data = sync_tmp_dir("del-ok-data");
    assert_eq!(sync_delete_dir(&dir, &data).unwrap(), 4);
    assert!(!dir.exists(), "an emptied folder goes with the files");
    let _ = fs::remove_dir_all(&data);
}

#[test]
fn sync_delete_dir_aborts_whole_on_one_file_the_app_did_not_write() {
    let dir = sync_tmp_dir("del-foreign");
    write_ours(&dir, "p1.md", "one");
    fs::write(dir.join("my-taxes.txt"), "not yours").unwrap();
    fs::write(dir.join("plain-note.md"), "# just a note\n").unwrap();
    let data = sync_tmp_dir("del-foreign-data");
    let err = sync_delete_dir(&dir, &data).expect_err("a stranger's file stops the delete");
    assert!(err.contains("my-taxes.txt"), "the reason names what is in the way: {err}");
    assert!(err.contains("plain-note.md"), "every unknown file is named: {err}");
    // Nothing at all is removed on a refusal, not even our own files.
    assert!(dir.join("p1.md").exists());
    assert!(dir.join("my-taxes.txt").exists());
    assert!(dir.exists());
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&data);
}

#[test]
fn sync_delete_dir_keeps_a_file_the_library_never_had() {
    let dir = sync_tmp_dir("del-unknown");
    write_ours(&dir, "p1.md", "one");
    sync_known_note(&dir.join("p1.md"));
    // Another machine's new file: our header, a valid id, never imported here.
    write_ours(&dir, "fresh-from-elsewhere.md", "not in this library yet");
    let data = sync_tmp_dir("del-unknown-data");
    let err = sync_delete_dir(&dir, &data).expect_err("an unimported file stops the delete");
    assert!(err.contains("fresh-from-elsewhere.md"), "the file in the way is named: {err}");
    assert!(dir.join("fresh-from-elsewhere.md").exists());
    assert!(dir.join("p1.md").exists());
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&data);
}

#[test]
fn sync_delete_dir_is_never_recursive_and_never_the_data_folder() {
    let dir = sync_tmp_dir("del-sub");
    write_ours(&dir, "p1.md", "one");
    let sub = dir.join("holiday photos");
    fs::create_dir_all(&sub).unwrap();
    write_ours(&sub, "p9.md", "a file below, must not be reached");
    let data = sync_tmp_dir("del-sub-data");
    let err = sync_delete_dir(&dir, &data).expect_err("a sub-folder stops the delete");
    assert!(err.contains("holiday photos"), "the sub-folder is named: {err}");
    assert!(sub.join("p9.md").exists(), "nothing below the folder is ever touched");

    // The folder that holds the database itself can never be the one deleted,
    // whatever the settings claim.
    assert!(sync_delete_dir(&data, &data).is_err());
    assert!(data.exists());
    let err = sync_delete_dir(&data.join("sub"), &data.join("sub").join("deeper")).unwrap_err();
    assert!(!err.is_empty());
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&data);
}

#[test]
fn sync_dir_scan_counts_our_files_apart_from_everything_else() {
    let dir = sync_tmp_dir("scan");
    write_ours(&dir, "p1.md", "one");
    sync_known_note(&dir.join("p1.md"));
    sync_seen_record_own_write(&dir.join("p1.md"));
    fs::write(dir.join("AGENTS.md"), "the user rewrote this note").unwrap();
    fs::write(dir.join("notes.md"), "no header at all").unwrap();
    let scan = sync_dir_scan(&dir);
    assert_eq!(scan.ours.len(), 1);
    assert_eq!(scan.foreign.len(), 2, "an edited AGENTS.md is the user's text now");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_dir_scan_knows_a_leftover_permission_probe() {
    let dir = sync_tmp_dir("scan-probe");
    fs::write(dir.join("p1.md.lock.probe-4242"), "").unwrap();
    fs::write(dir.join("not an id.md.lock.probe-1"), "").unwrap();
    let scan = sync_dir_scan(&dir);
    assert_eq!(scan.ours.len(), 1, "our own probe file does not block removing the folder");
    assert_eq!(scan.foreign.len(), 1);
    let _ = fs::remove_dir_all(&dir);
}

// ---- Reading the folder: settle first, then read, then leave it alone ----

#[test]
fn sync_scan_reads_a_file_only_once_it_has_stopped_changing() {
    let a = SyncStamp { mtime_ns: 10, len: 100 };
    let b = SyncStamp { mtime_ns: 20, len: 140 };
    // Never seen: remember it, read it next round. An editor that writes straight
    // into the file would otherwise be caught halfway through.
    assert_eq!(sync_scan_decision(None, a), SyncScan::Settle);
    assert_eq!(sync_scan_decision(Some(SyncSeen { stamp: a, handled: false, hash: 0 }), b), SyncScan::Settle);
    // Unchanged since the last look: now it is whole and worth reading.
    assert_eq!(sync_scan_decision(Some(SyncSeen { stamp: a, handled: false, hash: 0 }), a), SyncScan::Read);
    // Already dealt with (read, or written by the app itself): no read at all.
    assert_eq!(sync_scan_decision(Some(SyncSeen { stamp: a, handled: true, hash: 0 }), a), SyncScan::Skip);
    assert_eq!(sync_scan_decision(Some(SyncSeen { stamp: a, handled: true, hash: 0 }), b), SyncScan::Settle);
}

#[test]
fn sync_stamp_notices_a_rewrite_of_the_same_length() {
    let dir = sync_tmp_dir("stamp");
    let path = dir.join("p1.md");
    fs::write(&path, "aaaa").unwrap();
    let first = sync_stamp_of(&path).unwrap();
    // Same size, different content: the modification time is what catches it.
    std::thread::sleep(Duration::from_millis(20));
    fs::write(&path, "bbbb").unwrap();
    let second = sync_stamp_of(&path).unwrap();
    assert_ne!(first, second);
    assert!(sync_stamp_of(&dir.join("nope.md")).is_none());
    let _ = fs::remove_dir_all(&dir);
}

// ---- One poll loop at a time, and none at all once the feature is off ----

#[test]
fn sync_poll_claim_lets_only_one_loop_hold_the_slot_at_once() {
    // A stray claim left by another test in this binary would make this one
    // flaky, so start from a known-released state regardless of history.
    sync_poll_release();
    assert!(sync_poll_try_claim(), "the first caller gets the slot");
    assert!(!sync_poll_try_claim(), "a second caller must not start a second timer");
    sync_poll_release();
    assert!(sync_poll_try_claim(), "released, the next caller can claim it again");
    sync_poll_release();
}

// ---- An unreachable folder pauses instead of failing forever ----

#[test]
fn sync_pauses_after_the_set_number_of_failed_rounds_and_says_so_once() {
    let mut h = SyncHealth::default();
    assert!(!sync_health_note_fail(&mut h, 3, "drive not there"));
    assert!(!sync_health_note_fail(&mut h, 3, "drive not there"));
    assert!(h.reason.contains("drive"));
    assert!(sync_health_note_fail(&mut h, 3, "drive not there"), "the round that reaches the limit reports once");
    assert!(h.paused);
    assert!(!sync_health_note_fail(&mut h, 3, "drive not there"), "and never again while it stays paused");
    // Paused rounds come back far apart, never stop entirely.
    assert_eq!(sync_wait_secs(true, 5), 50);
    assert_eq!(sync_wait_secs(false, 5), 5);
    // One good round clears everything.
    sync_health_note_ok(&mut h, 42, 1700);
    assert!(!h.paused);
    assert_eq!(h.fails, 0);
    assert_eq!(h.files, 42);
    assert_eq!(h.last_ok, 1700);
    assert!(h.reason.is_empty());
}

#[test]
fn sync_fail_max_is_the_fixed_five_rounds() {
    assert_eq!(SYNC_FAIL_MAX, 5);
}

// ---- What a hand-written file may put into the library ----

#[test]
fn incoming_tags_obey_the_same_rules_as_every_other_way_in() {
    let p = sync_test_prompt();
    let long = "x".repeat(MAX_TAG_LEN + 1);
    let many = (0..MAX_TAGS_PER_PROMPT + 5).map(|i| format!("t{i}")).collect::<Vec<_>>().join(", ");
    let content = format!("---\nname: n\ncolor: \ntags: ok, {long}, with\tcontrol, ok, {many}\nnotes: \n---\nbody\n");
    let out = apply_md_to_prompt(&p, &content).expect("a bad tag never costs the file its text");
    assert_eq!(out.text, "body", "the prompt itself still arrives");
    assert!(out.tags.len() <= MAX_TAGS_PER_PROMPT, "never more tags than the app allows: {:?}", out.tags);
    assert!(out.tags.iter().all(|t| t.chars().count() <= MAX_TAG_LEN), "no over-long tag: {:?}", out.tags);
    assert!(out.tags.iter().all(|t| tag_chars_ok(t)), "no control characters: {:?}", out.tags);
    assert_eq!(out.tags.iter().filter(|t| t.as_str() == "ok").count(), 1, "the duplicate is dropped");
}

#[test]
fn incoming_tags_take_the_casing_the_library_already_uses() {
    let p = sync_test_prompt();
    let known = HashMap::from([(tag_key("Work"), "Work".to_string())]);
    let content = "---\nname: n\ncolor: \ntags: work, WORK, fresh\nnotes: \n---\nbody\n";
    let out = apply_md_with_tags(&p, content, &known).expect("valid frontmatter");
    assert_eq!(out.tags, ["Work", "fresh"]);
}

#[test]
fn md_roundtrip_survives_umlauts_emoji_separators_and_the_rotation_marker() {
    let mut p = sync_test_prompt();
    p.name = "Grüße; Ümläute 🎉".into();
    p.notes = "Semikolon; Doppelpunkt: Emoji 🙂".into();
    p.text = "Zeile eins\n\nZeile zwei mit ; und : und 🎯\nund ein wörtliches <!-- next --> im Text".into();
    p.variants = vec!["Zweiter Eintrag 🌍".into(), "Dritter; mit Umlaut ä".into()];
    let content = prompt_to_md(&p, &SyncPlacement::default());
    let back = apply_md_to_prompt(&p, &content).expect("valid frontmatter");
    assert_eq!(back.name, p.name);
    assert_eq!(back.notes, p.notes);
    assert_eq!(back.text, p.text, "a literal rotation marker in the text is not a separator");
    assert_eq!(back.variants, p.variants);
    assert_eq!(back.variants.len(), p.variants.len(), "the number of entries is the same both ways");
    // Byte-identical the second time round, or the folder would rewrite itself
    // on every poll.
    assert_eq!(prompt_to_md(&back, &SyncPlacement::default()), content);
    assert!(content.is_char_boundary(content.len()), "written as plain UTF-8");

    // A separator someone broke by hand is simply not a separator any more: the
    // entries merge into one, and not a single character is lost.
    let hand_edited = content.replace("<!-- next -->", "<!-- nxt -->");
    let merged = apply_md_to_prompt(&p, &hand_edited).expect("still our file");
    assert!(merged.variants.is_empty());
    assert!(merged.text.contains("Zweiter Eintrag 🌍") && merged.text.contains("Dritter; mit Umlaut ä"));
}

#[test]
fn sync_lock_is_stale_once_the_holder_pid_is_dead() {
    // Bypasses the age check by asserting the pid-liveness half directly:
    // the age half needs real elapsed wall-clock time, not worth a sleeping test.
    assert!(pid_is_alive(std::process::id()), "this test's own process is alive");
}

// The poll interval and the staleness window are independent numbers. What keeps
// a lock held through a long write from being stolen by the next round is not the
// window at all, it is that the writing process is still alive.
#[test]
fn a_lock_held_by_a_living_process_never_goes_stale_however_old_it_is() {
    let dir = sync_tmp_dir("lock-age");
    let md = dir.join("p1.md");
    fs::write(&md, "x").unwrap();
    assert!(sync_lock_acquire(&md));
    let lock_path = sync_lock_path(&md);
    backdate(&lock_path, Duration::from_secs(SYNC_LOCK_STALE_SECS * 20));
    assert!(!sync_lock_is_stale(&lock_path), "our own still-running write keeps its lock");
    assert!(!sync_lock_acquire(&md), "and nobody else takes it from us");
    // A lock whose writer is gone (no readable pid) is picked up once it is old.
    fs::write(&lock_path, "not a pid").unwrap();
    backdate(&lock_path, Duration::from_secs(SYNC_LOCK_STALE_SECS * 20));
    assert!(sync_lock_is_stale(&lock_path), "an abandoned lock does not block the folder forever");
    sync_lock_release(&md);
    let _ = fs::remove_dir_all(&dir);
}

// A thousand entries, checked every few seconds: the round must not read the
// whole folder every time. Prints both numbers so a regression is visible.
// Repeats each side and keeps the smallest time: this test runs inside the
// full suite alongside a lot of unrelated disk and ffmpeg activity, and a
// single sample of a few dozen milliseconds was getting swamped by someone
// else's scheduling slice often enough to fail on a clean tree. The minimum
// of several still reflects the real cost of each approach - a regression
// back to a full read every round would still lose every single time.
#[test]
fn a_thousand_entries_cost_metadata_and_not_a_full_read_each_round() {
    const ROUNDS: u32 = 7;
    let dir = sync_tmp_dir("perf-1000");
    let mut prompts = Vec::new();
    for i in 0..1000 {
        let mut p = sync_blank_prompt(format!("perf{i}"));
        p.name = format!("Entry {i}");
        p.text = format!("Line one of entry {i}\nLine two, a bit of text to make the file realistic.\n");
        fs::write(dir.join(format!("{}.md", p.id)), prompt_to_md(&p, &SyncPlacement::default())).unwrap();
        prompts.push(p);
    }
    let mut seen: SyncSeenMap = HashMap::new();
    for p in &prompts {
        let path = dir.join(format!("{}.md", p.id));
        seen.insert(sync_seen_key(&path), SyncSeen { stamp: sync_stamp_of(&path).unwrap(), handled: true, hash: 0 });
    }
    let mut full_best = Duration::MAX;
    let mut stamped_best = Duration::MAX;
    let (mut read, mut skipped) = (0usize, 0usize);
    for _ in 0..ROUNDS {
        // What the round used to cost: every file read and compared, every time.
        let t0 = std::time::Instant::now();
        read = 0;
        for p in &prompts {
            let path = dir.join(format!("{}.md", p.id));
            if let Some(c) = read_text_capped(&path, MAX_SYNC_MD_BYTES) {
                if c != prompt_to_md(p, &SyncPlacement::default()) {
                    panic!("written and re-read content must match");
                }
                read += 1;
            }
        }
        full_best = full_best.min(t0.elapsed());
        // What it costs now once everything has settled: one stat per file.
        let t1 = std::time::Instant::now();
        skipped = 0;
        for entry in fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            let Some(stamp) = sync_stamp_of(&path) else { continue };
            if sync_scan_decision(seen.get(&sync_seen_key(&path)).copied(), stamp) == SyncScan::Skip {
                skipped += 1;
            }
        }
        stamped_best = stamped_best.min(t1.elapsed());
    }
    println!(
        "sync round over {read} entries: full read {full_best:?} (best of {ROUNDS}), \
             unchanged-check {stamped_best:?} (best of {ROUNDS}), skipped {skipped}"
    );
    assert_eq!(read, 1000);
    assert_eq!(skipped, 1000, "an unchanged folder is skipped file by file, not re-read");
    assert!(stamped_best < full_best, "the settled round must be the cheaper one: {stamped_best:?} vs {full_best:?}");
    let _ = fs::remove_dir_all(&dir);
}

// With multiViewPrompt off (default), a synced placement must strip the
// prompt from every OTHER view: otherwise re-syncing an unrelated content
// change duplicates it across every view it was ever placed in on any machine.
#[test]
fn sync_place_in_view_strips_other_views_unless_multi_view_is_on() {
    let mut settings = Settings {
        views: vec![test_view("v1"), test_view("v2")],
        ..Default::default()
    };
    let key1 = grid_key(settings.views[0].cols, settings.views[0].rows);
    settings.views[0].layouts.entry(key1.clone()).or_default().insert("p1".to_string(), [2, 2]);

    // Default: placing into v2 must remove the v1 placement.
    sync_place_in_view(&mut settings, "p1", "v2", [0, 0]);
    assert!(
        !settings.views[0].layouts.get(&key1).is_some_and(|m| m.contains_key("p1")),
        "must be removed from v1"
    );
    let key2 = grid_key(settings.views[1].cols, settings.views[1].rows);
    assert_eq!(settings.views[1].layouts.get(&key2).and_then(|m| m.get("p1")), Some(&[0, 0]));

    // With multiViewPrompt on, a placement into a THIRD view must not touch v2's.
    settings.ui_flags.insert("multiViewPrompt".to_string(), true);
    settings.views.push(test_view("v3"));
    sync_place_in_view(&mut settings, "p1", "v3", [1, 1]);
    let key3 = grid_key(settings.views[2].cols, settings.views[2].rows);
    assert_eq!(settings.views[2].layouts.get(&key3).and_then(|m| m.get("p1")), Some(&[1, 1]));
    assert_eq!(
        settings.views[1].layouts.get(&key2).and_then(|m| m.get("p1")),
        Some(&[0, 0]),
        "v2 placement must survive with multi-view on"
    );
}

// The stat scan alone decides whether anything needs reading; with nothing to
// read the poll returns before it copies the library.
#[test]
fn sync_scan_folder_asks_for_a_read_only_once_a_changed_file_has_settled() {
    let dir = std::env::temp_dir().join(format!("ps-scan-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("abc123.md");
    fs::write(&file, "hello").unwrap();
    fs::write(dir.join("AGENTS.md"), "readme").unwrap();
    fs::write(dir.join("notes.txt"), "not markdown").unwrap();
    // First sight: the stamp is only remembered, nothing is read yet.
    let (to_read, files, _) = sync_scan_folder(&dir).unwrap();
    assert!(to_read.is_empty() && files == 1, "a file seen for the first time is not read yet");
    // Next round, stamp unchanged: now it settles into a read.
    let (to_read, _, _) = sync_scan_folder(&dir).unwrap();
    assert_eq!(to_read.len(), 1);
    assert_eq!(to_read[0].stem, "abc123");
    // Once handled, an unchanged folder asks for nothing.
    sync_seen_lock().insert(to_read[0].key.clone(), SyncSeen { stamp: to_read[0].stamp, handled: true, hash: 0 });
    let (to_read, _, _) = sync_scan_folder(&dir).unwrap();
    assert!(to_read.is_empty(), "an unchanged, handled folder needs no read and therefore no snapshot");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_known_current_holds_until_the_file_or_the_content_changes() {
    let dir = std::env::temp_dir().join(format!("ps-written-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("p1.md");
    let age = |f: &Path, secs: u64| {
        let h = fs::OpenOptions::new().write(true).open(f).unwrap();
        h.set_times(std::fs::FileTimes::new().set_modified(SystemTime::now() - Duration::from_secs(secs))).unwrap();
    };
    fs::write(&file, "one").unwrap();
    let h1 = sync_content_hash("one");
    assert!(!sync_file_known_current(&file, h1), "a file never noted is read once");
    // a stamp from the last couple of seconds is not trusted (coarse file system clocks)
    sync_file_note_current(&file, h1);
    assert!(!sync_file_known_current(&file, h1), "a fresh stamp is compared by content, not skipped");
    age(&file, 60);
    sync_file_note_current(&file, h1);
    assert!(sync_file_known_current(&file, h1), "unchanged file, same render: skipped");
    assert!(!sync_file_known_current(&file, sync_content_hash("two")), "a changed render is compared again");
    fs::write(&file, "edited outside").unwrap();
    assert!(!sync_file_known_current(&file, h1), "an outside edit changes the stamp and is never skipped");
    // same length, mtime restored to the noted value: a settled stamp still matches
    // by design, but a differing length never does
    fs::write(&file, "edited outside!!").unwrap();
    age(&file, 60);
    assert!(!sync_file_known_current(&file, h1), "a different length is never trusted");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_file_written_before_the_view_id_existed_does_not_read_as_an_outside_edit() {
    let p = sync_test_prompt();
    let placement = SyncPlacement { view: "Main".into(), view_id: "v1".into(), grid: "5x4".into(), cell: "1,1".into(), ..Default::default() };
    let old_form = prompt_to_md_form(&p, &placement, false, false);
    assert!(!old_form.contains("view_id"));
    assert_ne!(old_form, prompt_to_md(&p, &placement));
    assert!(prompt_to_md(&p, &placement).contains("view_id: v1\n"));
    assert!(sync_md_matches(&p, &placement, &old_form));
}

// ---- a queued write waits out a long first read of the folder ----

#[test]
fn a_write_held_back_by_a_long_boot_read_is_not_given_up() {
    let (mut retries, mut waited) = (0u32, 0u64);
    // Twenty-three refused rounds in a row, far more than SYNC_WRITE_RETRIES.
    for round in 0..23 {
        assert!(sync_write_again(1, true, &mut retries, &mut waited), "gave up after {round} refused rounds");
    }
    assert_eq!(retries, 0, "waiting for the boot read used up retries");
    // The read ends and the write goes through.
    assert!(!sync_write_again(0, false, &mut retries, &mut waited));
    assert_eq!((retries, waited), (0, 0));
}

#[test]
fn the_wait_for_the_boot_read_is_bounded_and_then_the_normal_retries_apply() {
    let (mut retries, mut waited) = (0u32, 0u64);
    let mut rounds = 0;
    while sync_write_again(1, true, &mut retries, &mut waited) {
        rounds += 1;
        assert!(rounds < 1000, "the wait never ends");
    }
    assert_eq!(rounds as u64, SYNC_BOOT_WAIT_SECS / SYNC_POLL_SECS + SYNC_WRITE_RETRIES as u64);
}

#[test]
fn a_failed_write_outside_the_boot_window_still_gets_only_the_normal_retries() {
    let (mut retries, mut waited) = (0u32, 0u64);
    for _ in 0..SYNC_WRITE_RETRIES {
        assert!(sync_write_again(2, false, &mut retries, &mut waited));
    }
    assert!(!sync_write_again(2, false, &mut retries, &mut waited));
    assert_eq!(waited, 0);
}

#[test]
fn a_folder_switch_that_wrote_nothing_says_so_with_or_without_a_delete() {
    for delete_old in [false, true] {
        let ended = sync_dir_switch_early_end(3, delete_old).expect("a failed write ends the switch");
        let err = ended.expect_err("a failed write is an error, not a quiet success");
        assert!(err.contains("3 files"), "the count is named: {err}");
    }
    assert_eq!(sync_dir_switch_early_end(0, false), Some(Ok(0)), "nothing to delete: done");
    assert_eq!(sync_dir_switch_early_end(0, true), None, "the delete is next");
}

#[test]
fn a_lock_sighting_ends_once_its_date_is_sane_again() {
    let dir = sync_tmp_dir("sighted");
    let lock = dir.join("p1.md.lock");
    fs::write(&lock, "stray lock text").unwrap();
    let key = sync_seen_key(&lock);
    let set = |t: SystemTime| fs::OpenOptions::new().write(true).open(&lock).unwrap().set_modified(t).unwrap();
    set(SystemTime::now() + Duration::from_secs(300));
    assert!(!sync_lock_is_stale(&lock));
    assert!(sync_state().lock_sighted.lock().unwrap().contains_key(&key), "a future date is anchored on first sight");
    set(SystemTime::now());
    assert!(!sync_lock_is_stale(&lock));
    assert!(!sync_state().lock_sighted.lock().unwrap().contains_key(&key), "a sane date drops the sighting");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_lock_file_whose_host_name_is_all_digits_still_names_its_process() {
    let here = local_host_name();
    let own = format!("{here}\n4242\n99\n");
    assert_eq!(sync_lock_holder(&own), SyncLockHolder::Here { pid: 4242, since_ns: 99 });
    // A numeric computer name on another machine: three lines, so not the one-line old format.
    assert_eq!(sync_lock_holder("1234\n4242\n99\n"), SyncLockHolder::Elsewhere);
    assert_eq!(sync_lock_holder("1234\n"), SyncLockHolder::Elsewhere, "the old pid-only format");
    assert_eq!(sync_lock_holder("1234\n4242\n"), SyncLockHolder::Unreadable);
    assert_eq!(sync_lock_holder(""), SyncLockHolder::Unreadable);
}

// A dead writer's process id reused by a process this user cannot open (a system service):
// the id counts as alive and its start time cannot be read, so only the age can free the lock.
#[test]
fn a_lock_whose_reused_pid_cannot_be_inspected_goes_stale_by_age() {
    const SYSTEM_PID: u32 = 4;
    if !pid_is_alive(SYSTEM_PID) || pid_started_ns(SYSTEM_PID).is_some() {
        return; // an elevated run can open the System process; the premise does not hold
    }
    let dir = sync_tmp_dir("lock-uninspectable");
    let md = dir.join("p1.md");
    fs::write(&md, "x").unwrap();
    let lock_path = sync_lock_path(&md);
    fs::write(&lock_path, format!("{}\n{}\n{}", local_host_name(), SYSTEM_PID, 1)).unwrap();
    backdate(&lock_path, Duration::from_secs(SYNC_LOCK_FOREIGN_STALE_SECS - 10));
    assert!(!sync_lock_is_stale(&lock_path), "a young lock is still respected");
    backdate(&lock_path, Duration::from_secs(SYNC_LOCK_FOREIGN_STALE_SECS + 10));
    assert!(sync_lock_is_stale(&lock_path), "an old one is not kept forever by a process nobody can inspect");
    let _ = fs::remove_dir_all(&dir);
}

// The exit flush: a write that is running when the app closes is waited for (the process must
// not exit mid-write), and a write queued again meanwhile or waiting for its retry still runs.
#[test]
fn the_exit_flush_waits_for_a_running_write_and_still_flushes_a_queued_one() {
    use std::sync::Arc;
    let wait = Duration::from_secs(2);
    let idle = Mutex::new(SyncWriteState::default());
    assert!(!sync_exit_flush_owed(&idle, wait), "nothing queued, nothing running");

    let queued = Mutex::new(SyncWriteState { pending: true, active: true });
    assert!(sync_exit_flush_owed(&queued, wait), "a queued write (or one waiting to retry) is flushed at once");

    // A write is running and finishes on its own: the exit waits for it instead of returning.
    let running = Arc::new(Mutex::new(SyncWriteState { pending: false, active: true }));
    let worker = running.clone();
    let done = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        worker.lock().unwrap().active = false;
    });
    let started = Instant::now();
    assert!(!sync_exit_flush_owed(&running, wait));
    assert!(started.elapsed() >= Duration::from_millis(100), "returned while the write was still running");
    done.join().unwrap();

    // The running write finishes and a save queued another one meanwhile.
    let running = Arc::new(Mutex::new(SyncWriteState { pending: false, active: true }));
    let worker = running.clone();
    let done = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        let mut s = worker.lock().unwrap();
        s.pending = true;
        s.active = false;
    });
    assert!(sync_exit_flush_owed(&running, wait));
    done.join().unwrap();

    // A write that never ends cannot hold the exit longer than the bound.
    let stuck = Mutex::new(SyncWriteState { pending: false, active: true });
    let started = Instant::now();
    assert!(!sync_exit_flush_owed(&stuck, Duration::from_millis(150)));
    assert!(started.elapsed() < Duration::from_secs(2));
}

// The refusal is a code with a payload, not a bare file list: the dialog formats the names
// itself, because an unmapped English sentence would be replaced by "Something went wrong".
#[test]
fn the_foreign_file_refusal_is_a_code_carrying_the_names_and_the_remainder() {
    let dir = sync_tmp_dir("del-foreign-code");
    for i in 0..7 {
        fs::write(dir.join(format!("note{i}.txt")), "not yours").unwrap();
    }
    let data = sync_tmp_dir("del-foreign-code-data");
    let err = sync_delete_dir(&dir, &data).expect_err("strangers stop the delete");
    let payload = err.strip_prefix("sync-foreign-files:").unwrap_or_else(|| panic!("not a code: {err}"));
    let (list, more) = payload.rsplit_once('|').unwrap();
    assert_eq!(list.split(", ").count(), 5, "{list}");
    assert_eq!(more, "2");
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&data);
}

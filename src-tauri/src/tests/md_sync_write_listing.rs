// The folder writer's cheap paths: a library snapshot without picture bytes, and one directory
// read standing in for a stat of every file.
use super::*;

fn age(path: &Path) {
    let f = fs::OpenOptions::new().write(true).open(path).unwrap();
    f.set_times(fs::FileTimes::new().set_modified(SystemTime::now() - Duration::from_secs(3600))).unwrap();
    drop(f);
    // The poll would have seen the file at its new date; without that it reads as an unread edit.
    sync_seen_record_own_write(path);
}

fn stats() -> usize {
    STAMP_STATS.with(|c| c.get())
}

fn library(n: usize) -> Vec<Prompt> {
    (0..n)
        .map(|i| {
            let mut p = sync_test_prompt();
            p.id = format!("w{i:03}");
            p.name = format!("Prompt {i}");
            p.text = format!("text {i}");
            p
        })
        .collect()
}

// The folder as a writer left it a while ago: every file written, aged, and noted as holding
// what the library renders.
fn settled_folder(tag: &str, prompts: &[Prompt]) -> PathBuf {
    let dir = sync_tmp_dir(tag);
    sync_write_dir(&dir, prompts, &Settings::default());
    for p in prompts {
        age(&dir.join(format!("{}.md", p.id)));
    }
    // The pass that finds every file equal and notes its (now settled) stamp.
    assert_eq!(sync_write_dir(&dir, prompts, &Settings::default()), 0);
    dir
}

fn mtimes(dir: &Path, prompts: &[Prompt]) -> Vec<SystemTime> {
    prompts.iter().map(|p| fs::metadata(dir.join(format!("{}.md", p.id))).unwrap().modified().unwrap()).collect()
}

#[test]
fn the_writer_snapshot_keeps_everything_but_the_picture() {
    let mut p = sync_test_prompt();
    p.image = "data:image/png;base64,AAAA".into();
    p.image_text = "recognized".into();
    p.show_image = true;
    p.file_path = "C:/a/b.pdf".into();
    p.variants = vec!["two".into(), "three".into()];
    p.hotkey = "Ctrl+1".into();
    p.media_size_bytes = 77;
    p.secret = true;
    let slim = sync_slim_prompts(std::slice::from_ref(&p));
    assert_eq!(slim.len(), 1);
    assert!(slim[0].image.is_empty() && slim[0].image_text.is_empty());
    let mut expected = serde_json::to_value(&p).unwrap();
    expected["image"] = "".into();
    expected["image_text"] = "".into();
    assert_eq!(serde_json::to_value(&slim[0]).unwrap(), expected, "every other field is carried over");
    let placement = SyncPlacement::default();
    assert_eq!(prompt_to_md(&slim[0], &placement), prompt_to_md(&p, &placement), "the file text does not depend on the picture");
}

#[test]
fn a_settled_folder_is_not_stat_ed_file_by_file() {
    let prompts = library(30);
    let dir = settled_folder("listing-quiet", &prompts);
    let before = mtimes(&dir, &prompts);
    let listing = SyncListing::read(&dir);
    let at = stats();
    let failed = sync_write_dir_listed(&dir, &prompts, &Settings::default(), &|_| false, listing.as_ref(), false, &|_, _, _| {});
    assert_eq!(failed, 0);
    assert_eq!(stats() - at, 0, "the listing carried every stamp: no file needed a stat of its own");
    assert_eq!(mtimes(&dir, &prompts), before, "nothing was rewritten");

    let at = stats();
    sync_write_dir_listed(&dir, &prompts, &Settings::default(), &|_| false, listing.as_ref(), true, &|_, _, _| {});
    assert_eq!(stats() - at, prompts.len(), "a full round stats every file itself");
    assert_eq!(mtimes(&dir, &prompts), before, "and still rewrites nothing");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_edited_prompt_gets_its_file_rewritten_and_the_others_do_not() {
    let mut prompts = library(12);
    let dir = settled_folder("listing-edit", &prompts);
    let before = mtimes(&dir, &prompts);
    prompts[4].text = "a new text".into();
    let listing = SyncListing::read(&dir);
    let failed = sync_write_dir_listed(&dir, &prompts, &Settings::default(), &|_| false, listing.as_ref(), false, &|_, _, _| {});
    assert_eq!(failed, 0);
    let after = mtimes(&dir, &prompts);
    for i in 0..prompts.len() {
        assert_eq!(after[i] != before[i], i == 4, "file {i}: rewritten exactly when its prompt changed");
    }
    let text = fs::read_to_string(dir.join("w004.md")).unwrap();
    assert!(text.contains("a new text"), "the edited text is in the file: {text}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_stale_listing_cannot_make_the_writer_skip_a_changed_prompt() {
    let mut prompts = library(6);
    let dir = settled_folder("listing-stale", &prompts);
    // The listing as it was before anything below happened: it will still show these stamps
    // after the files changed, as Windows does for a file another program holds open.
    let stale = SyncListing::read(&dir);
    prompts[2].text = "changed in the app".into();
    // One file is also replaced from outside, with a prompt of this feature in it.
    let outside = dir.join("w003.md");
    fs::write(&outside, fs::read_to_string(&outside).unwrap().replace("text 3", "typed in an editor")).unwrap();
    let failed = sync_write_dir_listed(&dir, &prompts, &Settings::default(), &|_| false, stale.as_ref(), false, &|_, _, _| {});
    assert_eq!(failed, 0);
    let rewritten = fs::read_to_string(dir.join("w002.md")).unwrap();
    assert!(rewritten.contains("changed in the app"), "the render changed, so the file is compared and written");
    let kept = fs::read_to_string(&outside).unwrap();
    assert!(kept.contains("typed in an editor"), "the outside edit is left for the poll, not written over: {kept}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_written_map_forgets_vanished_files_and_keeps_the_rest() {
    let mut prompts = library(5);
    let dir = settled_folder("listing-forget", &prompts);
    let other = sync_tmp_dir("listing-forget-other");
    let alive = other.join("elsewhere.md");
    fs::write(&alive, "x").unwrap();
    let gone = other.join("vanished.md");
    sync_written_lock().insert(sync_seen_key(&alive), (1, SyncStamp::default()));
    sync_written_lock().insert(sync_seen_key(&gone), (1, SyncStamp::default()));
    sync_synced_lock().insert(sync_seen_key(&alive), 1);
    sync_synced_lock().insert(sync_seen_key(&gone), 1);
    let removed = prompts.remove(1);
    let kept = prompts.clone();
    sync_write_dir_checked(&dir, &prompts, &Settings::default(), &|id| sync_id_is_live(&kept, id));
    assert!(!dir.join(format!("{}.md", removed.id)).exists(), "the orphan is swept");
    let key = |id: &str| sync_seen_key(&dir.join(format!("{id}.md")));
    assert!(!sync_written_lock().contains_key(&key(&removed.id)) && !sync_synced_lock().contains_key(&key(&removed.id)));
    for p in &prompts {
        assert!(sync_written_lock().contains_key(&key(&p.id)), "{} stays remembered", p.id);
        assert!(sync_synced_lock().contains_key(&key(&p.id)));
    }
    assert!(sync_written_lock().contains_key(&sync_seen_key(&alive)) && sync_synced_lock().contains_key(&sync_seen_key(&alive)));
    assert!(!sync_written_lock().contains_key(&sync_seen_key(&gone)) && !sync_synced_lock().contains_key(&sync_seen_key(&gone)));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&other);
}

#[test]
fn the_full_stat_clock_runs_per_folder_and_purpose() {
    let a = sync_tmp_dir("clock-a");
    let b = sync_tmp_dir("clock-b");
    assert!(sync_full_stat_due("write", &a), "the first look at a folder is a full round");
    assert!(!sync_full_stat_due("write", &a), "then the listing is trusted for a while");
    assert!(sync_full_stat_due("write", &b), "another folder has its own clock");
    assert!(sync_full_stat_due("scan", &a), "so does another purpose");
    let _ = fs::remove_dir_all(&a);
    let _ = fs::remove_dir_all(&b);
}

// An oversized file is skipped on every write round, but the log names it only once.
#[test]
fn an_oversized_sync_file_is_logged_once_per_name() {
    let name = "oversized-log-once-check.md";
    assert!(log_too_large_once(name));
    assert!(!log_too_large_once(name));
    assert!(log_too_large_once("oversized-log-once-other.md"));
}

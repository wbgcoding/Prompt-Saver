// The poll's scan takes stamps from the directory listing, with the files that matter stat-ed
// themselves and a full per-file round every 30 s.
use super::*;

fn stats() -> usize {
    STAMP_STATS.with(|c| c.get())
}

fn folder_of(tag: &str, n: usize) -> PathBuf {
    let dir = sync_tmp_dir(tag);
    for i in 0..n {
        write_ours(&dir, &format!("s{i:03}.md"), &format!("text number {i}"));
    }
    dir
}

// What the app remembers after it read and applied every file: handled, at the stamp on disk.
fn mark_handled(dir: &Path, n: usize) {
    for i in 0..n {
        let path = dir.join(format!("s{i:03}.md"));
        let stamp = sync_stamp_of(&path).unwrap();
        sync_seen_lock().insert(sync_seen_key(&path), SyncSeen { stamp, handled: true, hash: 0 });
    }
}

#[test]
fn listing_stamps_equal_the_stamps_of_the_files_themselves() {
    let dir = folder_of("scan-same", 50);
    let listing = SyncListing::read(&dir).unwrap();
    for i in 0..50 {
        let name = format!("s{i:03}.md");
        assert_eq!(listing.stamp(&name), sync_stamp_of(&dir.join(&name)), "{name}");
    }
    // The scan hands the very same stamps to the reader, whichever way it got them.
    sync_scan_folder(&dir).unwrap();
    let (to_read, files, _) = sync_scan_folder(&dir).unwrap();
    assert_eq!((to_read.len(), files), (50, 50));
    for r in &to_read {
        assert_eq!(Some(r.stamp), sync_stamp_of(&r.path), "{}", r.name);
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_handled_folder_is_scanned_without_a_stat_of_any_file() {
    let dir = folder_of("scan-quiet", 40);
    mark_handled(&dir, 40);
    let at = stats();
    let ((to_read, files, _), _) = sync_scan_folder_with(&dir, false, &|_, listed| listed).unwrap();
    assert_eq!((to_read.len(), files), (0, 40));
    assert_eq!(stats() - at, 0, "the listing vouched for every file");
    let at = stats();
    let ((to_read, ..), _) = sync_scan_folder_with(&dir, true, &|_, listed| listed).unwrap();
    assert!(to_read.is_empty());
    assert_eq!(stats() - at, 40, "a full round stats each file itself");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_changed_or_unread_file_is_always_stat_ed_itself() {
    let dir = folder_of("scan-flagged", 10);
    mark_handled(&dir, 10);
    // s002: noted but not read yet (the settle round passed): the scan reads it, on its own stat.
    let unread = dir.join("s002.md");
    {
        let mut seen = sync_seen_lock();
        seen.get_mut(&sync_seen_key(&unread)).unwrap().handled = false;
    }
    // s005: its date moved, as the listing shows at once for a file nobody holds open.
    let touched = dir.join("s005.md");
    let f = fs::OpenOptions::new().write(true).open(&touched).unwrap();
    f.set_times(fs::FileTimes::new().set_modified(SystemTime::now() - Duration::from_secs(90))).unwrap();
    drop(f);
    let at = stats();
    let ((to_read, ..), _) = sync_scan_folder_with(&dir, false, &|_, listed| listed).unwrap();
    assert_eq!(stats() - at, 2, "exactly the two flagged files were stat-ed");
    let names: Vec<&str> = to_read.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["s002.md"], "the unread one is read; the touched one settles first");
    assert!(!sync_seen_lock().get(&sync_seen_key(&touched)).unwrap().handled, "the touched file waits for its settle round");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_edit_the_listing_hides_is_found_by_the_full_round() {
    let dir = folder_of("scan-stale", 8);
    mark_handled(&dir, 8);
    let path = dir.join("s003.md");
    let old = sync_stamp_of(&path).unwrap();
    fs::write(&path, "---\nname: n\ncolor: \ntags: \nnotes: \n---\nan editor saved a longer text than before\n").unwrap();
    let now = sync_stamp_of(&path).unwrap();
    assert_ne!(now, old);
    // The listing keeps showing the old stamp for it, as Windows does for a file another program
    // holds open.
    let stale = |p: &Path, listed: Option<SyncStamp>| if p.ends_with("s003.md") { Some(old) } else { listed };

    let ((to_read, ..), _) = sync_scan_folder_with(&dir, false, &stale).unwrap();
    assert!(to_read.is_empty());
    assert!(sync_seen_lock().get(&sync_seen_key(&path)).unwrap().handled, "an ordinary round cannot see it: that is the bound");

    // The full round (at most 30 s later) stats the file itself.
    let ((to_read, ..), _) = sync_scan_folder_with(&dir, true, &stale).unwrap();
    assert!(to_read.is_empty(), "first seen at the new stamp: it settles");
    let seen = *sync_seen_lock().get(&sync_seen_key(&path)).unwrap();
    assert!(!seen.handled && seen.stamp == now);

    // Next ordinary round: the listing still shows the old stamp, which is not the remembered one,
    // so the file is stat-ed, found unchanged and read.
    let ((to_read, ..), _) = sync_scan_folder_with(&dir, false, &stale).unwrap();
    let names: Vec<&str> = to_read.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["s003.md"]);
    assert_eq!(to_read[0].stamp, now);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_delete_markers_come_out_of_the_same_scan() {
    let dir = folder_of("scan-tombs", 3);
    for id in ["gone1", "gone2", "gone3"] {
        fs::write(dir.join(format!("{id}.deleted")), "1700000000").unwrap();
    }
    fs::write(dir.join("not a safe id.deleted"), "1").unwrap();
    fs::write(dir.join("notes.txt"), "x").unwrap();
    let ((_, files, _), tomb_files) = sync_scan_folder_with(&dir, true, &|_, listed| listed).unwrap();
    assert_eq!(files, 3, "markers are no prompt files");
    let mut names: Vec<String> = tomb_files.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["gone1.deleted", "gone2.deleted", "gone3.deleted"]);
    let mut tombs = sync_tombs_from(&tomb_files);
    tombs.sort();
    assert_eq!(tombs.len(), 3);
    assert!(tombs.iter().all(|(_, _, text)| text == "1700000000"));
    let _ = fs::remove_dir_all(&dir);
}

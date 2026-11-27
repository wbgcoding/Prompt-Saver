use super::*;
use super::md_sync_multi_common::*;

#[test]
fn multi_the_lock_of_a_dead_process_is_taken_over_after_the_stale_age() {
    let rig = Rig::new();
    let id = rig.a.add("Locked", "text");
    let lock = sync_lock_path(&rig.dir.join(format!("{id}.md")));
    fs::create_dir_all(&rig.dir).unwrap();
    // No process has this id.
    fs::write(&lock, lock_text(&local_host_name(), 4294967290, unix_ns_now())).unwrap();
    rig.a.step(&rig.dir);
    assert!(!rig.dir.join(format!("{id}.md")).exists(), "a young lock must keep the file out for now");
    age_file(&lock, SYNC_LOCK_STALE_SECS + 5);
    rig.settle();
    assert!(rig.b.get(&id).is_some(), "the stale lock was never taken over");
    rig.assert_converged();
}

#[test]
fn multi_a_write_that_met_a_lock_is_counted_as_failed_and_retried() {
    let rig = Rig::new();
    let id = rig.a.add("Held", "text");
    fs::create_dir_all(&rig.dir).unwrap();
    // The prompt's file exists with other text, so the write has to take the lock.
    let md = rig.dir.join(format!("{id}.md"));
    fs::write(&md, "---\nname: Held\n---\nold\n").unwrap();
    let lock = sync_lock_path(&md);
    fs::write(&lock, lock_text(&local_host_name(), std::process::id(), unix_ns_now())).unwrap();
    assert!(rig.a.flush(&rig.dir) >= 1, "a skipped file must be counted, or nobody retries it");
    fs::remove_file(&lock).unwrap();
}

#[test]
fn multi_a_lock_from_another_computer_waits_a_full_minute() {
    let rig = Rig::new();
    let id = rig.a.add("Remote lock", "text");
    let md = rig.dir.join(format!("{id}.md"));
    fs::create_dir_all(&rig.dir).unwrap();
    let lock = sync_lock_path(&md);
    // This computer has no process with that id, but the holder is somewhere else.
    fs::write(&lock, lock_text("SOME-OTHER-PC", 4294967290, unix_ns_now())).unwrap();
    age_file(&lock, SYNC_LOCK_STALE_SECS + 30);
    assert!(!sync_lock_is_stale(&lock), "a lock of another computer was judged by this computer's process table");
    age_file(&lock, 70);
    assert!(sync_lock_is_stale(&lock), "a lock of another computer never expires");
}

#[test]
fn multi_a_lock_dated_in_the_future_is_not_old() {
    let dir = sync_tmp_dir("lock-future");
    let lock = dir.join("p.md.lock");
    fs::write(&lock, lock_text(&local_host_name(), 4294967290, unix_ns_now())).unwrap();
    let f = fs::OpenOptions::new().write(true).open(&lock).unwrap();
    f.set_modified(SystemTime::now() + Duration::from_secs(120)).unwrap();
    drop(f);
    assert!(!sync_lock_is_stale(&lock), "a lock from a clock that runs ahead was taken as old");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn multi_releasing_removes_only_the_lock_this_instance_took() {
    let dir = sync_tmp_dir("lock-own");
    let md = dir.join("p.md");
    assert!(sync_lock_acquire(&md));
    let lock = sync_lock_path(&md);
    // Somebody else took the file over meanwhile.
    fs::write(&lock, lock_text("SOME-OTHER-PC", 1, 1)).unwrap();
    sync_lock_release(&md);
    assert!(lock.exists(), "release deleted a lock that another writer holds");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn multi_a_lock_whose_process_id_was_taken_by_a_newer_process_is_stale() {
    let dir = sync_tmp_dir("lock-reuse");
    let lock = dir.join("p.md.lock");
    // This very process holds the id, but it started long after the lock was written.
    fs::write(&lock, lock_text(&local_host_name(), std::process::id(), 1)).unwrap();
    age_file(&lock, SYNC_LOCK_STALE_SECS + 5);
    assert!(sync_lock_is_stale(&lock), "a reused process id keeps a dead writer's lock alive for good");
    // The lock this process writes itself is never stale.
    let md = dir.join("q.md");
    assert!(sync_lock_acquire(&md));
    age_file(&sync_lock_path(&md), SYNC_LOCK_STALE_SECS * 20);
    assert!(!sync_lock_is_stale(&sync_lock_path(&md)));
    sync_lock_release(&md);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn multi_a_process_that_cannot_be_opened_still_counts_as_alive() {
    // The System process (id 4) is refused to an ordinary user and is certainly running.
    assert!(pid_is_alive(4));
}

// Two computers judge the same dead lock stale at once. The first replaces it with a fresh lock;
// the second, still acting on its earlier read, must not remove that fresh lock.
#[test]
fn multi_two_takeovers_of_one_dead_lock_leave_only_one_holder() {
    let dir = sync_tmp_dir("lock-takeover-race");
    let lock = dir.join("p.md.lock");
    let dead = lock_text("DEAD-PC", 7, 1);
    fs::write(&lock, &dead).unwrap();
    age_file(&lock, SYNC_LOCK_STALE_SECS + 5);
    let (a, b) = (lock_text("PC-A", 1, 10), lock_text("PC-B", 2, 20));
    assert!(sync_lock_take_over(&lock, &dead, &a));
    assert!(!sync_lock_take_over(&lock, &dead, &b), "the second claimant took a lock that was already replaced");
    assert_eq!(fs::read_to_string(&lock).unwrap(), a, "the first holder's lock stays");
    let leftovers: Vec<String> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(leftovers, vec!["p.md.lock".to_string()], "no claim file stays behind");
    let _ = fs::remove_dir_all(&dir);
}

// A claim left by a computer that died inside the takeover blocks the lock only for a stale limit.
#[test]
fn multi_a_dead_claimants_claim_file_is_cleared_after_the_stale_limit() {
    let dir = sync_tmp_dir("lock-claim-stale");
    let lock = dir.join("p.md.lock");
    let dead = lock_text("DEAD-PC", 7, 1);
    fs::write(&lock, &dead).unwrap();
    let claim = sync_claim_path(&lock, &dead);
    fs::write(&claim, "").unwrap();
    let mine = lock_text("PC-A", 1, 10);
    assert!(!sync_lock_take_over(&lock, &dead, &mine), "a fresh claim is respected");
    age_file(&claim, SYNC_LOCK_STALE_SECS + 5);
    assert!(sync_lock_take_over(&lock, &dead, &mine), "an abandoned claim does not block the file for good");
    assert_eq!(fs::read_to_string(&lock).unwrap(), mine);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn multi_a_lock_of_this_process_that_it_failed_to_remove_does_not_block_the_file_for_good() {
    let dir = sync_tmp_dir("lock-leftover");
    let md = dir.join("p.md");
    assert!(sync_lock_acquire(&md));
    let lock = sync_lock_path(&md);
    // The release could not remove the file and forgot the lock all the same.
    let text = fs::read_to_string(&lock).unwrap();
    // Only this lock's entry: clearing the whole table would also drop locks that tests running
    // in parallel hold, which then read as stale.
    sync_state().locks.lock().unwrap().retain(|_, t| *t != text);
    assert!(lock.exists());
    assert!(!sync_lock_is_stale(&lock), "a young lock is left for the stale age");
    age_file(&lock, SYNC_LOCK_STALE_SECS + 5);
    assert!(sync_lock_is_stale(&lock), "a lock this process lost track of blocks its file until restart: {text:?}");
    assert!(sync_lock_acquire(&md), "the leftover lock was never taken over");
    sync_lock_release(&md);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn multi_a_lock_dated_far_ahead_becomes_old_by_the_time_this_instance_has_seen_it() {
    let rig = Rig::new();
    let lock = rig.dir.join("p.md.lock");
    fs::write(&lock, lock_text("OTHER-PC", 1, unix_ns_now())).unwrap();
    let f = fs::OpenOptions::new().write(true).open(&lock).unwrap();
    f.set_modified(SystemTime::now() + Duration::from_secs(7200)).unwrap();
    drop(f);
    rig.a.run(|| {
        assert!(!sync_lock_is_stale(&lock), "just seen: not old");
    });
    rig.a.skew(SYNC_LOCK_FOREIGN_STALE_SECS as i64 + 5);
    rig.a.run(|| {
        assert!(sync_lock_is_stale(&lock), "a crashed writer with a fast clock blocked the file for hours");
    });
}

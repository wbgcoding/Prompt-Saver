use super::*;

// The checks below compare multi-line source text; a checkout with Windows line endings
// must read the same as one with Unix endings.
macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

#[cfg(windows)]
#[test]
fn only_a_confidential_copy_opts_out_of_clipboard_history() {
    assert!(clipwatch::private_formats(false).is_empty());
    let secret = clipwatch::private_formats(true);
    for name in ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard", "ExcludeClipboardContentFromMonitorProcessing"] {
        assert!(secret.contains(&name), "{name} missing");
    }
}

#[cfg(windows)]
#[test]
fn a_flagged_or_confidential_copy_takes_the_private_write_for_single_and_chain() {
    let parts = ["**a**".to_string(), "b".to_string()];
    assert_eq!(single_write("**x**", true), TextWrite::Private);
    assert_eq!(chain_write("**a**\n\nb", &parts, true), TextWrite::Private);
    assert!(matches!(single_write("**x**", false), TextWrite::Formatted(_)));
    assert!(matches!(chain_write("**a**\n\nb", &parts, false), TextWrite::Formatted(_)));
    assert_eq!(single_write("x", false), TextWrite::Plain);

    let prompts = [Prompt { id: "s".into(), secret: true, ..Prompt::default() }];
    assert!(copy_is_secret(&prompts, None, true), "a copy without an id trusts the flag");
    assert!(copy_is_secret(&prompts, Some("s"), false), "the prompt's own mark still counts");
    assert!(copy_is_secret(&prompts, Some("gone"), true));
    assert!(!copy_is_secret(&prompts, None, false));
}

#[cfg(windows)]
#[test]
fn a_confidential_session_renders_nothing_into_a_promise_without_the_private_formats() {
    let mut p = clipwatch::Privacy::new(true);
    assert!(!p.may_render());
    assert_eq!(p.hand_out(true, "secret"), "");
    p.mark();
    assert!(p.may_render());
    assert_eq!(p.hand_out(true, "secret"), "secret");
    assert_eq!(p.hand_out(false, "secret"), "");
    assert_eq!(clipwatch::Privacy::new(false).hand_out(true, "plain"), "plain");
}

#[cfg(windows)]
#[test]
fn a_prompt_made_confidential_during_its_session_needs_a_new_marked_promise() {
    let mut p = clipwatch::Privacy::new(false);
    p.mark();
    p.raise(true);
    assert!(!p.may_render(), "the standing promise carries no opt-out formats");
    p.mark();
    p.raise(false);
    assert_eq!(p.hand_out(false, "secret"), "", "once confidential, the session stays so");
    assert_eq!(p.hand_out(true, "secret"), "secret");
}

#[test]
fn the_clipboard_inbox_takes_up_to_the_character_limit_and_no_more() {
    use clipwatch::{should_store, CLIP_INBOX_MAX_CHARS};
    assert_eq!(CLIP_INBOX_MAX_CHARS, 200_000);
    // Spaces between letters keep the password heuristic out of this test.
    let exact = format!("{}aa", "a ".repeat(CLIP_INBOX_MAX_CHARS / 2 - 1));
    assert_eq!(exact.trim().chars().count(), CLIP_INBOX_MAX_CHARS);
    assert!(should_store(&exact, 3), "200 000 characters are kept");
    let over = format!("{exact}b");
    assert_eq!(over.trim().chars().count(), CLIP_INBOX_MAX_CHARS + 1);
    assert!(!should_store(&over, 3), "200 001 characters are skipped");
    // Multi-byte characters count once: 200 000 of them are 600 000 bytes, still in.
    assert!(should_store(&"€".repeat(CLIP_INBOX_MAX_CHARS), 3));
    assert!(!should_store(&"€".repeat(CLIP_INBOX_MAX_CHARS + 1), 3));
    // The byte shortcut: far past four bytes a character is out without counting.
    assert!(!should_store(&"a".repeat(CLIP_INBOX_MAX_CHARS * 4 + 1), 3));
    assert!(!should_store("ab", 3), "the minimum length still applies");
    assert!(should_store("abc", 3));
}

#[test]
fn a_clipboard_text_block_past_the_character_limit_in_bytes_is_never_read() {
    use clipwatch::{text_block_within_limit, CLIP_INBOX_MAX_CHARS, CLIP_INBOX_MAX_UNICODE_BYTES};
    assert_eq!(CLIP_INBOX_MAX_UNICODE_BYTES, CLIP_INBOX_MAX_CHARS * 4 + 2);
    assert!(text_block_within_limit(0));
    assert!(text_block_within_limit((CLIP_INBOX_MAX_CHARS + 1) * 2), "a limit-size text in UTF-16 plus its NUL fits");
    assert!(text_block_within_limit(CLIP_INBOX_MAX_UNICODE_BYTES));
    assert!(!text_block_within_limit(CLIP_INBOX_MAX_UNICODE_BYTES + 1));
    assert!(!text_block_within_limit(300 * 1024 * 1024), "a 300 MB block is refused unread");
}

#[cfg(windows)]
#[test]
fn a_locked_vault_delivers_no_confidential_text() {
    assert_eq!(clipwatch::deliverable_text(true, false, "secret"), "");
    assert_eq!(clipwatch::deliverable_text(true, true, "secret"), "secret");
    assert_eq!(clipwatch::deliverable_text(false, false, "plain"), "plain");
}

// Structural fix, no red unit test: a refused clipboard promise or listener cannot be provoked
// without owning the system clipboard.
#[test]
fn a_refused_clipboard_promise_ends_the_session() {
    let src = source!("../clipwatch.rs");
    // A delayed-render SetClipboardData returns NULL on success too, so its return value
    // must never decide whether the promise stands.
    assert!(!src.contains("SetClipboardData(CF_UNICODETEXT, 0) != 0"));
    assert!(src.contains("promised = IsClipboardFormatAvailable(CF_UNICODETEXT) != 0;"));
    assert!(src.contains("end_session_with_plain_write(epoch, is_first, true);"));
    assert!(src.contains("if AddClipboardFormatListener(hwnd) == 0 {"));
}

#[cfg(windows)]
#[test]
fn a_busy_clipboard_is_retried_a_bounded_number_of_times() {
    assert_eq!(clipwatch::open_retry_delay(0), Some(15));
    assert_eq!(clipwatch::open_retry_delay(9), Some(15));
    assert_eq!(clipwatch::open_retry_delay(10), None);
}

// The retry loop and the render timing need a clipboard held by another app, so the wiring is
// pinned in the source.
#[test]
fn a_rearm_retries_and_the_render_answer_leaves_the_judging_to_a_posted_message() {
    let src = source!("../clipwatch.rs");
    let open = &src[src.find("fn open_and_promise").unwrap()..];
    let open = &open[..open.find("\n}\n").unwrap()];
    assert!(open.contains("open_retry_delay(attempt)"), "a failed re-arm open must retry first");
    assert!(open.find("open_retry_delay").unwrap() < open.find("end_session_with_plain_write").unwrap());
    let render = &src[src.find("fn handle_render_format").unwrap()..];
    let render = &render[..render.find("\n}\n").unwrap()];
    assert!(render.contains("WM_APP_JUDGE"), "the judgement runs from a posted message");
    assert!(!render.contains("lock(&state)"), "the render answer takes no Db lock");
    assert!(!render.contains("emit_rotation_changed"));
}

// The render answers run on the pasting app's clock: none of them may wait for the Db lock.
#[test]
fn the_render_paths_ask_the_vault_without_the_db_lock() {
    let src = source!("../clipwatch.rs");
    let live = &src[src.find("fn vault_is_live").unwrap()..];
    let live = &live[..live.find("\n}\n").unwrap()];
    assert!(!live.contains("lock(") && !live.contains("state::<Db>"), "the vault probe must not touch the store");
    for name in ["fn handle_render_format", "fn handle_render_all", "fn handle_app_end"] {
        let body = &src[src.find(name).unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        assert!(!body.contains("vault_is_live()"), "{name} must pass the timeout kept in the session");
    }
}

#[test]
fn a_force_end_with_a_busy_clipboard_keeps_the_text_for_the_next_render() {
    let src = source!("../clipwatch.rs");
    let end = &src[src.find("fn handle_app_end").unwrap()..];
    let end = &end[..end.find("\n}\n").unwrap()];
    // The session is not taken before the open: it stays, marked as ending, until delivered.
    assert!(!end.contains(".take()"));
    assert!(end.contains("session.ending = true;"));
    assert!(end.contains("open_retry_delay(attempt)"));
    let render = &src[src.find("fn handle_render_format").unwrap()..];
    let render = &render[..render.find("\n}\n").unwrap()];
    assert!(render.contains("session.ending"), "a render delivers the text of an ending session");
}

#[test]
fn a_failed_message_window_is_logged() {
    let src = source!("../clipwatch.rs");
    let at = src.find("if hwnd == 0 {\n            append_crash_log(").expect("log before the early return");
    assert!(src[at..at + 260].contains("could not create the message window"));
}

// A window procedure that waits for the store stalls every program that touches the clipboard.
#[test]
fn the_window_procedure_never_takes_the_store_lock_itself() {
    let src = source!("../clipwatch.rs");
    let start = src.find("unsafe extern \"system\" fn wndproc").unwrap();
    let proc_ = &src[start..src[start..].find("\n}\n").map(|n| start + n).unwrap()];
    for direct in ["on_clipboard_update", "handle_judge", "lock(&", "app.state::<Db>"] {
        assert!(!proc_.contains(direct), "the window procedure calls {direct} itself");
    }
    assert!(proc_.contains("queue_job(Job::ClipUpdate(") && proc_.contains("queue_job(Job::Judge)"));
}

#[test]
fn queued_work_runs_in_order_and_pushing_never_waits_for_a_busy_worker() {
    use std::sync::{mpsc, Arc, Mutex};
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let (done_tx, done_rx) = mpsc::channel::<u32>();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_in = Arc::clone(&seen);
    let release_rx = Mutex::new(release_rx);
    let queue = work_queue::WorkQueue::spawn("test-worker", move |n: u32| {
        if n == 1 {
            // The first job holds the worker, as a store lock held elsewhere would.
            release_rx.lock().unwrap().recv().unwrap();
        }
        seen_in.lock().unwrap().push(n);
        let _ = done_tx.send(n);
    })
    .unwrap();
    for n in 1..=5 {
        assert!(queue.push(n).is_ok(), "push {n} must return at once while the worker is busy");
    }
    assert!(seen.lock().unwrap().is_empty(), "nothing finished while the first job is held");
    release_tx.send(()).unwrap();
    for _ in 0..5 {
        done_rx.recv_timeout(std::time::Duration::from_secs(5)).expect("every queued job runs");
    }
    assert_eq!(*seen.lock().unwrap(), vec![1, 2, 3, 4, 5]);
}

#[test]
fn a_panicking_job_does_not_end_the_worker() {
    let (tx, rx) = std::sync::mpsc::channel::<u32>();
    let queue = work_queue::WorkQueue::spawn("test-worker-panic", move |n: u32| {
        if n == 0 {
            panic!("a job that fails");
        }
        let _ = tx.send(n);
    })
    .unwrap();
    queue.push(0).unwrap();
    queue.push(7).unwrap();
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap(), 7);
}

// stop() clears the shared app handle right after it hands the worker its last jobs, which must
// still run to their end: they take their handle from the worker, not from that shared slot.
#[test]
fn queued_jobs_run_with_the_handle_the_worker_owns() {
    let src = source!("../clipwatch.rs");
    for head in ["fn on_clipboard_update(", "fn handle_judge("] {
        let at = src.find(head).unwrap_or_else(|| panic!("{head}"));
        let body = &src[at..at + src[at..].find("\n}\n").unwrap()];
        assert!(!body.contains("WATCHER_APP"), "{head} reads the shared handle that stop() has already cleared");
        assert!(body.starts_with(&format!("{head}app: &AppHandle")), "{head} takes the app it runs with");
    }
    let start = &src[src.find("pub fn start(").unwrap()..src.find("pub fn stop(").unwrap()];
    assert!(start.contains("let job_app = app.clone();") && start.contains("move |job|"), "the worker closure owns its handle");
}

// The window procedure decides from a copy of the opt-in, never from the store.
#[test]
fn the_watcher_opt_in_is_mirrored_for_the_window_procedure() {
    let mut s = Settings::default();
    clipwatch::mirror_enabled(&s);
    assert!(!clipwatch::watch_enabled(), "off by default");
    s.ui_flags.insert("clipWatcher".into(), true);
    clipwatch::mirror_enabled(&s);
    assert!(clipwatch::watch_enabled());
    // Every settings load and write refreshes it together with the tray mirror.
    s.ui_flags.insert("clipWatcher".into(), false);
    mirror_minimize_to_tray(&s);
    assert!(!clipwatch::watch_enabled());
    s.ui_flags.insert("clipWatcher".into(), true);
    mirror_minimize_to_tray(&s);
    assert!(clipwatch::watch_enabled());
    clipwatch::mirror_enabled(&Settings::default());
}

// The clipboard is read once, in the window procedure's step, so the worker applies the text of
// the update it was queued for and never one that arrived later.
#[test]
fn the_clipboard_is_read_before_the_job_is_queued_not_by_the_worker() {
    let src = source!("../clipwatch.rs");
    let body_of = |head: &str| {
        let at = src.find(head).unwrap_or_else(|| panic!("{head}"));
        src[at..at + src[at..].find("\n}\n").unwrap()].to_string()
    };
    let worker = body_of("fn on_clipboard_update(");
    for read in ["arboard", "GetClipboardOwner", "RegisterClipboardFormatW", "SELF_READ", "clipWatcher"] {
        assert!(!worker.contains(read), "the worker job touches the clipboard or the opt-in via {read}");
    }
    let reader = body_of("fn read_inbox_candidate(");
    for lock_use in ["lock(", "state::<Db>", "WATCHER_APP"] {
        assert!(!reader.contains(lock_use), "the window procedure's read takes {lock_use}");
    }
    assert!(reader.contains("watch_enabled()") && reader.contains("arboard") && reader.contains("GetClipboardOwner"));
    let proc_start = src.find("unsafe extern \"system\" fn wndproc").unwrap();
    let proc_ = &src[proc_start..proc_start + src[proc_start..].find("\n}\n").unwrap()];
    assert!(proc_.contains("read_inbox_candidate()"), "the update branch reads the text itself");
}

#[test]
fn a_dismissed_copy_can_be_stored_again() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE clip_inbox(id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, text TEXT NOT NULL);")
        .unwrap();
    let rows = || conn.query_row("SELECT COUNT(*) FROM clip_inbox", [], |r| r.get::<_, i64>(0)).unwrap();
    let mut last = None;
    assert!(clipwatch::store_inbox_clip(&conn, &mut last, 7, 1, "text", 50));
    assert!(!clipwatch::store_inbox_clip(&conn, &mut last, 7, 2, "text", 50), "a repeat of the row on show is skipped");
    assert_eq!(rows(), 1);
    conn.execute("DELETE FROM clip_inbox", []).unwrap();
    assert!(clipwatch::store_inbox_clip(&conn, &mut last, 7, 3, "text", 50), "after a dismiss it counts as new");
    assert_eq!(rows(), 1);
    conn.execute_batch("DROP TABLE clip_inbox").unwrap();
    assert!(!clipwatch::store_inbox_clip(&conn, &mut last, 8, 4, "other", 50));
    assert_eq!(last.map(|(h, _)| h), Some(7), "a failed write is not remembered");
}

// Needs a second copy between a posted message and its handling, so the wiring is pinned in the
// source: nothing meant for one session may end, judge or start the next one.
#[test]
fn messages_of_an_older_paste_session_leave_a_newer_one_alone() {
    let src = source!("../clipwatch.rs");
    let body_of = |head: &str| {
        let at = src.find(head).unwrap_or_else(|| panic!("{head}"));
        src[at..at + src[at..].find("\n}\n").unwrap()].to_string()
    };
    assert!(body_of("fn post_end(").contains("WM_APP_END, epoch as usize"));
    let end = body_of("fn handle_app_end(");
    assert!(end.find("session.epoch as usize != asked").unwrap() < end.find("session.ending = true").unwrap());
    let render = body_of("fn handle_render_format(");
    assert!(render.find("session.session_start == 0").unwrap() < render.find("WM_APP_JUDGE").unwrap());
    let open = body_of("fn open_and_promise(");
    assert!(open.contains("g.as_mut().filter(|s| s.epoch == epoch) else"));
    assert!(body_of("fn end_session_with_plain_write(").contains("vault_is_live("), "a timed out vault hands out nothing");
}

#[cfg(windows)]
#[test]
fn the_last_own_copies_are_remembered_not_only_the_newest() {
    let mut own = std::collections::VecDeque::new();
    for h in 0..20u64 {
        clipwatch::remember_own(&mut own, h);
    }
    assert_eq!(own.len(), clipwatch::LAST_OWN_KEPT);
    assert!(own.contains(&18) && own.contains(&19) && !own.contains(&0));
    clipwatch::remember_own(&mut own, 15);
    assert_eq!(own.back(), Some(&15), "a repeated copy moves to the newest place");
    assert_eq!(own.len(), clipwatch::LAST_OWN_KEPT);
}

// Needs a clipboard held by another program, so the wiring is pinned in the source.
#[test]
fn a_first_arm_retries_a_busy_clipboard_and_a_lost_copy_is_reported() {
    let src = source!("../clipwatch.rs");
    let open = &src[src.find("fn open_and_promise").unwrap()..];
    let open = &open[..open.find("\n}\n").unwrap()];
    assert!(!open.contains("if !is_first {"), "the first arm retries like a re-arm");
    assert!(open.contains("REARM_FIRST.store(is_first"));
    assert!(src.contains("open_and_promise(hwnd, REARM_FIRST.load(Ordering::Acquire)"));
    let end = &src[src.find("fn end_session_with_plain_write").unwrap()..];
    let end = &end[..end.find("\n}\n").unwrap()];
    assert!(end.contains("clipboard-write-failed"));
}

// A password manager may replace the content between the check and the read.
#[cfg(windows)]
#[test]
fn a_text_marked_while_it_was_read_is_dropped() {
    let asked = std::cell::Cell::new(0);
    let marked_later = || {
        asked.set(asked.get() + 1);
        asked.get() > 1
    };
    let text = || Some("secret words".to_string());
    assert_eq!(clipwatch::read_unless_opted_out(marked_later, text), None);
    assert_eq!(clipwatch::read_unless_opted_out(|| false, text), text());
}

#[cfg(windows)]
#[test]
fn ending_an_older_session_leaves_the_newer_one() {
    let mut slot = Some(2u64);
    assert_eq!(clipwatch::take_if_epoch(&mut slot, 1, |e| *e), None);
    assert_eq!(slot, Some(2));
    assert_eq!(clipwatch::take_if_epoch(&mut slot, 2, |e| *e), Some(2));
    assert_eq!(slot, None);
}

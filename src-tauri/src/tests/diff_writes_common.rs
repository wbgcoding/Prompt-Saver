use super::*;

// ---- diff writes: a save only re-seals the rows that really changed ----

pub(super) fn row_test_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
             CREATE TABLE trash(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);",
    )
    .unwrap();
    conn
}

// (id, ord, stored blob) in stored order: the blob byte-for-byte, which is how
// these tests tell a rewritten row from an untouched one.
pub(super) fn stored_rows(conn: &Connection, table: &str) -> Vec<(String, i64, String)> {
    conn.prepare(&format!("SELECT id, ord, data FROM {table} ORDER BY ord"))
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .flatten()
        .collect()
}

pub(super) fn numbered_prompts(n: usize) -> Vec<Prompt> {
    (0..n)
        .map(|i| Prompt { name: format!("Name {i}"), ..test_prompt(&format!("id{i:03}")) })
        .collect()
}

pub(super) fn stored_prompt(blob: &str) -> Prompt {
    serde_json::from_str(&dec_str(blob)).unwrap()
}

// Prompt carries no PartialEq/Debug (nothing in the app compares two of them),
// so whole-prompt comparisons in these tests go through its json.
pub(super) fn as_json(p: &Prompt) -> String {
    serde_json::to_string(p).unwrap()
}

// Comparing blobs only proves nothing was re-sealed because sealing is
// randomised: the same text sealed twice comes out as different bytes. Assert
// that rather than assume it: where sealing is unavailable the rows are stored
// as plain text and the comparison is weaker, so the check is skipped there.
pub(super) fn sealing_is_randomised() -> bool {
    enc_str("probe").starts_with(ENC_PREFIX)
}

// Serializes every test that reads or mutates the process-global sealing state
// (STORE_SEALED, SEAL_NOTIFY) against each other: cargo test runs tests on
// separate threads by default, and these are the only globals any test
// deliberately flips. FORCE_PLAINTEXT_FALLBACK is thread-local (see enc_str)
// precisely so it needs no lock to stay isolated from unrelated tests.
pub(super) static SEAL_TEST_LOCK: Mutex<()> = Mutex::new(());

// The fallback must flip the flag and notify exactly once, even when a
// single save floods many rows through it: not once per row.
// Restores the process-global sealing state on drop: including on a panic
// partway through the test: so one failed assertion here can never leave
// state stuck for every other test that runs after it. FORCE_PLAINTEXT_FALLBACK
// is thread-local, but cargo test pools and reuses OS threads across tests, so
// a later test landing on this same thread would still inherit a stale `true`
// without this reset.
pub(super) struct SealOverrideGuard {
    pub(super) prior_sealed: bool,
}
impl Drop for SealOverrideGuard {
    fn drop(&mut self) {
        FORCE_PLAINTEXT_FALLBACK.with(|f| f.set(false));
        STORE_SEALED.store(self.prior_sealed, Ordering::Relaxed);
        *SEAL_NOTIFY.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

// record_error_log/ERROR_LOG is a shared static: serialise against other
// tests touching it, same reasoning as SEAL_TEST_LOCK above.
pub(super) static ERROR_LOG_TEST_LOCK: Mutex<()> = Mutex::new(());

// Deterministic, poorly compressible bytes, well past the 8 KiB copy buffer.
pub(super) fn stream_test_bytes(len: usize) -> Vec<u8> {
    let mut x: u32 = 0x1234_5678;
    (0..len)
        .map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 24) as u8
        })
        .collect()
}

// Stand-in for one stored setting plus one registry value.
pub(super) struct TwoStateWorld {
    pub(super) setting: bool,
    pub(super) os: Option<String>,
    pub(super) save_fails: bool,
    pub(super) os_fails: bool,
    pub(super) restore_save_fails: bool,
}

pub(super) fn run_two_state(w: &mut TwoStateWorld, want: bool) -> Result<(), String> {
    let prior = w.setting;
    let prior_os = w.os.clone();
    let os_cell = std::cell::RefCell::new(w.os.clone());
    let (os_fails, save_fails, restore_save_fails) = (w.os_fails, w.save_fails, w.restore_save_fails);
    let saved = std::cell::Cell::new(prior);
    let mut setting = prior;
    let result = two_state_change(
        &mut setting,
        prior_os,
        |s| {
            *s = want;
            if save_fails {
                false
            } else {
                saved.set(want);
                true
            }
        },
        |s, persist| {
            *s = prior;
            if !persist {
                return true;
            }
            if restore_save_fails {
                false
            } else {
                saved.set(prior);
                true
            }
        },
        || {
            // A failing registry write may still have changed the value.
            *os_cell.borrow_mut() = Some(format!("new-{want}"));
            if os_fails { Err("registry".to_string()) } else { Ok(()) }
        },
        |p| {
            *os_cell.borrow_mut() = p;
            Ok(())
        },
    );
    w.setting = saved.get();
    w.os = os_cell.into_inner();
    result
}

pub(super) fn fake_snapshot(root: &std::path::Path, name: &str) {
    let f = root.join(name);
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join(BACKUP_DB_GZ), b"x").unwrap();
}

// The text of the first fn called `name` (from its signature to the next top-level item), for
// source assertions about which thread a command runs its blocking work on.
pub(super) fn fn_text<'a>(src: &'a str, name: &str) -> &'a str {
    let at = src.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("fn {name} not found"));
    let rest = &src[at..];
    let tail = &rest[3..];
    let end = ["\n}\n", "\n}\r\n"].iter().filter_map(|p| tail.find(p)).min().map(|i| i + 3).unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn fn_text_ends_a_function_at_its_closing_brace_in_lf_and_crlf_sources() {
    let lf = "fn a() {\n    x();\n}\nfn b() {\n    spawn_blocking();\n}\n";
    let crlf = lf.replace('\n', "\r\n");
    for src in [lf, crlf.as_str()] {
        assert!(!fn_text(src, "a").contains("spawn_blocking"), "fn a must end at its own closing brace");
        assert!(fn_text(src, "b").contains("spawn_blocking"));
    }
}

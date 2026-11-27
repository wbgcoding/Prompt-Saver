use super::*;
use super::diff_writes_common::*;

// The whole point of the flag is that it describes the DISK, not an intention:
// whatever enc_str actually produced is what the window is told. Before this,
// a plaintext fallback was reported nowhere at all and the answer would have
// been a hardcoded "sealed" no matter what came back.
#[test]
fn store_sealed_reports_what_a_write_actually_did() {
    let _guard = SEAL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let really_sealed = enc_str("probe").starts_with(ENC_PREFIX);
    assert_eq!(
        store_sealed(),
        really_sealed,
        "the reported state must match what enc_str wrote, in both directions"
    );
}

// A row written through the real store writer must never carry its plaintext
// content on disk: proves the writer path, not just enc_str in isolation
// (already covered by the plain round-trip test above it).
#[test]
fn a_sealed_write_never_puts_the_plaintext_marker_on_disk() {
    let _guard = SEAL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !sealing_is_randomised() {
        return; // DPAPI unavailable on this machine -- nothing to prove here
    }
    let mut conn = row_test_db();
    const MARKER: &str = "PLAINTEXT-MARKER-206-must-never-reach-disk";
    let mut prompts = numbered_prompts(1);
    prompts[0].text = MARKER.into();
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let rows = stored_rows(&conn, "prompts");
    let blob = &rows[0].2;
    assert!(blob.starts_with(ENC_PREFIX), "a sealed write must carry the enc prefix");
    assert!(!blob.contains(MARKER), "the plaintext marker must never appear in the stored bytes: {blob}");
}

#[test]
fn a_flood_of_unsealed_writes_flips_the_flag_and_notifies_exactly_once() {
    let _guard = SEAL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // Install the counter BEFORE either flag flips. Flipping FORCE first left a
    // window where an unrelated, unguarded test's own enc_str call could catch
    // this test's one true-to-false transition while SEAL_NOTIFY was still the
    // previous (cleared) value: the flag still ended up unsealed, but nothing
    // was there to count it, so the assertion below saw zero calls.
    let calls = Arc::new(AtomicU64::new(0));
    let counter = calls.clone();
    *SEAL_NOTIFY.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(Arc::new(move || { counter.fetch_add(1, Ordering::Relaxed); }));
    let prior_sealed = STORE_SEALED.swap(true, Ordering::Relaxed);
    FORCE_PLAINTEXT_FALLBACK.with(|f| f.set(true));
    let _restore = SealOverrideGuard { prior_sealed };

    let mut conn = row_test_db();
    let prompts = numbered_prompts(50);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();

    assert!(!store_sealed(), "the flag must report unsealed once the fallback ran");
    assert_eq!(calls.load(Ordering::Relaxed), 1, "the notify must fire exactly once, not once per row");
}

// "A repaired profile re-seals on the next save" (the warning dialog's own
// words) is a promise about the ROW being written, not about STORE_SEALED --
// that flag stays sticky for the rest of the session on purpose (see its
// comment: an old plaintext row is not retroactively sealed just because a
// later write succeeded, so un-warning the user here would be misleading).
// enc_str re-checks DPAPI on every single call with no persisted "give up"
// state, so the row-level promise needs no new machinery: only a test that
// FORCE_PLAINTEXT_FALLBACK really is a per-call toggle and not a latch.
#[test]
fn a_write_after_a_forced_failure_is_sealed_again_once_dpapi_is_available() {
    let _guard = SEAL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !sealing_is_randomised() {
        return; // DPAPI unavailable on this machine -- nothing to prove here
    }
    let prior_sealed = STORE_SEALED.swap(true, Ordering::Relaxed);
    FORCE_PLAINTEXT_FALLBACK.with(|f| f.set(true));
    let _restore = SealOverrideGuard { prior_sealed };

    let unsealed = enc_str("written during the outage");
    assert!(!unsealed.starts_with(ENC_PREFIX), "the forced failure must fall back to plaintext");

    // The profile is "repaired": nothing but the thread-local override changes.
    FORCE_PLAINTEXT_FALLBACK.with(|f| f.set(false));
    let resealed = enc_str("written after the profile was repaired");
    assert!(resealed.starts_with(ENC_PREFIX), "a write with DPAPI available again must come out sealed");
}

// A plaintext-fallback value whose own text happens to start with the literal
// marker ENC_PREFIX ("enc:v1:") must still round-trip intact, not be misread
// as corrupt ciphertext and erased to "".
#[test]
fn plaintext_fallback_of_text_starting_with_enc_prefix_round_trips() {
    let _guard = SEAL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prior_sealed = STORE_SEALED.swap(true, Ordering::Relaxed);
    FORCE_PLAINTEXT_FALLBACK.with(|f| f.set(true));
    let _restore = SealOverrideGuard { prior_sealed };

    let text = "enc:v1:this looks like ciphertext but is not";
    let stored = enc_str(text);
    assert_ne!(stored, text, "the collision must be escaped, not written raw");
    assert_eq!(dec_str(&stored), text, "the original text must come back unchanged");
}

// PROMPT_SAVER_ALLOW_MULTI lets two full processes share one data directory.
// write_rows must not delete a row this process never learned about (added by
// another instance after this process's own load) just because that row is
// absent from this process's in-memory list.
#[test]
fn write_rows_preserves_a_row_unknown_to_this_process() {
    let mut conn = row_test_db();
    // "Process A" loads and writes its initial two prompts.
    let mut written_a = WrittenRows::new();
    let initial = numbered_prompts(2);
    db_write_prompts(&mut conn, &initial, &mut written_a).unwrap();

    // "Process B" independently adds a third prompt, never seen by A.
    let foreign = Prompt { name: "Foreign".into(), ..test_prompt("foreign") };
    let mut written_b = WrittenRows::new();
    let mut b_prompts = initial.clone();
    b_prompts.push(foreign.clone());
    db_write_prompts(&mut conn, &b_prompts, &mut written_b).unwrap();

    // A now saves again with its own (still two-item) list, unaware of B's row.
    db_write_prompts(&mut conn, &initial, &mut written_a).unwrap();

    let ids: Vec<String> = stored_rows(&conn, "prompts").into_iter().map(|(id, _, _)| id).collect();
    assert!(ids.contains(&"foreign".to_string()), "another instance's unseen row must survive: {ids:?}");
    assert_eq!(ids.len(), 3, "A's save must not touch B's row at all: {ids:?}");
}

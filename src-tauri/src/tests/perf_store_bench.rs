// Timing probes for the store hot paths. Not part of the ordinary run (`#[ignore]`):
//   cargo test --lib perf_store_ -- --ignored --nocapture --test-threads=1
// The corpus matches the perf corpus shape: 10% of the rows carry a ~400 KB image data URL, the
// text is ~120 words, and the rows are sealed with the real DPAPI.
use super::*;

fn bench_rows() -> usize {
    std::env::var("PS_BENCH_ROWS").ok().and_then(|v| v.parse().ok()).unwrap_or(10_000)
}

fn bench_image(seed: u64) -> String {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let bytes: Vec<u8> = (0..300_000)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect();
    format!("data:image/png;base64,{}", base64_encode(&bytes))
}

pub(super) fn bench_corpus(n: usize) -> Vec<Prompt> {
    let words = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma tau";
    let text = std::iter::repeat_n(words, 6).collect::<Vec<_>>().join(" ");
    let images: Vec<String> = (0..4).map(bench_image).collect();
    (0..n)
        .map(|i| Prompt {
            id: format!("id{i:06}"),
            name: format!("Prompt {i}"),
            text: format!("{text} {i}"),
            tags: vec!["bench".into(), format!("t{}", i % 17)],
            image: if i % 10 == 0 { images[(i / 10) % 4].clone() } else { String::new() },
            ..Default::default()
        })
        .collect()
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

#[test]
#[ignore = "timing probe, run by hand"]
fn perf_store_save_and_load() {
    let n = bench_rows();
    let mut prompts = bench_corpus(n);
    let mut conn = row_test_db();
    // PS_BENCH_ROWKEY=1 gives the database its row key, as every migrated data.db has; without it
    // the rows are sealed one by one with DPAPI, as before the row key.
    let keyed = std::env::var("PS_BENCH_ROWKEY").is_ok_and(|v| v == "1");
    if keyed {
        conn.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
        create_key_in_tx(&conn).unwrap();
        assert!(load_row_key(&conn).is_some(), "the bench database needs its row key");
    }
    println!("PERF rows={n} sealing: {}", if keyed { "row key (v2)" } else { "DPAPI per row (v1)" });
    let mut written = WrittenRows::new();

    let t = Instant::now();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    println!("PERF rows={n} first full write (seal all): {:.0} ms", ms(t));

    // A save that changes nothing: what every save pays for the rows it does not touch.
    let t = Instant::now();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    println!("PERF rows={n} save, nothing changed: {:.1} ms", ms(t));

    prompts[5].name = "Edited".into();
    let t = Instant::now();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    println!("PERF rows={n} save, one text-only row edited: {:.1} ms", ms(t));

    // Load (the startup path): unseal + parse + seed the row map.
    let t = Instant::now();
    let mut loaded = WrittenRows::new();
    let (rows, _settings, _plain, failures, _unreadable) = db_load(&conn, &mut loaded);
    println!("PERF rows={n} db_load: {:.0} ms (rows {}, failures {failures})", ms(t), rows.len());

    // After a load, a save with no change must not rewrite anything.
    let before = stored_rows(&conn, "prompts");
    let t = Instant::now();
    db_write_prompts(&mut conn, &rows, &mut loaded).unwrap();
    println!("PERF rows={n} first save after load, nothing changed: {:.1} ms", ms(t));
    let after = stored_rows(&conn, "prompts");
    let rewritten = before.iter().zip(after.iter()).filter(|(b, a)| b.2 != a.2).count();
    println!("PERF rows={n} rows rewritten by that save: {rewritten}");
}

fn bench_files() -> usize {
    std::env::var("PS_BENCH_FILES").ok().and_then(|v| v.parse().ok()).unwrap_or(10_000)
}

// The poll's stat pass over a folder of n files that were all handled already (the idle state
// the app sits in while the feature is on).
#[test]
#[ignore = "timing probe, run by hand"]
fn perf_store_sync_scan() {
    let n = bench_files();
    let dir = sync_tmp_dir("perf-scan");
    for i in 0..n {
        write_ours(&dir, &format!("p{i:06}.md"), "text");
    }
    let (first, ..) = sync_scan_folder(&dir).unwrap();
    assert!(first.is_empty());
    let (to_read, files, _) = sync_scan_folder(&dir).unwrap();
    assert_eq!((to_read.len(), files), (n, n));
    for r in &to_read {
        sync_seen_lock().insert(r.key.clone(), SyncSeen { stamp: r.stamp, handled: true, hash: 0 });
    }
    let mut best = f64::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        let (to_read, files, _) = sync_scan_folder(&dir).unwrap();
        best = best.min(ms(t));
        assert!(to_read.is_empty() && files == n);
    }
    println!("PERF files={n} idle sync_scan_folder (best of 5): {best:.1} ms");
    let _ = fs::remove_dir_all(&dir);
}

// One save with the folder sync on and nothing outstanding: the writer's pass over every prompt.
#[test]
#[ignore = "timing probe, run by hand"]
fn perf_store_sync_write() {
    let n = bench_rows();
    let prompts = bench_corpus(n);
    let settings = Settings::default();
    let dir = sync_tmp_dir("perf-write");
    let t = Instant::now();
    let failed = sync_write_dir_checked(&dir, &prompts, &settings, &|_| true);
    println!("PERF rows={n} first folder write (all files created): {:.0} ms (failed {failed})", ms(t));
    // A stamp younger than the trust window is not trusted, so let the files age first.
    std::thread::sleep(Duration::from_millis(2500));
    let t = Instant::now();
    sync_write_dir_checked(&dir, &prompts, &settings, &|_| true);
    println!("PERF rows={n} second folder write (compares and notes every file): {:.0} ms", ms(t));
    let mut best = f64::MAX;
    for _ in 0..3 {
        let t = Instant::now();
        let failed = sync_write_dir_checked(&dir, &prompts, &settings, &|_| true);
        best = best.min(ms(t));
        assert_eq!(failed, 0);
    }
    println!("PERF rows={n} steady folder write, nothing changed (best of 3): {best:.1} ms");
    let t = Instant::now();
    let copy = bench_sync_snapshot(&prompts);
    println!("PERF rows={n} library snapshot for the writer queue: {:.1} ms ({} rows)", ms(t), copy.len());
    let _ = fs::remove_dir_all(&dir);
}

fn bench_sync_snapshot(prompts: &[Prompt]) -> Vec<Prompt> {
    sync_slim_prompts(prompts)
}

#[test]
#[ignore = "timing probe, run by hand"]
fn perf_store_slim_json() {
    let prompts = bench_corpus(10_000);
    let _ = slim_prompts(&prompts, None);
    for _ in 0..5 {
        let t = Instant::now();
        let slim = slim_prompts(&prompts, None);
        let slim_ms = ms(t);
        let t = Instant::now();
        let json = serde_json::to_vec(&slim).unwrap();
        println!("PERF slim={slim_ms:.2} ms json={:.2} ms bytes={}", ms(t), json.len());
        if let Ok(path) = std::env::var("PS_BENCH_JSON") {
            fs::write(path, &json).unwrap();
        }
    }
}

// Where one picture row spends its load time, single threaded: read, base64, AES-GCM, UTF-8
// check, JSON parse, row hash.
#[test]
#[ignore = "timing probe, run by hand"]
fn perf_store_row_stages() {
    let mut conn = row_test_db();
    conn.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
    create_key_in_tx(&conn).unwrap();
    load_row_key(&conn).unwrap();
    let mut prompts = bench_corpus(100);
    for p in prompts.iter_mut() {
        if p.image.is_empty() {
            p.image = bench_image(7);
        }
    }
    db_write_prompts(&mut conn, &prompts, &mut WrittenRows::new()).unwrap();
    let t = Instant::now();
    let raw: Vec<String> = conn
        .prepare("SELECT data FROM prompts ORDER BY ord")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    let bytes: usize = raw.iter().map(String::len).sum();
    println!("PERF stages rows=100 sealed {} MB: sqlite read {:.0} ms", bytes / 1_000_000, ms(t));
    let t = Instant::now();
    let decoded: Vec<Vec<u8>> = raw.iter().map(|s| b64_decode_strict(&s[ENC_PREFIX_V2.len()..]).unwrap()).collect();
    println!("PERF stages base64 decode: {:.0} ms", ms(t));
    drop(decoded);
    let t = Instant::now();
    let plain: Vec<String> = raw.iter().map(|s| dec_str_strict(s).unwrap()).collect();
    println!("PERF stages base64 + open + utf8 (dec_str_strict): {:.0} ms", ms(t));
    let t = Instant::now();
    let parsed: Vec<Prompt> = plain.iter().map(|s| serde_json::from_str(s).unwrap()).collect();
    println!("PERF stages json parse: {:.0} ms", ms(t));
    let t = Instant::now();
    let sum: u64 = parsed.iter().map(row_signature).fold(0, |a, h| a ^ h);
    println!("PERF stages row hash: {:.0} ms (xor {sum})", ms(t));
}

// What a save pays to bring the search index in line after one edit: the old way (every prompt
// hashed again) against the rows-the-write-touched way. Rows come from the bench corpus; the
// index is built once, then one prompt is edited per round.
#[test]
#[ignore = "timing probe, run by hand"]
fn perf_store_index_sync() {
    let n = bench_rows();
    let mut store = Store {
        prompts: bench_corpus(n),
        search_index: Default::default(),
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: false,
        written: Default::default(),
    };
    let t = Instant::now();
    store.sync_search_index();
    println!("PERF rows={n} index build (first sync): {:.0} ms", ms(t));
    let mut conn = row_test_db();
    let delta = db_write_prompts_delta(&mut conn, &store.prompts, &mut store.written.borrow_mut()).unwrap();
    assert_eq!(delta.changed.len(), n);

    let mut full = f64::MAX;
    let mut incremental = f64::MAX;
    let mut write = f64::MAX;
    for round in 0..5 {
        store.prompts[n / 2].text = format!("edited round {round}");
        let t = Instant::now();
        store.sync_search_index();
        full = full.min(ms(t));
        store.prompts[n / 2].text = format!("edited again {round}");
        let t = Instant::now();
        let delta = db_write_prompts_delta(&mut conn, &store.prompts, &mut store.written.borrow_mut()).unwrap();
        write = write.min(ms(t));
        assert_eq!(delta.changed, [store.prompts[n / 2].id.clone()]);
        let t = Instant::now();
        store.sync_search_index_delta(&delta);
        incremental = incremental.min(ms(t));
    }
    println!("PERF rows={n} index sync after one edit, full re-hash of every prompt (best of 5): {full:.2} ms");
    println!("PERF rows={n} index sync after one edit, only the written row (best of 5): {incremental:.2} ms");
    println!("PERF rows={n} write_rows for that edit (best of 5): {write:.1} ms");
    let hits = store.search_index.borrow().search("again", crate::search_index::SearchOptions::from(&store.settings));
    assert_eq!(hits.len(), 1);
}

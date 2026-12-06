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

// ---- 100,000-prompt stages ----
//   cargo test --lib perf_store_100k -- --ignored --nocapture --test-threads=1
// A varied corpus (a 30,000-word vocabulary with a skewed pick, 90 to 150 words per text, one
// prompt in a thousand with a ~400 KB picture) because the repeated 19-word corpus above makes
// the search index and the payload look far smaller than a real library does.
// PS_BENCH_ROWS_100K overrides the row count (the default is one hundred thousand).

fn bench_rows_100k() -> usize {
    std::env::var("PS_BENCH_ROWS_100K").ok().and_then(|v| v.parse().ok()).unwrap_or(100_000)
}

fn bench_word(k: u32) -> String {
    const SYL: [&str; 24] = [
        "ra", "ko", "mi", "ta", "len", "dor", "vi", "sum", "pro", "ex", "ing", "al", "ber", "con", "de", "fo", "gra", "hy",
        "ju", "ka", "ne", "or", "pa", "qui",
    ];
    let mut k = k as usize + 1;
    let mut out = String::new();
    while k > 0 {
        out.push_str(SYL[k % 24]);
        k /= 24;
    }
    out
}

pub(super) fn bench_corpus_varied(n: usize) -> Vec<Prompt> {
    let vocab: Vec<String> = (0..30_000).map(bench_word).collect();
    let images: Vec<String> = (0..4).map(bench_image).collect();
    let mut x: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    (0..n)
        .map(|i| {
            let count = 90 + (next() % 61) as usize;
            let mut text = String::with_capacity(count * 8);
            for w in 0..count {
                // Product of two draws: a few very common words, a long tail of rare ones.
                let k = ((next() % 30_000) * (next() % 30_000) / 30_000) as usize;
                if w > 0 {
                    text.push(if w % 17 == 0 { '\n' } else { ' ' });
                }
                text.push_str(&vocab[k]);
            }
            Prompt {
                id: format!("id{i:06}"),
                name: format!("{} {} {}", vocab[(next() % 3000) as usize], vocab[(next() % 3000) as usize], i),
                text,
                tags: vec![format!("tag{}", i % 60), format!("topic{}", (i / 60) % 25)],
                image: if i % 1000 == 0 { images[(i / 1000) % 4].clone() } else { String::new() },
                ..Default::default()
            }
        })
        .collect()
}

// Working set of this process in MB, read through a hidden PowerShell child.
fn working_set_mb() -> f64 {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!("(Get-Process -Id {}).WorkingSet64", std::process::id())])
        .creation_flags(0x0800_0000)
        .output();
    out.ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok())
        .map_or(0.0, |b| b / 1_048_576.0)
}

fn best_of<T>(runs: usize, mut f: impl FnMut() -> T) -> (f64, T) {
    let mut best = f64::MAX;
    let mut last = None;
    for _ in 0..runs {
        let t = Instant::now();
        let v = std::hint::black_box(f());
        best = best.min(ms(t));
        last = Some(v);
    }
    (best, last.unwrap())
}

#[test]
#[ignore = "timing probe, run by hand"]
fn perf_store_100k() {
    let n = bench_rows_100k();
    let t = Instant::now();
    let mut prompts = bench_corpus_varied(n);
    println!("PERF100K rows={n} corpus built: {:.0} ms", ms(t));
    let text_mb: usize = prompts.iter().map(|p| p.text.len() + p.name.len()).sum::<usize>() / 1_000_000;
    println!("PERF100K text+name {text_mb} MB, working set {:.0} MB", working_set_mb());

    // Seed through the production persistence path, with the row key every migrated database has.
    let mut conn = row_test_db();
    conn.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
    create_key_in_tx(&conn).unwrap();
    assert!(load_row_key(&conn).is_some());
    let mut written = WrittenRows::new();
    let t = Instant::now();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    println!("PERF100K seed: first full write (seal all): {:.0} ms", ms(t));

    // Cold load: unseal + parse + seed the row map (the startup path before the index).
    let t = Instant::now();
    let mut loaded = WrittenRows::new();
    let (rows, _s, _p, failures, _u) = db_load(&conn, &mut loaded);
    println!("PERF100K load: db_load {:.0} ms (rows {}, failures {failures})", ms(t), rows.len());
    assert_eq!(rows.len(), n);
    drop(rows);

    // get_state: slim rows + their JSON, the payload the window parses on every full refresh.
    let (slim_ms, slim) = best_of(3, || slim_prompts(&prompts, None));
    let (json_ms, json) = best_of(3, || serde_json::to_vec(&slim).unwrap());
    println!("PERF100K get_state: slim {slim_ms:.0} ms, json {json_ms:.0} ms, {:.1} MB", json.len() as f64 / 1_048_576.0);
    drop(json);
    let ids: Vec<String> = (0..1).map(|i| prompts[i * 7].id.clone()).collect();
    let (by_ids_ms, _) = best_of(5, || slim_prompts_by_ids(&prompts, &ids, None));
    println!("PERF100K get_prompts_by_ids(1): {by_ids_ms:.1} ms");
    drop(slim);

    // Search index: build, then keystrokes.
    let mut index = crate::search_index::SearchIndex::default();
    let before = working_set_mb();
    let t = Instant::now();
    index.sync(&prompts);
    println!("PERF100K index: first sync {:.0} ms, working set +{:.0} MB", ms(t), working_set_mb() - before);
    let (resync_ms, _) = best_of(3, || index.sync(&prompts));
    println!("PERF100K index: sync, nothing changed: {resync_ms:.1} ms");

    let literal = crate::search_index::SearchOptions { fuzzy: false, tags: true, notes: true, choice_vars: true, skip_file: false };
    let fuzzy = crate::search_index::SearchOptions { fuzzy: true, ..literal };
    let common = bench_word(3);
    let rare = format!("{} {}", bench_word(20_000), bench_word(11_111));
    let typo = format!("{}x {}", bench_word(40), bench_word(150));
    let cases: [(&str, String); 6] = [
        ("one letter", "a".into()),
        ("common word", common.clone()),
        ("two words", format!("{} {}", bench_word(2), bench_word(9))),
        ("rare phrase", rare),
        ("typo words", typo),
        ("tag filter", format!("tag:tag7 {common}")),
    ];
    for (label, query) in &cases {
        for (name, options) in [("literal", literal), ("fuzzy", fuzzy)] {
            let (search_ms, hits) = best_of(5, || index.search(query, options));
            let (hits_json_ms, bytes) = best_of(3, || serde_json::to_vec(&hits).unwrap().len());
            println!(
                "PERF100K search {name} \"{label}\": {search_ms:.1} ms, {} hits, hits json {hits_json_ms:.1} ms {:.2} MB",
                hits.len(),
                bytes as f64 / 1_048_576.0
            );
        }
    }

    // The paged answer a keystroke actually ships: the first hundred hits, the count and the
    // favourites asked about (4,000 ids, like a library where one prompt in 25 is starred).
    let starred: Vec<String> = prompts.iter().step_by(25).map(|p| p.id.clone()).collect();
    let starred: std::collections::HashSet<&str> = starred.iter().map(String::as_str).collect();
    for (label, query) in &cases[..3] {
        for (name, options) in [("literal", literal), ("fuzzy", fuzzy)] {
            let (page_ms, page) = best_of(5, || index.search_page(query, options, 0, Some(100), &starred));
            let (page_json_ms, bytes) = best_of(3, || serde_json::to_vec(&page).unwrap().len());
            println!(
                "PERF100K search page {name} \"{label}\": {page_ms:.1} ms, {} of {} hits + {} wanted, json {page_json_ms:.2} ms {:.2} MB",
                page.hits.len(),
                page.total,
                page.wanted.len(),
                bytes as f64 / 1_048_576.0
            );
        }
    }

    // One save of one edited prompt: what the write path pays besides the file write.
    let (strip_ms, _) = best_of(3, || strip_data_dir_prefix(Path::new("C:\\bench"), false, &prompts).len());
    println!("PERF100K save: strip_data_dir_prefix (non-demo): {strip_ms:.2} ms");
    let mut written = std::mem::take(&mut loaded);
    let t = Instant::now();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    println!("PERF100K save: write, nothing changed: {:.0} ms", ms(t));
    prompts[5].name = "Edited".into();
    let t = Instant::now();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    println!("PERF100K save: write, one row edited: {:.0} ms", ms(t));
    let t = Instant::now();
    index.sync(&prompts);
    println!("PERF100K save: index sync, one row edited: {:.0} ms", ms(t));
    // What a save really runs: only the row the write reported as changed is hashed again.
    prompts[6].name = "Edited too".into();
    let changed = vec![prompts[6].id.clone()];
    let t = Instant::now();
    index.sync_delta(&prompts, &changed, &[]);
    println!("PERF100K save: index delta sync, one row edited: {:.1} ms", ms(t));

    // Export: clone + resolve every prompt, then the JSON text.
    let t = Instant::now();
    let selected: Vec<Prompt> = prompts.clone();
    let clone_ms = ms(t);
    let remembered = HashMap::new();
    let t = Instant::now();
    let resolved: Vec<Prompt> = selected.iter().map(|p| resolved_for_export(p, &remembered)).collect();
    let resolve_ms = ms(t);
    let t = Instant::now();
    let json = serde_json::to_vec(&resolved).unwrap();
    println!(
        "PERF100K export: clone {clone_ms:.0} ms, resolve {resolve_ms:.0} ms, json {:.0} ms ({:.0} MB), working set {:.0} MB",
        ms(t),
        json.len() as f64 / 1_048_576.0,
        working_set_mb()
    );
}

// The folder-as-Markdown sync at 100,000 prompts: the writer pass and the idle poll.
#[test]
#[ignore = "timing probe, run by hand"]
fn perf_store_100k_sync() {
    let n = bench_rows_100k();
    let prompts = bench_corpus_varied(n);
    let settings = Settings::default();
    let dir = sync_tmp_dir("perf100k-sync");
    let t = Instant::now();
    let failed = sync_write_dir_checked(&dir, &prompts, &settings, &|_| true);
    println!("PERF100K sync: first folder write ({n} files): {:.0} ms (failed {failed})", ms(t));
    std::thread::sleep(Duration::from_millis(2500));
    sync_write_dir_checked(&dir, &prompts, &settings, &|_| true);
    let (steady_ms, _) = best_of(3, || sync_write_dir_checked(&dir, &prompts, &settings, &|_| true));
    println!("PERF100K sync: steady folder write, nothing changed: {steady_ms:.0} ms");
    let (snap_ms, rows) = best_of(3, || sync_slim_prompts(&prompts).len());
    println!("PERF100K sync: library snapshot for the writer queue: {snap_ms:.0} ms ({rows} rows)");
    let (first, ..) = sync_scan_folder(&dir).unwrap();
    println!("PERF100K sync: first scan reads {} files", first.len());
    let (to_read, files, _) = sync_scan_folder(&dir).unwrap();
    for r in &to_read {
        sync_seen_lock().insert(r.key.clone(), SyncSeen { stamp: r.stamp, handled: true, hash: 0 });
    }
    let (scan_ms, scanned) = best_of(3, || sync_scan_folder(&dir).unwrap().0.len());
    println!("PERF100K sync: idle poll scan of {files} files: {scan_ms:.0} ms ({scanned} to read)");
    let _ = fs::remove_dir_all(&dir);
}

// The export without the store lock (import_export_export.rs): the lock covers only the row
// copy; resolving and encoding stream to the file in chunks. The reference below is the old
// path, everything built under the lock and as one string.
fn export_test_store(prompts: Vec<Prompt>, remembered: Option<&str>, var_defaults_flag: Option<bool>) -> Store {
    let mut settings = Settings::default();
    if let Some(json) = remembered {
        settings.state.insert("varDefaults".into(), serde_json::Value::String(json.into()));
    }
    if let Some(flag) = var_defaults_flag {
        settings.ui_flags.insert("varDefaults".into(), flag);
    }
    Store { prompts, trash: Vec::new(), settings, prompts_locked: false, search_index: Default::default(), written: Default::default() }
}

fn export_reference(store: &Store, kind: ExportKind, ids: Option<&[String]>, keep_secrets: bool, dir: &Path, demo: bool) -> Vec<u8> {
    let selected: Vec<Prompt> = match ids {
        Some(list) if !list.is_empty() => {
            let set: std::collections::HashSet<&str> = list.iter().map(|s| s.as_str()).collect();
            store.prompts.iter().filter(|p| set.contains(p.id.as_str())).cloned().collect()
        }
        _ => store.prompts.clone(),
    };
    let selected = filter_export_secrets(selected, keep_secrets);
    let remembered = if store.settings.ui_flags.get("varDefaults") != Some(&false) {
        parse_ui_text_map(&store.settings, "varDefaults")
    } else {
        HashMap::new()
    };
    let resolved: Vec<Prompt> = selected.iter().map(|p| resolved_for_export(p, &remembered)).collect();
    let resolved = strip_data_dir_prefix(dir, demo, &resolved).into_owned();
    match kind {
        ExportKind::Csv => to_csv(&resolved),
        ExportKind::Txt => to_txt(&resolved),
        ExportKind::Json => to_json(&resolved),
    }
    .into_bytes()
}

fn export_streamed(store: &Store, kind: ExportKind, ids: Option<&[String]>, keep_secrets: bool, dir: &Path, demo: bool, chunk: usize) -> Vec<u8> {
    let snapshot = export_snapshot(store, ids, keep_secrets);
    let mut out = Vec::new();
    write_export_chunked(&mut out, kind, snapshot, dir, demo, chunk).unwrap();
    out
}

fn export_mixed_corpus(n: usize, dir: &Path) -> Vec<Prompt> {
    let mut rows = bench_corpus_varied(n);
    for (i, p) in rows.iter_mut().enumerate() {
        match i % 7 {
            0 => p.text = format!("Hello {{?name}}, {{?tone|formal,casual,witty}} {}", p.text),
            1 => {
                p.variants = vec![format!("Second {{?name}} {i}"), "plain \"quoted\", entry\nwith a line".into()];
                p.notes = format!("note {i}\nline two");
            }
            2 => p.secret = true,
            3 => p.file_path = dir.join(format!("att{i}.pdf")).to_string_lossy().to_string(),
            4 => {
                p.image = format!("data:image/png;base64,QUJD{i}");
                p.show_image = true;
                p.copy_image = i % 2 == 0;
                p.caption = format!("caption {i}");
                p.caption_size = 18;
            }
            5 => {
                p.color = "#ef4444".into();
                p.font = "mono".into();
                p.font_size = 24;
                p.pdf_page = 3;
                p.rotate_mode = "random".into();
                p.favorite = true;
            }
            _ => {}
        }
    }
    rows
}

#[test]
fn export_streamed_bytes_equal_the_old_path_for_every_format_and_chunk_size() {
    let dir = PathBuf::from("C:\\bench-demo-dir");
    let rows = export_mixed_corpus(60, &dir);
    let ids: Vec<String> = rows.iter().step_by(3).map(|p| p.id.clone()).chain(["id-missing".to_string()]).collect();
    for (remembered, flag) in [(None, None), (Some("{\"name\":\"Ann\",\"tone\":\"witty\"}"), None), (Some("{\"name\":\"Ann\"}"), Some(false))] {
        let store = export_test_store(rows.clone(), remembered, flag);
        for kind in [ExportKind::Csv, ExportKind::Txt, ExportKind::Json] {
            for keep_secrets in [false, true] {
                for selection in [None, Some(&ids[..]), Some(&[][..])] {
                    for demo in [false, true] {
                        let want = export_reference(&store, kind, selection, keep_secrets, &dir, demo);
                        for chunk in [1, 2, 7, 59, 60, 61, EXPORT_CHUNK] {
                            let got = export_streamed(&store, kind, selection, keep_secrets, &dir, demo, chunk);
                            assert!(
                                got == want,
                                "{kind:?} secrets={keep_secrets} ids={} demo={demo} chunk={chunk}: {} bytes, want {}",
                                selection.map_or(0, <[String]>::len),
                                got.len(),
                                want.len()
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn export_streamed_empty_selection_matches_the_old_path() {
    let dir = PathBuf::from("C:\\bench-demo-dir");
    let store = export_test_store(Vec::new(), None, None);
    for kind in [ExportKind::Csv, ExportKind::Txt, ExportKind::Json] {
        let want = export_reference(&store, kind, None, true, &dir, false);
        assert_eq!(export_streamed(&store, kind, None, true, &dir, false, 4), want, "{kind:?}");
    }
    assert_eq!(export_streamed(&store, ExportKind::Json, None, true, &dir, false, 4), b"[]");
    // Nothing selected after the secret filter reads the same as an empty library.
    let only_secret = Prompt { id: "s1".into(), secret: true, name: "S".into(), ..Default::default() };
    let store = export_test_store(vec![only_secret], None, None);
    assert_eq!(export_streamed(&store, ExportKind::Json, None, false, &dir, false, 4), b"[]");
}

#[test]
fn export_snapshot_keeps_the_library_order_and_never_the_live_rows() {
    let dir = PathBuf::from("C:\\x");
    let store = export_test_store(export_mixed_corpus(20, &dir), None, None);
    let ids = vec!["id000007".to_string(), "id000003".to_string()];
    let snap = export_snapshot(&store, Some(&ids), true);
    let got: Vec<&str> = snap.rows.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(got, ["id000003", "id000007"], "library order, not the order of the id list");
    assert!(export_snapshot(&store, None, false).rows.iter().all(|p| !p.secret));
    assert_eq!(export_snapshot(&store, None, true).rows.len(), 20);
}

#[test]
fn export_file_is_replaced_atomically_and_an_error_keeps_the_old_file() {
    let dir = sync_tmp_dir("export-stream");
    let path = dir.join("out.json");
    fs::write(&path, b"old").unwrap();
    let n = write_file_streamed(&path, |w| {
        use std::io::Write;
        w.write_all(b"new content")?;
        Ok(11usize)
    })
    .unwrap();
    assert_eq!(n, 11);
    assert_eq!(fs::read(&path).unwrap(), b"new content");
    let failed: std::io::Result<()> = write_file_streamed(&path, |w| {
        use std::io::Write;
        w.write_all(b"half")?;
        Err(std::io::Error::other("disk full"))
    });
    assert!(failed.is_err());
    assert_eq!(fs::read(&path).unwrap(), b"new content", "a failed export leaves the old file");
    let names: Vec<String> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    assert_eq!(names, ["out.json"], "no temp file stays behind");
    let _ = fs::remove_dir_all(&dir);
}

// Export at 100,000 prompts. The old path is the whole pipeline under the lock; the new one holds
// the lock for the snapshot only. Run each in its own process to read its peak memory:
//   cargo test --release --lib perf_export_old_path -- --ignored --nocapture
//   cargo test --release --lib perf_export_new_path -- --ignored --nocapture
fn peak_working_set_mb() -> f64 {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!("(Get-Process -Id {}).PeakWorkingSet64", std::process::id())])
        .creation_flags(0x0800_0000)
        .output();
    out.ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok())
        .map_or(0.0, |b| b / 1_048_576.0)
}

#[test]
#[ignore = "timing probe, run by hand"]
fn perf_export_old_path() {
    let dir = PathBuf::from("C:\\bench");
    let store = export_test_store(bench_corpus_varied(bench_rows_100k()), None, None);
    println!("PERF100K export old: corpus built, working set {:.0} MB, peak {:.0} MB", working_set_mb(), peak_working_set_mb());
    let t = Instant::now();
    let bytes = export_reference(&store, ExportKind::Json, None, true, &dir, false);
    println!(
        "PERF100K export old: lock held for the whole build {:.0} ms ({:.0} MB json), peak {:.0} MB",
        ms(t),
        bytes.len() as f64 / 1_048_576.0,
        peak_working_set_mb()
    );
}

#[test]
#[ignore = "timing probe, run by hand"]
fn perf_export_new_path() {
    let dir = PathBuf::from("C:\\bench");
    let store = export_test_store(bench_corpus_varied(bench_rows_100k()), None, None);
    println!("PERF100K export new: corpus built, working set {:.0} MB, peak {:.0} MB", working_set_mb(), peak_working_set_mb());
    let (lock_ms, snapshot) = best_of(3, || export_snapshot(&store, None, true));
    println!("PERF100K export new: lock held for the row copy {lock_ms:.1} ms (best of 3), {} rows", snapshot.rows.len());
    let out = dir_for_bench_file();
    let t = Instant::now();
    let rows = write_file_streamed(&out, |w| write_export(w, ExportKind::Json, snapshot, &dir, false)).unwrap();
    let size = fs::metadata(&out).map_or(0, |m| m.len());
    println!(
        "PERF100K export new: resolve + stream to file {:.0} ms ({rows} rows, {:.0} MB json), peak {:.0} MB",
        ms(t),
        size as f64 / 1_048_576.0,
        peak_working_set_mb()
    );
    let reference = export_reference(&store, ExportKind::Json, None, true, &dir, false);
    assert!(fs::read(&out).unwrap() == reference, "the streamed file differs from the old path at 100,000 rows");
    let _ = fs::remove_file(&out);
}

fn dir_for_bench_file() -> PathBuf {
    std::env::temp_dir().join(format!("ps-export-bench-{}.json", gen_id()))
}

// Where one save of one edited prompt spends its time at 100,000 rows: the whole write against the
// pieces it is made of (the id/position read, the id set, every row's signature serially and on all
// cores, the per-row map keys). Run: cargo test --lib --release perf_store_save_stages -- --ignored --nocapture --exact tests::perf_store_bench::perf_store_save_stages
#[test]
#[ignore = "timing probe, run by hand"]
fn perf_store_save_stages() {
    let n = bench_rows_100k();
    let mut prompts = bench_corpus_varied(n);
    let mut conn = row_test_db();
    conn.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
    create_key_in_tx(&conn).unwrap();
    assert!(load_row_key(&conn).is_some());
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();

    let (present_ms, present) = best_of(5, || {
        let mut m: HashMap<String, i64> = HashMap::new();
        let mut stmt = conn.prepare("SELECT id, ord FROM prompts").unwrap();
        let mut q = stmt.query([]).unwrap();
        while let Some(r) = q.next().unwrap() {
            m.insert(r.get(0).unwrap(), r.get(1).unwrap());
        }
        m.len()
    });
    println!("PERF100K save stage: SELECT id, ord into a map: {present_ms:.1} ms ({present} rows)");
    let (count_ms, count) = best_of(5, || conn.query_row("SELECT count(*) FROM prompts", [], |r| r.get::<_, i64>(0)).unwrap());
    println!("PERF100K save stage: SELECT count(*): {count_ms:.1} ms ({count})");
    let (keep_ms, _) = best_of(5, || {
        let mut keep: std::collections::HashSet<&str> = std::collections::HashSet::with_capacity(prompts.len());
        for p in &prompts {
            keep.insert(p.id.as_str());
        }
        keep.len()
    });
    println!("PERF100K save stage: id set: {keep_ms:.1} ms");
    let (sig_ms, sigs) = best_of(5, || prompts.iter().map(row_signature).fold(0u64, |a, h| a ^ h));
    println!("PERF100K save stage: row_signature, serial: {sig_ms:.1} ms (xor {sigs})");
    let (par_ms, parsigs) = best_of(5, || crate::parallel::par_map(&prompts, row_signature).into_iter().fold(0u64, |a, h| a ^ h));
    println!("PERF100K save stage: row_signature, all cores: {par_ms:.1} ms (xor {parsigs})");
    assert_eq!(sigs, parsigs);
    let (key_ms, _) = best_of(5, || {
        let mut m: HashMap<String, u64> = HashMap::with_capacity(prompts.len());
        for p in &prompts {
            m.insert(format!("prompts\u{1}{}", p.id), 1);
        }
        m.len()
    });
    println!("PERF100K save stage: key string + map insert per row: {key_ms:.1} ms");

    // The same read, borrowed: from the table itself, and from the (ord, id) index a write creates.
    for (label, source) in [("table", "prompts NOT INDEXED"), ("index", "prompts")] {
        let (read_ms, read) = best_of(5, || {
            let mut stmt = conn.prepare(&format!("SELECT id, ord FROM {source}")).unwrap();
            let mut q = stmt.query([]).unwrap();
            let mut sum = 0i64;
            let mut bytes = 0usize;
            while let Some(r) = q.next().unwrap() {
                bytes += r.get_ref(0).unwrap().as_str().unwrap().len();
                sum += r.get::<_, i64>(1).unwrap();
            }
            (sum, bytes)
        });
        println!("PERF100K save stage: SELECT id, ord borrowed, from the {label}: {read_ms:.1} ms ({read:?})");
    }
    let (nochange_ms, _) = best_of(5, || db_write_prompts(&mut conn, &prompts, &mut written).unwrap());
    println!("PERF100K save stage: whole write, nothing changed: {nochange_ms:.1} ms");
    let mut round = 0;
    let (edit_ms, _) = best_of(5, || {
        round += 1;
        prompts[5].name = format!("Edited {round}");
        db_write_prompts_delta(&mut conn, &prompts, &mut written).unwrap()
    });
    println!("PERF100K save stage: whole write, one row edited: {edit_ms:.1} ms");
    let (move_ms, _) = best_of(3, || {
        prompts.swap(10, 20);
        db_write_prompts(&mut conn, &prompts, &mut written).unwrap()
    });
    println!("PERF100K save stage: whole write, two rows moved: {move_ms:.1} ms");
}

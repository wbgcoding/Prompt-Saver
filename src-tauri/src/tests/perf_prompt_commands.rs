// Per-phase timing of the four prompt commands (update, add, delete, restore) at 100,000 rows.
// The commands themselves need an app handle, so each is replayed here from the same pieces, in
// the same order, against a real data.db in a temp folder: a connection is opened per write, the
// way every save opens one, and the rows are sealed with the row key. Not part of the ordinary run:
//   cargo test --lib --release perf_prompt_commands_100k -- --ignored --nocapture --test-threads=1 --exact tests::perf_prompt_commands::perf_prompt_commands_100k
// PS_BENCH_ROWS_100K overrides the row count.
use super::perf_store_bench::bench_corpus_varied;
use super::*;
use std::cell::RefCell;

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

// Leaf phases of one command, in the order they ran, plus the wall time of the whole.
struct Rec {
    phases: RefCell<Vec<(String, f64)>>,
    start: Instant,
    paused: std::cell::Cell<f64>,
}

impl Rec {
    fn new() -> Self {
        Rec { phases: RefCell::new(Vec::new()), start: Instant::now(), paused: std::cell::Cell::new(0.0) }
    }

    fn t<T>(&self, label: &str, f: impl FnOnce() -> T) -> T {
        let s = Instant::now();
        let v = f();
        self.phases.borrow_mut().push((label.to_string(), ms(s)));
        v
    }

    // A wait that is not part of the command (the app's commands are seconds apart).
    fn pause(&self, millis: u64) {
        let s = Instant::now();
        std::thread::sleep(Duration::from_millis(millis));
        self.paused.set(self.paused.get() + ms(s));
    }

    fn report(&self, command: &str) -> f64 {
        let wall = ms(self.start) - self.paused.get();
        let phases = self.phases.borrow();
        let sum: f64 = phases.iter().map(|(_, v)| v).sum();
        println!("PERF574 {command}: wall {wall:.1} ms (phases {sum:.1} ms, rest {:.1} ms)", wall - sum);
        for (label, v) in phases.iter() {
            println!("PERF574   {v:8.2} ms  {label}");
        }
        wall
    }
}

fn bench_store(n: usize) -> (PathBuf, Store) {
    let dir = std::env::temp_dir().join(format!("ps-574-{}", gen_id()));
    fs::create_dir_all(&dir).unwrap();
    let mut prompts = bench_corpus_varied(n);
    for (i, p) in prompts.iter_mut().enumerate() {
        if i % 10 == 0 {
            p.file_path = format!("C:\\bench\\files\\f{i}.png");
        }
        if i % 500 == 7 {
            p.hotkey = format!("Ctrl+Alt+{}", ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"][(i / 500) % 12]);
        }
        if i % 25 == 0 {
            p.favorite = true;
        }
    }
    let mut conn = db_conn_at(&dir).unwrap();
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let mut settings = Settings::default();
    settings.migrate();
    db_write_settings(&conn, &settings).unwrap();
    let store = Store {
        prompts,
        trash: Vec::new(),
        settings,
        prompts_locked: false,
        search_index: Default::default(),
        written: RefCell::new(written),
    };
    store.sync_search_index();
    (dir, store)
}

// What allow_store_files does on every save, minus the window scope call: every attachment path
// of the prompts and the trash is looked up again.
fn bench_allow_store_files(store: &Store, allowed: &RefCell<std::collections::HashSet<String>>) -> usize {
    let refused = |raw: &str| {
        if crate::asset_scope::path_untrusted(&store.settings, raw) {
            return true;
        }
        allowed.borrow().contains(&crate::asset_scope::stored_key(raw))
    };
    let mut n = 0;
    for raw in crate::asset_scope::asset_paths_of(store.prompts.iter().chain(store.trash.iter()), &refused)
        .into_iter()
    {
        allowed.borrow_mut().insert(crate::asset_scope::stored_key(raw));
        n += 1;
    }
    n
}


// The prompt/trash half of a save as save_prompt_change runs it: the rows of the one change are
// written, the search index and the attachment scope look at that one prompt only.
fn bench_narrow(rec: &Rec, dir: &Path, store: &Store, allowed: &RefCell<std::collections::HashSet<String>>, change: RowChange, with_settings: bool, version_of: Option<&Prompt>) -> bool {
    let mut conn = rec.t("rows: open the connection", || db_conn_at(dir).unwrap());
    let row = change.row(store).expect("the changed prompt is in the store");
    let delta = rec.t(if with_settings { "rows + settings: one write + commit" } else { "rows: narrow write + commit" }, || {
        let mut written = store.written.borrow_mut();
        let alongside = |c: &Connection| {
            if let RowChange::Trashed(id) = change {
                discard_editor_draft_of(c, id);
            }
            if let Some(o) = version_of {
                db_add_version(c, &o.id, now_secs(), &o.name, &o.text, &o.variants, 50).unwrap();
            }
            if with_settings { db_write_settings(c, &store.settings) } else { Ok(()) }
        };
        db_write_row_change_with(&mut conn, change, row, store.prompts.len(), store.trash.len(), &mut written, &alongside).unwrap()
    });
    assert!(delta.is_some(), "the narrow write must fit the bench store");
    rec.t("rows: search index (one prompt)", || store.sync_search_index_change(change));
    rec.t("rows: allow files (one prompt)", || {
        if matches!(change, RowChange::Trashed(_)) {
            return 0;
        }
        let refused = |raw: &str| {
            crate::asset_scope::path_untrusted(&store.settings, raw) || allowed.borrow().contains(&crate::asset_scope::stored_key(raw))
        };
        let mut n = 0;
        for raw in crate::asset_scope::asset_paths_of(std::iter::once(row), &refused) {
            allowed.borrow_mut().insert(crate::asset_scope::stored_key(raw));
            n += 1;
        }
        n
    });
    rec.t("rows: hand the connection to the background close", || close_in_background(conn));
    // Commands in the app are seconds apart: let the close finish before the next one is timed.
    rec.pause(250);
    true
}

// The pure part of one rearm_hotkeys pass: what it reads from the store before it registers.
fn bench_rearm_plan(store: &Store) -> usize {
    let refused: Vec<(String, String)> = store
        .prompts
        .iter()
        .filter(|p| !p.hotkey.trim().is_empty() && parse_accel(&p.hotkey).is_none())
        .map(|p| (p.id.clone(), p.hotkey.clone()))
        .collect();
    let seen: HashMap<String, String> = store.prompts.iter().map(|p| (p.id.clone(), p.hotkey.clone())).collect();
    let plan = hotkey_plan(&store.settings.hotkey, None, None, None, &store.prompts, true);
    refused.len() + seen.len() + plan.len()
}

// The store-reading part of one sync_float_windows pass.
fn bench_float_plan(store: &Store) -> usize {
    let ids: Vec<String> = store.prompts.iter().map(|p| p.id.clone()).collect();
    let (want_pills, want_folders) = float_window_plan(&store.settings, &ids);
    let pills: Vec<&Prompt> = store.prompts.iter().filter(|p| want_pills.contains(&p.id)).collect();
    pills.len() + want_folders.len()
}

fn bench_edit(p: &mut Prompt, round: usize) {
    p.name = format!("Edited {round}");
    p.text.push_str(" edit");
}

fn bench_update(dir: &Path, store: &mut Store, allowed: &RefCell<std::collections::HashSet<String>>, id: &str, round: usize) -> f64 {
    let rec = Rec::new();
    let tags = rec.t("tags: canonical_tags_for + sanitize_tags", || {
        let wanted = vec!["bench".to_string(), format!("t{round}")];
        let known = canonical_tags_for(&store.prompts, &wanted);
        sanitize_tags(wanted, &known).unwrap()
    });
    rec.t("hotkey: others list + sanitize_hotkey", || {
        let raw = "";
        let others: Vec<&Prompt> = if raw.is_empty() { Vec::new() } else { store.prompts.iter().filter(|p| p.id != id).collect() };
        sanitize_hotkey(raw, "", "", "", "", &others).unwrap()
    });
    let original = rec.t("find + clone the prompt", || {
        let p = store.prompts.iter_mut().find(|p| p.id == id).unwrap();
        let original = p.clone();
        bench_edit(p, round);
        p.tags = tags;
        original
    });
    bench_narrow(&rec, dir, store, allowed, RowChange::Edited(id), false, Some(&original));
    rec.t("find again + slim + emit payload", || {
        let p = store.prompts.iter().find(|p| p.id == id).cloned().unwrap();
        slim_prompts(std::slice::from_ref(&p), None).remove(0)
    });
    rec.report("update_prompt")
}

fn bench_add(dir: &Path, store: &mut Store, allowed: &RefCell<std::collections::HashSet<String>>, round: usize) -> f64 {
    let rec = Rec::new();
    let known = rec.t("tags: canonical_tags_for + sanitize_tags", || {
        let wanted = vec!["bench".to_string()];
        let known = canonical_tags_for(&store.prompts, &wanted);
        sanitize_tags(wanted, &known).unwrap()
    });
    rec.t("hotkey: others list + sanitize_hotkey", || {
        let raw = "";
        let others: Vec<&Prompt> = if raw.is_empty() { Vec::new() } else { store.prompts.iter().collect() };
        sanitize_hotkey(raw, "", "", "", "", &others).unwrap()
    });
    let prompt = Prompt { id: gen_id(), name: format!("Added {round}"), text: "added text".into(), tags: known, ..Default::default() };
    let before = store.settings.clone();
    rec.t("add_placed_prompt_core total (cell, clone, save below)", || {
        add_placed_prompt_core(store, &prompt, |st, _original| {
            bench_narrow(&rec, dir, st, allowed, RowChange::Added(&prompt.id), true, None)
        })
        .unwrap()
    });
    drop(before);
    rec.report("add_prompt")
}

fn bench_delete(dir: &Path, store: &mut Store, allowed: &RefCell<std::collections::HashSet<String>>, id: &str) -> f64 {
    let rec = Rec::new();
    let effects = rec.t("delete effects (hotkey, pill)", || DeleteEffects::of(store, id));
    rec.t("delete_prompt_core total (move, folders, save below)", || {
        delete_prompt_core(store, id, now_secs(), |st, _original| {
            bench_narrow(&rec, dir, st, allowed, RowChange::Trashed(id), true, None)
        })
        .unwrap()
    });
    if effects.hotkey {
        rec.t("rearm_hotkeys: store reads", || bench_rearm_plan(store));
    }
    if effects.pill {
        rec.t("sync_float_windows: store reads", || bench_float_plan(store));
    }
    rec.report("delete_prompt")
}

fn bench_restore(dir: &Path, store: &mut Store, allowed: &RefCell<std::collections::HashSet<String>>, id: &str) -> f64 {
    let rec = Rec::new();
    rec.t("restore_trashed_core total (seat, save below)", || {
        restore_trashed_core(store, id, |st| {
            let back = st.prompts.last().unwrap().id.clone();
            bench_narrow(&rec, dir, st, allowed, RowChange::Restored { from: id, id: &back }, true, None)
        })
        .unwrap()
    });
    let restored = rec.t("restored prompt: slim + webview_settings", || {
        let back = store.prompts.last().cloned().unwrap();
        let slim = slim_prompts(std::slice::from_ref(&back), None).remove(0);
        RestoredPrompt { prompt: slim, settings: webview_settings(&store.settings) }
    });
    let json = rec.t("restored prompt: serialise to JSON", || serde_json::to_vec(&restored).unwrap());
    if !restored.prompt.hotkey.is_empty() {
        rec.t("rearm_hotkeys: store reads", || bench_rearm_plan(store));
    }
    let wall = rec.report("restore_prompt");
    println!("PERF574   restore payload {:.1} KB", json.len() as f64 / 1024.0);
    wall
}

// Control run: the in-memory half of add, delete and restore with a save that does nothing, so
// what the lists and the settings cost on their own is told apart from what the writes cost.
// Everything is put back afterwards.
fn control_cores(store: &mut Store, id: &str) {
    let before = store.settings.clone();
    for pass in 1..=2 {
        let tmp = Prompt { id: gen_id(), name: "control".into(), ..Default::default() };
        let t = Instant::now();
        add_placed_prompt_core(store, &tmp, |_, _| true).unwrap();
        println!("PERF574 control {pass}: add core {:.2} ms (prompts cap {} len {})", ms(t), store.prompts.capacity(), store.prompts.len());
        store.prompts.pop();
        store.settings = before.clone();
    }
    let pos = store.prompts.iter().position(|p| p.id == id).unwrap();
    let t = Instant::now();
    delete_prompt_core(store, id, now_secs(), |_, _| true).unwrap();
    println!("PERF574 control: delete core {:.2} ms (sizeof Prompt {})", ms(t), std::mem::size_of::<Prompt>());
    let t = Instant::now();
    restore_trashed_core(store, id, |_| true).unwrap();
    println!("PERF574 control: restore core {:.2} ms", ms(t));
    let mut back = store.prompts.pop().unwrap();
    back.trashed_at = 0;
    store.prompts.insert(pos, back);
    store.settings = before;
    let t = Instant::now();
    let hit = store.prompts.iter().any(|q| q.id == id);
    println!("PERF574 control: one id scan over all prompts {:.2} ms ({hit})", ms(t));
}

#[test]
#[ignore = "timing probe, run by hand"]
fn perf_prompt_commands_100k() {
    let n = std::env::var("PS_BENCH_ROWS_100K").ok().and_then(|v| v.parse().ok()).unwrap_or(100_000);
    let (dir, mut store) = bench_store(n);
    let allowed = RefCell::new(std::collections::HashSet::new());
    bench_allow_store_files(&store, &allowed);
    let ctl_id = store.prompts[n / 3].id.clone();
    control_cores(&mut store, &ctl_id);
    println!("PERF574 rows={n} store ready, trash {}", store.trash.len());
    // The ones a user does: the edit of a prompt, a new one, a delete near the top and in the
    // middle of the list (the position decides how many rows keep their place), and the undo.
    let mut results: Vec<(&str, f64)> = Vec::new();
    let mid = store.prompts[n / 2].id.clone();
    let near_top = store.prompts[10].id.clone();
    for round in 1..=3 {
        results.push(("update_prompt", bench_update(&dir, &mut store, &allowed, &mid, round)));
        results.push(("add_prompt", bench_add(&dir, &mut store, &allowed, round)));
    }
    results.push(("delete_prompt (middle)", bench_delete(&dir, &mut store, &allowed, &mid)));
    results.push(("restore_prompt (middle)", bench_restore(&dir, &mut store, &allowed, &mid)));
    results.push(("delete_prompt (near top)", bench_delete(&dir, &mut store, &allowed, &near_top)));
    results.push(("restore_prompt (near top)", bench_restore(&dir, &mut store, &allowed, &near_top)));

    // A drag in the library: the prompt list as it stands after the commands above (rows removed
    // and put back leave gaps), one prompt moved a few places and one moved far. The write is the
    // rows' save alone, on a fresh connection as every save has.
    for (label, from, to) in [("drag 10 places", 50_000usize, 50_010usize), ("drag 30,000 places", 20_000, 50_000)] {
        let row = store.prompts.remove(from);
        store.prompts.insert(to, row);
        let mut conn = db_conn_at(&dir).unwrap();
        let ords = |conn: &Connection| -> Vec<(String, i64)> {
            conn.prepare("SELECT id, ord FROM prompts ORDER BY ord, id")
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .flatten()
                .collect()
        };
        let before: std::collections::HashMap<String, i64> = ords(&conn).into_iter().collect();
        let t = Instant::now();
        let delta = db_write_prompts_delta(&mut conn, &store.prompts, &mut store.written.borrow_mut()).unwrap();
        let took = ms(t);
        let stored = ords(&conn);
        assert!(stored.iter().map(|r| r.0.as_str()).eq(store.prompts.iter().map(|p| p.id.as_str())), "stored order follows the list");
        let renumbered = stored.iter().filter(|r| before.get(&r.0) != Some(&r.1)).count();
        println!("PERF574 {label}: write {took:.1} ms, {renumbered} rows renumbered, {} rows with new bytes", delta.changed.len());
        results.push((label, took));
        close_in_background(conn);
        wait_for_closes(CLOSE_WAIT);
    }

    // Work that runs after the command on another thread but holds the store lock meanwhile.
    let t = Instant::now();
    let cfg = tray_cfg(&store.settings);
    let plan = tray_plan(&store.prompts, &store.settings.last_used, &cfg);
    println!("PERF574 background: tray_plan {:.1} ms ({} sections)", ms(t), plan.len());
    let t = Instant::now();
    store.normalize_folders();
    println!("PERF574 probe: normalize_folders {:.1} ms", ms(t));
    let t = Instant::now();
    let copy = store.settings.clone();
    println!("PERF574 probe: settings clone {:.2} ms", ms(t));
    drop(copy);

    println!("PERF574 summary (budget 30 ms):");
    for (label, v) in &results {
        println!("PERF574   {v:8.1} ms  {label}");
    }
    let _ = fs::remove_dir_all(&dir);
}

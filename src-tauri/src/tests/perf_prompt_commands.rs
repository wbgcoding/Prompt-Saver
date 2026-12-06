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
}

impl Rec {
    fn new() -> Self {
        Rec { phases: RefCell::new(Vec::new()), start: Instant::now() }
    }

    fn t<T>(&self, label: &str, f: impl FnOnce() -> T) -> T {
        let s = Instant::now();
        let v = f();
        self.phases.borrow_mut().push((label.to_string(), ms(s)));
        v
    }

    fn report(&self, command: &str) -> f64 {
        let wall = ms(self.start);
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
    for raw in crate::asset_scope::prompt_asset_paths(&store.prompts, &refused)
        .into_iter()
        .chain(crate::asset_scope::prompt_asset_paths(&store.trash, &refused))
    {
        allowed.borrow_mut().insert(crate::asset_scope::stored_key(raw));
        n += 1;
    }
    n
}

// The prompt/trash half of a save, as save_prompts / save_prompts_and_trash run it.
fn bench_rows(rec: &Rec, dir: &Path, store: &Store, allowed: &RefCell<std::collections::HashSet<String>>, with_trash: bool) -> bool {
    let mut conn = rec.t("rows: open the connection", || db_conn_at(dir).unwrap());
    let delta = rec.t("rows: diff + write + commit", || {
        let mut written = store.written.borrow_mut();
        if with_trash {
            db_write_prompts_and_trash_delta(&mut conn, &store.prompts, &store.trash, &mut written).unwrap()
        } else {
            db_write_prompts_delta(&mut conn, &store.prompts, &mut written).unwrap()
        }
    });
    rec.t("rows: search index delta", || store.sync_search_index_delta(&delta));
    rec.t("rows: allow_store_files (every prompt + trash)", || bench_allow_store_files(store, allowed));
    true
}

// The settings row written with a prompt change (save_settings_paired).
fn bench_settings(rec: &Rec, dir: &Path, settings: &Settings) {
    let conn = rec.t("settings: open the connection", || db_conn_at(dir).unwrap());
    rec.t("settings: serialise + seal + write", || db_write_settings(&conn, settings).unwrap());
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
    let tags = rec.t("tags: canonical_tags + sanitize_tags", || {
        let known = canonical_tags(&store.prompts);
        sanitize_tags(vec!["bench".into(), format!("t{round}")], &known).unwrap()
    });
    rec.t("hotkey: others list + sanitize_hotkey", || {
        let others: Vec<&Prompt> = store.prompts.iter().filter(|p| p.id != id).collect();
        sanitize_hotkey("", "", "", "", "", &others).unwrap()
    });
    let original = rec.t("find + clone the prompt", || {
        let p = store.prompts.iter_mut().find(|p| p.id == id).unwrap();
        let original = p.clone();
        bench_edit(p, round);
        p.tags = tags;
        original
    });
    bench_rows(&rec, dir, store, allowed, false);
    rec.t("version snapshot (open + insert + trim)", || {
        let conn = db_conn_at(dir).unwrap();
        db_add_version(&conn, id, now_secs(), &original.name, &original.text, &original.variants, 50).unwrap();
    });
    rec.t("find again + slim + emit payload", || {
        let p = store.prompts.iter().find(|p| p.id == id).cloned().unwrap();
        slim_prompts(std::slice::from_ref(&p), None).remove(0)
    });
    rec.report("update_prompt")
}

fn bench_add(dir: &Path, store: &mut Store, allowed: &RefCell<std::collections::HashSet<String>>, round: usize) -> f64 {
    let rec = Rec::new();
    let known = rec.t("tags: canonical_tags + sanitize_tags", || {
        let known = canonical_tags(&store.prompts);
        sanitize_tags(vec!["bench".into()], &known).unwrap()
    });
    rec.t("hotkey: others list + sanitize_hotkey", || {
        let others: Vec<&Prompt> = store.prompts.iter().collect();
        sanitize_hotkey("", "", "", "", "", &others).unwrap()
    });
    let prompt = Prompt { id: gen_id(), name: format!("Added {round}"), text: "added text".into(), tags: known, ..Default::default() };
    let before = store.settings.clone();
    rec.t("add_placed_prompt_core total (cell, clone, save below)", || {
        add_placed_prompt_core(store, &prompt, |st, _original| {
            bench_settings(&rec, dir, &st.settings);
            bench_rows(&rec, dir, st, allowed, false)
        })
        .unwrap()
    });
    drop(before);
    rec.report("add_prompt")
}

fn bench_delete(dir: &Path, store: &mut Store, allowed: &RefCell<std::collections::HashSet<String>>, id: &str) -> f64 {
    let rec = Rec::new();
    rec.t("delete_prompt_core total (move, folders, save below)", || {
        delete_prompt_core(store, id, now_secs(), |st, _original| {
            bench_settings(&rec, dir, &st.settings);
            bench_rows(&rec, dir, st, allowed, true)
        })
        .unwrap()
    });
    rec.t("rearm_hotkeys: store reads", || bench_rearm_plan(store));
    rec.t("sync_float_windows: store reads", || bench_float_plan(store));
    rec.t("discard_editor_draft_if (open + select)", || {
        let conn = db_conn_at(dir).unwrap();
        discard_editor_draft_if(&conn, |t| t == id);
    });
    rec.report("delete_prompt")
}

fn bench_restore(dir: &Path, store: &mut Store, allowed: &RefCell<std::collections::HashSet<String>>, id: &str) -> f64 {
    let rec = Rec::new();
    let original_settings = rec.t("settings clone", || store.settings.clone());
    rec.t("restore_trashed_core total (seat, save below)", || {
        restore_trashed_core(store, id, |st| {
            bench_settings(&rec, dir, &st.settings);
            bench_rows(&rec, dir, st, allowed, true)
        })
        .unwrap()
    });
    drop(original_settings);
    let state = rec.t("AppState: slim_prompts + webview_settings", || AppState { prompts: slim_prompts(&store.prompts, None), settings: webview_settings(&store.settings) });
    let json = rec.t("AppState: serialise to JSON", || serde_json::to_vec(&state).unwrap());
    rec.t("rearm_hotkeys: store reads", || bench_rearm_plan(store));
    let wall = rec.report("restore_prompt");
    println!("PERF574   AppState JSON {:.1} MB", json.len() as f64 / 1_048_576.0);
    wall
}

#[test]
#[ignore = "timing probe, run by hand"]
fn perf_prompt_commands_100k() {
    let n = std::env::var("PS_BENCH_ROWS_100K").ok().and_then(|v| v.parse().ok()).unwrap_or(100_000);
    let (dir, mut store) = bench_store(n);
    let allowed = RefCell::new(std::collections::HashSet::new());
    bench_allow_store_files(&store, &allowed);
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

use crate::search_index::{tokenize, SearchHit, SearchIndex, SearchOptions};
use crate::{delete_prompt_core, Prompt, Settings, Store};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

const LITERAL: SearchOptions = SearchOptions {
    fuzzy: false,
    tags: true,
    notes: true,
    choice_vars: true,
    skip_file: false,
};

fn prompt(id: &str, name: &str, text: &str) -> Prompt {
    Prompt {
        id: id.into(),
        name: name.into(),
        text: text.into(),
        ..Prompt::default()
    }
}

fn ids(hits: &[SearchHit]) -> Vec<&str> {
    hits.iter().map(|hit| hit.id.as_str()).collect()
}

#[test]
fn tokenizes_case_diacritics_and_sharp_s() {
    assert_eq!(
        tokenize("ÉTÉ, Über! Straße STRAẞE Cafe\u{301}. 日本語 42"),
        ["ete", "uber", "strasse", "strasse", "cafe", "日本語", "42"]
    );
}

#[test]
fn ranks_prefix_literal_fuzzy_and_field_weights() {
    let mut variant = prompt("variant", "First", "");
    variant.variants = vec!["Cafe review".into()];
    let mut tags = prompt("tags", "Third", "");
    tags.tags = vec!["CAFE Review".into()];
    let mut note = prompt("note", "Fourth", "");
    note.notes = "Cafe reviewer checklist".into();
    let prompts = [
        prompt("fuzzy", "Cfe Report", ""),
        prompt("body", "Second", "See the Café review."),
        tags,
        note,
        variant,
        prompt("title-mid", "The Café review", ""),
        prompt("title-start", "Café review", ""),
        prompt("never", "Review cafe", ""),
    ];
    let mut index = SearchIndex::default();
    index.sync(&prompts);
    let hits = index.search("CAFE re", LITERAL);
    assert_eq!(
        ids(&hits),
        [
            "title-start",
            "title-mid",
            "tags",
            "variant",
            "body",
            "note"
        ]
    );
    assert_eq!(
        hits.iter().map(|hit| hit.score).collect::<Vec<_>>(),
        [360, 300, 240, 120, 100, 60]
    );
    assert_eq!(hits[3].entry_index, 1);
    let hits = index.search(
        "cafe",
        SearchOptions {
            fuzzy: true,
            ..LITERAL
        },
    );
    assert!(hits.iter().find(|hit| hit.id == "fuzzy").unwrap().fuzzy);
}

#[test]
fn skip_file_ignores_the_attached_path() {
    let mut only_file = prompt("only-file", "Alpha", "");
    only_file.file_path = "C:/docs/zebra-notes.txt".into();
    let mut both = prompt("both", "Beta", "zebra body");
    both.file_path = "C:/docs/zebra.txt".into();
    let mut index = SearchIndex::default();
    index.sync(&[only_file, both]);
    let hits = index.search("zebra", LITERAL);
    assert_eq!(ids(&hits).len(), 2);
    let skip = SearchOptions {
        skip_file: true,
        ..LITERAL
    };
    let hits = index.search("zebra", skip);
    assert_eq!(ids(&hits), ["both"]);
    assert_eq!(hits[0].score, 120, "the body starts with the query");
    let fuzzy = SearchOptions {
        fuzzy: true,
        ..skip
    };
    assert_eq!(ids(&index.search("zebre", fuzzy)), ["both"]);
}

#[test]
fn reconciles_committed_edits_deletes_and_confidential_transitions() {
    let mut store = Store {
        prompts: vec![
            prompt("live", "Alpha", "old marker"),
            Prompt {
                secret: true,
                ..prompt("locked", "private marker", "sealed marker")
            },
        ],
        search_index: Default::default(),
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: false,
        written: Default::default(),
    };
    let search = |store: &Store, q| store.search_index.borrow().search(q, LITERAL);
    store.sync_search_index();
    assert_eq!(ids(&search(&store, "marker")), ["live"]);
    assert!(search(&store, "private").is_empty());
    assert!(search(&store, "sealed").is_empty());

    store.prompts[0].text = "new token".into();
    store.sync_search_index();
    assert!(search(&store, "marker").is_empty());
    assert_eq!(ids(&search(&store, "new tok")), ["live"]);
    assert!(delete_prompt_core(&mut store, "live", 1, |_, _| false).is_err());
    assert_eq!(ids(&search(&store, "new tok")), ["live"]);

    store.prompts[0].secret = true;
    store.sync_search_index();
    assert!(search(&store, "").is_empty());
    store.prompts[0].secret = false;
    store.sync_search_index();
    assert_eq!(ids(&search(&store, "new tok")), ["live"]);

    assert!(delete_prompt_core(&mut store, "live", 1, |store, _| {
        store.sync_search_index();
        true
    })
    .unwrap());
    assert!(search(&store, "new tok").is_empty());
    assert_eq!(store.trash[0].id, "live");
}

fn delta_store(prompts: Vec<Prompt>) -> Store {
    Store {
        prompts,
        search_index: Default::default(),
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: false,
        written: Default::default(),
    }
}

fn signatures_hashed() -> usize {
    crate::search_index::SIGNATURES_COMPUTED.with(|c| c.get())
}

// A committed save hands the index the rows it wrote and deleted; the index then hashes those and
// no other prompt, and answers exactly like an index rebuilt from the whole list.
#[test]
fn save_delta_updates_only_the_touched_prompts_in_the_index() {
    let mut conn = super::diff_writes_common::row_test_db();
    let mut store = delta_store(vec![
        prompt("a", "Alpha", "gone marker"),
        prompt("b", "Beta", "old marker"),
        prompt("c", "Gamma", "steady marker"),
        prompt("d", "Delta", "other marker"),
    ]);
    let search = |store: &Store, q| ids(&store.search_index.borrow().search(q, LITERAL)).into_iter().map(String::from).collect::<Vec<_>>();
    let save = |conn: &mut rusqlite::Connection, store: &Store| {
        let delta = crate::db_write_prompts_delta(conn, &store.prompts, &mut store.written.borrow_mut()).unwrap();
        store.sync_search_index_delta(&delta);
        delta
    };
    // The first save writes every row, so every row is new to the index.
    store.sync_search_index();
    let first = save(&mut conn, &store);
    assert_eq!(first.changed.len(), 4);
    assert!(first.removed.is_empty());

    // Edited (b), added (e), removed (a): only b and e are hashed.
    store.prompts[1].text = "new token".into();
    store.prompts.push(prompt("e", "Epsilon", "added marker"));
    store.prompts.remove(0);
    let before = signatures_hashed();
    let delta = save(&mut conn, &store);
    assert_eq!(signatures_hashed() - before, 2, "untouched prompts are not hashed again");
    let mut changed = delta.changed.clone();
    changed.sort();
    assert_eq!(changed, ["b", "e"]);
    assert_eq!(delta.removed, ["a"]);
    assert!(search(&store, "gone").is_empty(), "the removed prompt left the index");
    assert!(search(&store, "old marker").is_empty(), "the old words of the edited prompt left");
    assert_eq!(search(&store, "new tok"), ["b"]);
    assert_eq!(search(&store, "added"), ["e"]);
    assert_eq!(search(&store, "steady"), ["c"]);

    // The index equals one built from scratch, positions included.
    let fresh = delta_store(store.prompts.clone());
    fresh.sync_search_index();
    let everything = |s: &Store| s.search_index.borrow().search("", LITERAL).iter().map(|h| h.id.clone()).collect::<Vec<_>>();
    assert_eq!(everything(&store), everything(&fresh));
    assert_eq!(search(&store, "marker"), ["d", "e", "c"], "equal scores sort by name");

    // Nothing changed: nothing is hashed.
    let before = signatures_hashed();
    let delta = save(&mut conn, &store);
    assert_eq!(delta, Default::default());
    assert_eq!(signatures_hashed() - before, 0);

    // A move only refreshes positions: no prompt is hashed, the order follows the list.
    store.prompts.reverse();
    let before = signatures_hashed();
    let delta = save(&mut conn, &store);
    assert!(delta.changed.is_empty());
    assert_eq!(signatures_hashed() - before, 0);
    let fresh = delta_store(store.prompts.clone());
    fresh.sync_search_index();
    assert_eq!(everything(&store), everything(&fresh));

    // Confidential and back, each a one-row change.
    let before = signatures_hashed();
    store.prompts[0].secret = true;
    let secret_id = store.prompts[0].id.clone();
    save(&mut conn, &store);
    assert!(search(&store, &store.prompts[0].text.clone()).is_empty());
    assert_eq!(signatures_hashed() - before, 0, "a prompt that left the index is not hashed");
    store.prompts[0].secret = false;
    save(&mut conn, &store);
    assert!(everything(&store).contains(&secret_id));

    // An index that drifted from the list is repaired by the count check.
    *store.search_index.borrow_mut() = Default::default();
    store.sync_search_index_delta(&Default::default());
    assert_eq!(everything(&store).len(), 4);
}

fn tests_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests")
}

// A console child of the test binary would open its own window when no console is inherited.
fn hide_console(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

fn corpus_json(count: usize) -> Vec<u8> {
    let output = hide_console(&mut Command::new("python"))
        .arg(tests_dir().join("gen_perf_corpus.py"))
        .args(["--search-json", "--prompts", &count.to_string()])
        .output()
        .expect("run the search corpus generator");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

#[derive(Deserialize)]
struct CorpusCase {
    query: String,
    flags: HashMap<String, bool>,
    hits: Vec<Value>,
}

#[test]
fn matches_library_scoring_on_the_generated_corpus() {
    let corpus = corpus_json(1_000);
    let prompts: Vec<Prompt> = serde_json::from_slice(&corpus).unwrap();
    let mut oracle = hide_console(&mut Command::new("node"))
        .arg(tests_dir().join("library_search_check.js"))
        .arg("--corpus")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run the library scorer");
    oracle.stdin.take().unwrap().write_all(&corpus).unwrap();
    let output = oracle.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let cases: Vec<CorpusCase> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(prompts.len(), 1_000);
    assert!(cases.len() >= 30);

    let mut index = SearchIndex::default();
    index.sync(&prompts);
    for case in cases {
        let settings = Settings {
            ui_flags: case.flags,
            ..Settings::default()
        };
        let hits = index.search(&case.query, SearchOptions::from(&settings));
        let actual = serde_json::to_value(&hits).unwrap();
        let actual = actual.as_array().unwrap();
        let mismatch = actual.iter().zip(&case.hits).find(|(a, b)| a != b);
        assert!(
            mismatch.is_none() && actual.len() == case.hits.len(),
            "query {:?}: Rust {} hits, JavaScript {} hits, first differing pair: {mismatch:?}",
            case.query,
            actual.len(),
            case.hits.len(),
        );
    }
}

#[test]
#[ignore = "wall-clock performance gate"]
fn indexed_search_10k_under_20_ms() {
    let prompts: Vec<Prompt> = serde_json::from_slice(&corpus_json(10_000)).unwrap();
    assert_eq!(prompts.len(), 10_000);
    let mut index = SearchIndex::default();
    index.sync(&prompts);
    let options = SearchOptions {
        fuzzy: true,
        ..LITERAL
    };
    let mut worst_ms = 0.0f64;
    for query in ["zirconium led", "tag:de überblick", "rewirte the pass"] {
        assert!(!index.search(query, options).is_empty(), "{query}");
        let mut samples: Vec<_> = (0..7)
            .map(|_| {
                let start = Instant::now();
                let hits = std::hint::black_box(index.search(query, options));
                let ms = start.elapsed().as_secs_f64() * 1_000.0;
                assert!(!hits.is_empty());
                ms
            })
            .collect();
        samples.sort_unstable_by(f64::total_cmp);
        let median = samples[samples.len() / 2];
        println!("{query}: {median:.2} ms");
        worst_ms = worst_ms.max(median);
    }
    println!("RUST_SEARCH_MS={worst_ms:.3}");
    assert!(worst_ms < 20.0, "worst query median was {worst_ms:.2} ms");
}

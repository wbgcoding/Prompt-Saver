use crate::search_index::{index_copy, tokenize, SearchHit, SearchIndex, SearchOptions};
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
fn the_background_build_copy_keeps_what_is_searched_and_leaves_the_rest() {
    let mut full = prompt("a", "namemark", "textmark");
    full.file_path = "C:/x/filemark.txt".into();
    full.variants = vec!["variantmark".into()];
    full.tags = vec!["tagmark".into()];
    full.notes = "notemark".into();
    full.image = "data:image/png;base64,AAAA".into();
    let locked = Prompt { secret: true, ..prompt("s", "hiddenmark", "sealedmark") };

    let copy = index_copy(&[full, locked]);
    assert!(copy[0].image.is_empty() && copy[1].name.is_empty() && copy[1].text.is_empty());

    let mut index = SearchIndex::default();
    index.sync(&copy);
    for word in ["namemark", "textmark", "filemark", "variantmark", "tagmark", "notemark"] {
        assert_eq!(ids(&index.search(word, LITERAL)), ["a"], "{word}");
    }
    assert!(index.search("hiddenmark", LITERAL).is_empty());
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

// A synthetic library whose prompts overlap in words, with tags and an attached file now and then.
fn varied_library(count: usize) -> Vec<Prompt> {
    let stems = [
        "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india",
    ];
    (0..count)
        .map(|i| {
            let mut p = prompt(
                &format!("id{i}"),
                &format!("Prompt {} {}", stems[i % stems.len()], i),
                &format!(
                    "{} {} body number {i} {}",
                    stems[(i / 3) % stems.len()],
                    stems[(i / 7) % stems.len()],
                    i % 13
                ),
            );
            if i % 5 == 0 {
                p.tags = vec![format!("t{}", i % 4), "common".into()];
            }
            if i % 11 == 0 {
                p.file_path = format!("C:/docs/{}/file{i}.txt", stems[i % stems.len()]);
            }
            p
        })
        .collect()
}

fn answers(index: &SearchIndex) -> Vec<Vec<(String, u32)>> {
    let fuzzy = SearchOptions {
        fuzzy: true,
        ..LITERAL
    };
    let mut all = Vec::new();
    for query in [
        "alpha",
        "alp 12",
        "charlie body",
        "number 4",
        "tag:t1",
        "-echo foxtrot",
        "docs/golf",
        "brav0",
        "x",
    ] {
        for options in [LITERAL, fuzzy] {
            all.push(
                index
                    .search(query, options)
                    .into_iter()
                    .map(|hit| (hit.id, hit.score))
                    .collect(),
            );
        }
    }
    all
}

#[test]
fn bulk_build_matches_one_by_one_inserts() {
    let prompts = varied_library(5_000);
    let mut bulk = SearchIndex::default();
    bulk.sync(&prompts);
    let mut stepped = SearchIndex::default();
    for end in (1_000..=5_000).step_by(1_000) {
        stepped.sync(&prompts[..end]);
    }
    let expected = answers(&stepped);
    assert!(expected.iter().any(|hits| hits.len() > 100));
    assert_eq!(answers(&bulk), expected);
}

#[test]
fn edits_removals_and_reused_slots_keep_the_postings_exact() {
    let mut prompts = varied_library(3_000);
    let mut index = SearchIndex::default();
    index.sync(&prompts);
    // Edit, drop and add in one pass: freed slots are taken by the new prompts.
    for p in prompts.iter_mut().step_by(7) {
        p.text = format!("rewritten {}", p.id);
    }
    prompts.retain(|p| !p.id.ends_with('3'));
    prompts.extend((0..50).map(|i| {
        prompt(
            &format!("new{i}"),
            &format!("Fresh alpha {i}"),
            "added later",
        )
    }));
    index.sync(&prompts);
    let mut rebuilt = SearchIndex::default();
    rebuilt.sync(&prompts);
    assert_eq!(answers(&index), answers(&rebuilt));
    assert_eq!(ids(&index.search("rewritten id2996", LITERAL)), ["id2996"]);
    assert!(index
        .search("id3", LITERAL)
        .iter()
        .all(|hit| !hit.id.ends_with('3')));
    assert_eq!(index.search("added later", LITERAL).len(), 50);
}

#[test]
fn a_repeated_id_keeps_the_later_entry() {
    let mut index = SearchIndex::default();
    index.sync(&[
        prompt("same", "First", "one"),
        prompt("same", "Second", "two"),
        prompt("other", "Other", "one"),
    ]);
    assert_eq!(ids(&index.search("one", LITERAL)), ["other"]);
    assert_eq!(ids(&index.search("two", LITERAL)), ["same"]);
}

#[test]
fn phrases_under_three_bytes_still_find_every_match() {
    let prompts = varied_library(2_500);
    let mut index = SearchIndex::default();
    index.sync(&prompts);
    for phrase in ["x", "7", "id", "t1", "go", "12", "b 1"] {
        let expected = prompts
            .iter()
            .filter(|p| {
                [&p.name, &p.text, &p.file_path, &p.tags.join(" ")]
                    .iter()
                    .any(|field| field.to_lowercase().contains(phrase))
            })
            .count();
        assert_eq!(
            index.search(phrase, LITERAL).len(),
            expected,
            "phrase {phrase:?}"
        );
    }
}

#[test]
fn a_long_result_list_is_ordered_by_score_then_name_then_position() {
    let prompts = varied_library(12_000);
    let mut index = SearchIndex::default();
    index.sync(&prompts);
    let fuzzy = SearchOptions {
        fuzzy: true,
        ..LITERAL
    };
    for options in [LITERAL, fuzzy] {
        // Every prompt matches with the same score, so the name and the position decide.
        let hits = index.search("body", options);
        let mut expected: Vec<_> = prompts.iter().enumerate().collect();
        expected.sort_by_key(|a| (a.1.name.to_lowercase(), a.0));
        let want: Vec<_> = expected.iter().map(|(_, p)| p.id.as_str()).collect();
        assert_eq!(hits.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), want);

        // Mixed scores: a name match outranks a text match.
        let hits = index.search("a", options);
        assert!(hits.len() > 8_192);
        let by_id: std::collections::HashMap<_, _> = prompts
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id.as_str(), (i, p)))
            .collect();
        for pair in hits.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            assert!(a.score >= b.score);
            if a.score == b.score {
                let (ai, ap) = by_id[a.id.as_str()];
                let (bi, bp) = by_id[b.id.as_str()];
                assert!((ap.name.to_lowercase(), ai) < (bp.name.to_lowercase(), bi));
            }
        }
    }
}

#[test]
fn an_index_built_from_a_snapshot_catches_up_with_later_edits() {
    let mut prompts = varied_library(3_000);
    let mut index = SearchIndex::default();
    assert!(!index.is_built());
    // The warm-up builds from a copy while the library keeps changing, then syncs once.
    let mut snapshot_index = SearchIndex::default();
    snapshot_index.sync(&prompts.clone());
    prompts[10].text = "edited after the copy".into();
    prompts.remove(20);
    prompts.push(prompt("late", "Late arrival", "edited after the copy"));
    snapshot_index.sync(&prompts);
    index = snapshot_index;
    assert!(index.is_built());
    let mut rebuilt = SearchIndex::default();
    rebuilt.sync(&prompts);
    assert_eq!(answers(&index), answers(&rebuilt));
    assert_eq!(index.search("edited after the copy", LITERAL).len(), 2);
}

#[test]
fn a_page_is_the_same_slice_of_the_ranking_as_the_full_answer() {
    let fuzzy = SearchOptions {
        fuzzy: true,
        ..LITERAL
    };
    let none = std::collections::HashSet::new();
    // 12,000 documents take the parallel path for the best hits, 300 the plain one.
    for count in [300, 12_000] {
        let mut index = SearchIndex::default();
        index.sync(&varied_library(count));
        for options in [LITERAL, fuzzy] {
            for query in ["body", "a", "alp 12", "tag:t1", "nothing-matches-this"] {
                let full = index.search(query, options);
                let at = |from: usize, to: usize| -> Vec<(String, u32)> {
                    full[from.min(full.len())..to.min(full.len())]
                        .iter()
                        .map(|h| (h.id.clone(), h.score))
                        .collect()
                };
                for (offset, limit) in [(0, 1), (0, 100), (7, 50), (full.len().saturating_sub(5), 20), (full.len() + 3, 5)] {
                    let page = index.search_page(query, options, offset, Some(limit), &none);
                    assert_eq!(page.total, full.len(), "{query} total");
                    let got: Vec<_> = page.hits.iter().map(|h| (h.id.clone(), h.score)).collect();
                    assert_eq!(got, at(offset, offset + limit), "{query} {offset}+{limit}");
                }
                let rest = index.search_page(query, options, 40, None, &none);
                let got: Vec<_> = rest.hits.iter().map(|h| (h.id.clone(), h.score)).collect();
                assert_eq!(got, at(40, usize::MAX), "{query} rest");
                let all = index.search_page(query, options, 0, None, &none);
                assert_eq!(ids(&all.hits), ids(&full), "{query} everything");
            }
        }
    }
}

#[test]
fn wanted_ids_come_back_with_their_own_hits_whatever_the_page() {
    let mut index = SearchIndex::default();
    index.sync(&varied_library(12_000));
    let full = index.search("a", LITERAL);
    let last = full.last().unwrap();
    let wanted_ids = [last.id.as_str(), full[3].id.as_str(), "not-a-prompt"];
    let want: std::collections::HashSet<&str> = wanted_ids.into_iter().collect();
    let page = index.search_page("a", LITERAL, 0, Some(10), &want);
    assert_eq!(page.hits.len(), 10);
    assert_eq!(page.total, full.len());
    // Ranked like the full answer: the better hit first.
    assert_eq!(ids(&page.wanted), [full[3].id.as_str(), last.id.as_str()]);
    assert_eq!(page.wanted[1].score, last.score);
    // Nothing wanted that does not match: an id outside the answer is left out.
    let none = index.search_page("nothing-matches-this", LITERAL, 0, Some(10), &want);
    assert!(none.hits.is_empty() && none.wanted.is_empty() && none.total == 0);
}

// A one-prompt save updates the index through sync_one: an edit swaps only the postings that
// differ, an add takes the next position, a delete drops the postings. Every step must answer
// exactly like an index rebuilt from the list, order of equal hits included.
#[test]
fn one_prompt_updates_answer_like_a_rebuild() {
    let mut prompts = varied_library(2_000);
    let mut index = SearchIndex::default();
    index.sync(&prompts);
    let everything = |index: &SearchIndex| ids(&index.search("", LITERAL)).into_iter().map(String::from).collect::<Vec<_>>();
    let check = |index: &SearchIndex, prompts: &[Prompt], step: &str| {
        let mut rebuilt = SearchIndex::default();
        rebuilt.sync(prompts);
        assert_eq!(answers(index), answers(&rebuilt), "{step}: answers");
        assert_eq!(everything(index), everything(&rebuilt), "{step}: order");
    };

    // Edit: the name keeps most of its words, the text changes, a tag appears.
    prompts[41].name.push_str(" renamed");
    prompts[41].text = "completely different bravo text".into();
    prompts[41].tags = vec!["t1".into(), "fresh".into()];
    let edited = prompts[41].clone();
    index.sync_one(&prompts, Some(&edited), None);
    check(&index, &prompts, "edit");
    assert_eq!(ids(&index.search("completely different", LITERAL)), ["id41"]);
    assert!(index.search("number 41 2", LITERAL).is_empty(), "the old words left");

    // The same edit again changes nothing and still answers the same.
    index.sync_one(&prompts, Some(&edited), None);
    check(&index, &prompts, "edit repeated");

    // Add at the end, then delete from the middle.
    prompts.push(prompt("added", "Added alpha", "late arrival bravo"));
    let added = prompts.last().cloned().unwrap();
    index.sync_one(&prompts, Some(&added), None);
    check(&index, &prompts, "add");
    let gone = prompts.remove(700);
    index.sync_one(&prompts, None, Some(&gone.id));
    check(&index, &prompts, "delete");
    assert!(ids(&index.search(&gone.name, LITERAL)).iter().all(|id| *id != gone.id));

    // Restore: the removed prompt comes back at the end.
    prompts.push(gone.clone());
    index.sync_one(&prompts, Some(&gone), None);
    check(&index, &prompts, "restore");

    // Confidential and back.
    prompts[10].secret = true;
    let hidden = prompts[10].clone();
    index.sync_one(&prompts, Some(&hidden), None);
    check(&index, &prompts, "secret");
    prompts[10].secret = false;
    let shown = prompts[10].clone();
    index.sync_one(&prompts, Some(&shown), None);
    check(&index, &prompts, "public again");
}

// An index not built yet takes the full sync, whatever the one-prompt call names.
#[test]
fn one_prompt_update_before_the_first_build_builds_everything() {
    let prompts = varied_library(50);
    let mut index = SearchIndex::default();
    index.sync_one(&prompts, Some(&prompts[3]), None);
    assert_eq!(index.search("", LITERAL).len(), 50);
}

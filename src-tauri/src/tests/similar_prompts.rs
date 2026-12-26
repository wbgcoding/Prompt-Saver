use super::*;
use super::backup_import_common::*;

#[test]
fn dup_length_could_match_uses_the_real_threshold_not_a_fixed_margin() {
    // Equal lengths: the theoretical Dice ceiling is 1.0, always possible.
    assert!(dup_length_could_match(50, 50, 0.99));
    // A 2:1 length ratio caps Dice at 2*50/150 = 0.667: below a 70% floor.
    assert!(!dup_length_could_match(50, 100, 0.70));
    // Just inside: lengths 90 and 100 cap at 2*90/190 = 0.947, above 0.90.
    assert!(dup_length_could_match(90, 100, 0.90));
    assert!(!dup_length_could_match(0, 10, 0.70), "an empty side can never match");
}

#[test]
fn find_similar_prompt_crosses_the_threshold_exactly_at_the_computed_score() {
    let mut a = test_prompt("a");
    a.text = "Please write a short friendly email about the quarterly report".into();
    let mut b = test_prompt("b");
    b.text = "Please write a short friendly email about the quarterly results".into(); // one word differs
    let mut c = test_prompt("c");
    c.text = "Completely different content about something else entirely, not close at all".into();

    // The real score between the near-duplicate pair, computed the same way
    // find_similar_prompt does: so "just above" and "just below" below are
    // exact, not guessed.
    let score = dup_dice(&dup_trigrams(&normalize_dup(&a.text)), &dup_trigrams(&normalize_dup(&b.text)));
    assert!(score > 0.5 && score < 1.0, "fixture must be a realistic near-duplicate, got {score}");

    let others = vec![&b, &c];
    let just_below = (score * 100.0).floor() - 1.0;
    let hit = find_similar_prompt(&a, &others, just_below);
    assert_eq!(hit.map(|h| h.id), Some("b".to_string()), "a threshold just below the real score must still match");

    let just_above = (score * 100.0).ceil() + 1.0;
    let hit2 = find_similar_prompt(&a, &others, just_above);
    assert!(hit2.is_none(), "a threshold just above the real score must find nothing");
}

#[test]
fn find_similar_prompt_ignores_an_unrelated_entry_and_itself() {
    let mut a = test_prompt("a");
    a.text = "Please write a short friendly email about the quarterly report".into();
    let mut c = test_prompt("c");
    c.text = "Completely different content about something else entirely, not close at all".into();
    let hit = find_similar_prompt(&a, &[&c], 70.0);
    assert!(hit.is_none(), "nothing above the threshold exists, so no hit should be reported");
}

#[test]
fn encode_snip_jpeg_refuses_a_side_beyond_sixteen_bits() {
    let tiny = vec![255u8; 2 * 2 * 4];
    assert!(encode_snip_jpeg(&tiny, 2, 2, 90).is_some());
    assert!(encode_snip_jpeg(&tiny, 65_536 + 2, 2, 90).is_none());
    assert!(encode_snip_jpeg(&tiny, 2, 65_536 + 2, 90).is_none());
}

#[test]
fn similar_inputs_leaves_confidential_prompts_out_on_both_sides() {
    let mut a = test_prompt("a");
    a.text = "Please write a short friendly email".into();
    let mut b = test_prompt("b");
    b.text = "Please write a short friendly email today".into();
    let mut s = test_prompt("s");
    s.secret = true;
    s.text = "Please write a short friendly email".into();
    let all = vec![a, b, s];
    let (target, others) = similar_inputs(&all, "a", &[]).expect("a plain target");
    assert_eq!(target.id, "a");
    assert_eq!(others.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["b"]);
    assert!(similar_inputs(&all, "s", &[]).is_none(), "a confidential target gets no hint");
    assert!(similar_inputs(&all, "missing", &[]).is_none());
}

#[test]
fn similar_inputs_copies_only_what_the_comparison_reads() {
    let mut a = test_prompt("a");
    a.text = "Please write a short friendly email".into();
    a.image = "data:image/png;base64,AAAA".into();
    let mut b = test_prompt("b");
    b.name = "Mail".into();
    b.text = "Please write a short friendly email today".into();
    b.image = "data:image/png;base64,BBBB".into();
    b.notes = "a long note".into();
    let all = vec![a, b];
    let (target, others) = similar_inputs(&all, "a", &[]).expect("a plain target");
    assert_eq!((target.id.as_str(), target.text.as_str()), ("a", "Please write a short friendly email"));
    assert_eq!((others[0].id.as_str(), others[0].name.as_str()), ("b", "Mail"));
    assert_eq!(others[0].text, "Please write a short friendly email today");
    assert!(target.image.is_empty() && others[0].image.is_empty(), "image data must stay out of the copy");
    assert!(others[0].notes.is_empty());
}

#[test]
fn stats_display_name_never_falls_back_to_the_text_of_a_confidential_prompt() {
    let mut p = test_prompt("p1");
    p.name = String::new();
    p.text = "plain body".into();
    assert_eq!(stats_display_name(&p), "plain body");
    p.secret = true;
    assert_eq!(stats_display_name(&p), "p1");
    p.name = "Named".into();
    assert_eq!(stats_display_name(&p), "Named");
}

#[test]
fn find_similar_prompt_stays_within_budget_at_ten_thousand_entries() {
    let mut target = test_prompt("target");
    target.text = "Please write a short friendly email about the quarterly report".into();
    let others: Vec<Prompt> = (0..10_000)
        .map(|i| {
            let mut p = test_prompt(&format!("o{i}"));
            p.text = format!("Unrelated filler content number {i} that shares nothing meaningful with the target text at all");
            p
        })
        .collect();
    let refs: Vec<&Prompt> = others.iter().collect();
    let start = std::time::Instant::now();
    let hit = find_similar_prompt(&target, &refs, 85.0);
    let elapsed = start.elapsed();
    assert!(hit.is_none(), "none of the filler text should cross an 85% threshold");
    assert!(elapsed < std::time::Duration::from_millis(200), "10,000-entry scan took {elapsed:?}, must stay well under a saving-feels-slow margin");
}

#[test]
fn dismiss_example_prompts_keeps_only_the_ones_the_user_never_touched() {
    let mut a = test_prompt("a");
    let mut b = test_prompt("b");
    let c = test_prompt("c");
    let mut seeds = HashMap::new();
    for p in [&mut a, &mut b] {
        seeds.insert(p.id.clone(), example_seed_fingerprint(&p.name, &p.text, &p.image));
    }
    seeds.insert(c.id.clone(), example_seed_fingerprint(&c.name, &c.text, &c.image));
    b.text = "the user's own rewrite".to_string(); // edited after seeding
    let ids = vec![a.id.clone(), b.id.clone(), c.id.clone()];
    let prompts = vec![a, b, c];

    let pristine = examples_still_pristine(&ids, &seeds, &prompts);

    assert_eq!(pristine, vec!["a".to_string(), "c".to_string()], "the edited one must be excluded, order preserved");
}

// The command needs an app handle and a failing rows write, so the order is pinned in the
// source: the lists naming the examples stay (in memory and in the saved settings row) until
// the batch delete has succeeded, or a failed delete leaves examples nothing can retry.
#[test]
fn dismiss_example_prompts_keeps_the_example_lists_until_the_delete_succeeded() {
    let src = include_str!("../prompts_examples.rs").replace("\r\n", "\n");
    let at = src.find("pub(crate) async fn dismiss_example_prompts(").expect("command exists");
    let body = &src[at..];
    let body = &body[..body.find("\n}\n").expect("function end")];
    assert!(!body.contains("mem::take"), "the lists must not be taken before the delete ran");
    let delete = body.find("batch_prompts(").expect("the delete runs through batch_prompts");
    assert!(body[delete..].contains("if result.is_ok() {\n        clear_lists("), "the lists may only be cleared once the delete returned Ok");
}

#[test]
fn dismiss_example_prompts_treats_a_missing_seed_as_unchanged() {
    // Pre-421 installs have example_prompt_ids but no example_prompt_seeds entry
    // for them: must still be eligible for removal, matching old behaviour.
    let p = test_prompt("legacy");
    let ids = vec![p.id.clone()];
    let pristine = examples_still_pristine(&ids, &HashMap::new(), &[p]);
    assert_eq!(pristine, vec!["legacy".to_string()]);
}

#[test]
fn a_long_repetitive_text_still_matches_its_short_twin() {
    // 100 characters but a single distinct trigram: the size bound is over trigram sets, so the
    // pair is compared (Dice 1.0) instead of being skipped for its character lengths.
    let mut a = test_prompt("a");
    a.text = "a".repeat(100);
    let mut b = test_prompt("b");
    b.text = "aaa".into();
    let others = vec![&b];
    let hit = find_similar_prompt(&a, &others, 90.0);
    assert_eq!(hit.map(|h| h.id), Some("b".to_string()));
}

#[test]
fn similar_inputs_skips_prompts_the_user_marked_as_not_duplicates() {
    let mut a = test_prompt("a");
    a.text = "Please write a short friendly email".into();
    let mut b = test_prompt("b");
    b.text = "Please write a short friendly email today".into();
    let mut c = test_prompt("c");
    c.text = "Please write a short friendly email again".into();
    let all = vec![a, b, c];
    let ignored = vec![vec!["a".to_string(), "b".to_string()]];
    let (_, others) = similar_inputs(&all, "a", &ignored).expect("a plain target");
    assert_eq!(others.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["c"]);
}

#[test]
fn the_check_after_adding_compares_only_the_added_entries_with_the_library() {
    let grams: Vec<_> = ["short friendly email", "short friendly email", "short friendly email", "unrelated words here"]
        .iter()
        .map(|s| dup_trigrams(s))
        .collect();
    let pairs = |first_new: usize| {
        let mut out: Vec<_> = dup_edges(&grams, first_new, 0.9, |_, _| false).into_iter().map(|(i, j, _)| (i, j)).collect();
        out.sort_unstable();
        out
    };
    assert_eq!(pairs(0), [(0, 1), (0, 2), (1, 2)]);
    assert_eq!(pairs(2), [(0, 2), (1, 2)], "two older entries are not compared with each other");
    assert!(pairs(3).is_empty(), "the added entry resembles nothing");
    assert_eq!(dup_edges(&grams, 2, 0.9, |i, _| i == 0).len(), 1, "an ignored pair stays ignored");
}

#[test]
fn an_example_the_user_extended_survives_remove_examples() {
    let changes: [fn(&mut Prompt); 17] = [
        |p| p.variants = vec!["other".into()],
        |p| p.tags = vec!["mine".into()],
        |p| p.notes = "note".into(),
        |p| p.hotkey = "Ctrl+Alt+1".into(),
        |p| p.hotkey_paste = "Ctrl+Alt+2".into(),
        |p| p.file_path = "a.pdf".into(),
        |p| p.icon_path = "a.ico".into(),
        |p| p.caption = "cap".into(),
        |p| p.color = "#112233".into(),
        |p| p.font = "Consolas".into(),
        |p| p.rotate_mode = "random".into(),
        |p| p.font_size = 20,
        |p| p.caption_size = 12,
        |p| p.rotate_auto = true,
        |p| p.favorite = true,
        |p| p.secret = true,
        |p| p.copy_image = true,
    ];
    let mut prompts = vec![test_prompt("untouched")];
    for (i, change) in changes.iter().enumerate() {
        let mut p = test_prompt(&format!("p{i}"));
        change(&mut p);
        prompts.push(p);
    }
    let seeds: HashMap<String, u64> =
        prompts.iter().map(|p| (p.id.clone(), example_seed_fingerprint(&p.name, &p.text, &p.image))).collect();
    let ids: Vec<String> = prompts.iter().map(|p| p.id.clone()).collect();

    assert_eq!(examples_still_pristine(&ids, &seeds, &prompts), vec!["untouched".to_string()]);
}

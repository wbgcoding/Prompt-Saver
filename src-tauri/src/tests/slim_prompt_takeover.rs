use super::*;
use super::prompts_voice_common::*;

// The whole point of the slim list: the picture stays in the process.
#[test]
fn slim_prompt_carries_no_image_bytes() {
    let json = serde_json::to_string(&SlimPrompt::from(&prompt_with_image())).unwrap();
    assert!(!json.contains("iVBORw0KGgo"), "image bytes leaked into the state payload: {json}");
    assert!(!json.contains("\"image\":"), "the state payload still has an image field: {json}");
    assert!(json.contains("\"has_image\":true"));
}

// image_text is a search index, never shown: proven the same way the
// picture bytes above are: the frontend's own state payload must not
// carry it at all, not even the field name.
#[test]
fn slim_prompt_never_carries_image_text() {
    let mut p = prompt_with_image();
    p.image_text = "invoice total due friday".into();
    let json = serde_json::to_string(&SlimPrompt::from(&p)).unwrap();
    assert!(!json.contains("invoice"), "OCR-recognized text leaked into the state payload: {json}");
    assert!(!json.contains("image_text"), "the state payload still has an image_text field: {json}");
}

#[test]
fn slim_prompt_image_rev_is_stable_and_changes_with_the_image() {
    let p = prompt_with_image();
    let rev = SlimPrompt::from(&p).image_rev;
    assert_ne!(rev, 0);
    assert_eq!(SlimPrompt::from(&p).image_rev, rev, "same image must hash the same");
    let mut other = p.clone();
    other.image = "data:image/png;base64,QQ==".into();
    assert_ne!(SlimPrompt::from(&other).image_rev, rev);
}

#[test]
fn takeover_treats_seeded_examples_only_as_empty() {
    let examples = vec!["e1".to_string(), "e2".to_string()];
    let prompts = vec![prompt_named("e1"), prompt_named("e2")];
    assert!(store_has_no_real_prompts(&prompts, &examples), "example-only store must count as empty");
}

#[test]
fn takeover_sees_a_real_prompt_even_alongside_examples() {
    let examples = vec!["e1".to_string()];
    let prompts = vec![prompt_named("e1"), prompt_named("own")];
    assert!(!store_has_no_real_prompts(&prompts, &examples), "a non-example prompt must block the offer");
}

#[test]
fn takeover_empty_store_counts_as_empty() {
    assert!(store_has_no_real_prompts(&[], &[]));
}

// ---- Takeover offer: info, and the three answer paths ----

#[test]
fn takeover_offer_info_reports_the_real_size_and_prompt_count() {
    let root = std::env::temp_dir().join(format!("{}-test-takeover-offer-info-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mut conn = full_schema_db(&root.join("data.db"), "info");
    db_write_prompts(&mut conn, &numbered_prompts(4), &mut WrittenRows::new()).unwrap();
    drop(conn);
    std::fs::write(root.join("settings.json"), b"{}").unwrap();

    let out = takeover_offer_info(&root);
    assert_eq!(out.prompts, Some(4), "the count must come from the real database, not a guess");
    let expected_size = fs::metadata(root.join("data.db")).unwrap().len() + fs::metadata(root.join("settings.json")).unwrap().len();
    assert_eq!(out.size, expected_size, "size must be the actual bytes on disk, not an estimate");

    let _ = std::fs::remove_dir_all(&root);
}

// Peeking at a folder (offer dialog) must never create the database there.
#[test]
fn peeking_at_a_folder_without_a_database_does_not_create_one() {
    let root = std::env::temp_dir().join(format!("{}-test-peek-no-create-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("prompts.json"), b"[]").unwrap();

    assert_eq!(takeover_offer_info(&root).prompts, None);
    assert!(!root.join("data.db").exists(), "the offer must not create a database in the installed folder");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn takeover_offer_info_names_an_unreadable_database_as_unknown_rather_than_failing() {
    let root = std::env::temp_dir().join(format!("{}-test-takeover-offer-info-bad-db-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("data.db"), b"not a real database").unwrap();

    let out = takeover_offer_info(&root);
    assert_eq!(out.prompts, None, "a database that cannot be opened must report an unknown count, not crash or lie");

    let _ = std::fs::remove_dir_all(&root);
}

// "uebernehmen" (adopt): the copy lands, the source is untouched, and; since
// the same source is asked about: a remembered decision stops a second offer.
#[test]
fn takeover_decision_adopt_is_remembered_and_stops_a_future_offer() {
    let root = std::env::temp_dir().join(format!("{}-test-takeover-decision-adopt-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let src = root.join("src");
    let dst = root.join("dst");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&dst).unwrap();
    std::fs::write(src.join("data.db"), b"source content").unwrap();

    let mut landed = false;
    copy_store_files(&src, &dst, &mut landed).unwrap();
    assert_eq!(fs::read(src.join("data.db")).unwrap(), b"source content", "adopting must never touch the original");
    assert_eq!(fs::read(dst.join("data.db")).unwrap(), b"source content", "the copy must land before anything is settled");

    let mut ui_texts: HashMap<String, String> = HashMap::new();
    assert!(!takeover_already_decided(&ui_texts, &src), "an unanswered location must still be offered");
    takeover_record_decision(&mut ui_texts, &src, true, true);
    assert!(takeover_already_decided(&ui_texts, &src), "an adopted, remembered decision must stop the next offer");

    let _ = std::fs::remove_dir_all(&root);
}

// "getrennt lassen" (keep separate): nothing is copied, but the choice is
// still remembered for that exact source so it does not nag every launch.
#[test]
fn takeover_decision_keep_separate_is_remembered_without_copying_anything() {
    let root = std::env::temp_dir().join(format!("{}-test-takeover-decision-skip-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let src = root.join("src");
    let dst = root.join("dst");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&dst).unwrap();
    std::fs::write(src.join("data.db"), b"source content").unwrap();

    let mut ui_texts: HashMap<String, String> = HashMap::new();
    takeover_record_decision(&mut ui_texts, &src, false, true);

    assert!(takeover_already_decided(&ui_texts, &src), "a remembered 'keep separate' must stop the next offer too");
    assert_eq!(
        ui_texts.get(&takeover_decision_key(&src)).map(String::as_str),
        Some("skip"),
        "the recorded answer must say skip, not be indistinguishable from adopt"
    );
    assert!(!dst.join("data.db").exists(), "keeping separate must never write anything into the new location");
    assert_eq!(fs::read(src.join("data.db")).unwrap(), b"source content", "the source must stay exactly as it was");

    let _ = std::fs::remove_dir_all(&root);
}

// "keine Antwort" (no answer): nothing is recorded, so the exact same folder
// is offered again next launch, and neither side was ever touched.
#[test]
fn takeover_decision_no_answer_records_nothing_and_asks_again() {
    let root = std::env::temp_dir().join(format!("{}-test-takeover-decision-none-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let src = root.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("data.db"), b"source content").unwrap();

    let mut ui_texts: HashMap<String, String> = HashMap::new();
    // Mirrors what takeover_apply does when the dialog closes with the
    // "do not ask again" box left unticked: remember == false either way.
    takeover_record_decision(&mut ui_texts, &src, false, false);

    assert!(ui_texts.is_empty(), "an unremembered answer must leave no trace at all");
    assert!(!takeover_already_decided(&ui_texts, &src), "the same folder must still be offered on the next launch");
    assert_eq!(fs::read(src.join("data.db")).unwrap(), b"source content", "the source must be untouched");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn slim_prompt_without_an_image_reports_no_revision() {
    let mut p = prompt_with_image();
    p.image.clear();
    let slim = SlimPrompt::from(&p);
    assert!(!slim.has_image);
    assert_eq!(slim.image_rev, 0);
}

// A rename must not cost the user their picture: the editor sends no image
// field at all unless it changed, and that has to mean "keep what is stored".
#[test]
fn update_without_an_image_field_keeps_the_stored_image() {
    let mut p = prompt_with_image();
    p.name = "Renamed".into(); // the only thing this save touches
    p.image = merge_image(&p.image, None);
    assert_eq!(p.image, TEST_PNG, "a save that sent no image erased the stored one");
}

#[test]
fn only_an_explicit_empty_image_clears_it() {
    let mut p = prompt_with_image();
    p.image = merge_image(&p.image, Some(String::new()));
    assert!(p.image.is_empty(), "the remove-image click must still clear the picture");
}

#[test]
fn a_new_image_replaces_the_stored_one() {
    let mut p = prompt_with_image();
    p.image = merge_image(&p.image, Some("data:image/png;base64,QQ==".into()));
    assert_eq!(p.image, "data:image/png;base64,QQ==");
}

// A store that could not be read has an empty list but real rows on disk: no adoption may replace it.
#[test]
fn takeover_never_counts_a_locked_store_as_empty() {
    let mut store = Store {
        prompts: Vec::new(),
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: true,
        search_index: Default::default(),
        written: Default::default(),
    };
    assert!(!takeover_store_empty(&store), "an unreadable store is not empty");
    store.prompts_locked = false;
    assert!(takeover_store_empty(&store));
    store.settings.example_prompt_ids = vec!["e1".to_string()];
    store.prompts = vec![prompt_named("e1")];
    assert!(takeover_store_empty(&store), "examples only stays empty");
    store.prompts.push(prompt_named("own"));
    assert!(!takeover_store_empty(&store));
}

// Adopting replaces data.db, so a prompt that only sits in the trash would be lost with it.
#[test]
fn takeover_counts_a_trashed_prompt_as_a_real_one() {
    let mut store = Store {
        prompts: Vec::new(),
        trash: vec![prompt_named("own")],
        settings: Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    };
    assert!(!takeover_store_empty(&store), "a trashed own prompt blocks the offer");
    store.settings.example_prompt_ids = vec!["own".to_string()];
    assert!(takeover_store_empty(&store), "a trashed seeded example does not");
}

// The prompt-updated event reaches every window: it carries the revision of the picture, never
// the picture, and the revision equals the one a grid refresh reports for the same prompt.
#[test]
fn update_payload_has_no_image_but_the_revision() {
    let mut p = prompt_with_image();
    p.image_text = "invoice total due friday".into();
    let payload = update_payload(p.clone());
    assert!(payload.prompt.image.is_empty());
    assert!(payload.has_image);
    assert_eq!(payload.image_rev, SlimPrompt::from(&p).image_rev);
    let json = serde_json::to_value(&payload).unwrap();
    assert_eq!(json["image"], "", "the event must not carry the picture: {json}");
    assert_eq!(json["has_image"], true);
    assert_eq!(json["id"], serde_json::Value::String(p.id.clone()), "the prompt fields stay at the top level");
    assert!(!json.to_string().contains("invoice"), "the picture text must not leak: {json}");
    let mut bare = p.clone();
    bare.image = String::new();
    let none = update_payload(bare);
    assert!(!none.has_image);
    assert_eq!(none.image_rev, 0);
}

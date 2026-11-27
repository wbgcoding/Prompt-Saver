use super::*;
use crate::whisper_cmds::VOICE_ENGINE_KEY;
use super::prompts_voice_common::*;

#[test]
fn a_theme_that_no_longer_ships_falls_back_to_system() {
    let mut s = Settings::default();
    // Themes dropped in 3.1.0: an installation set to one of them must still
    // start with a full set of colour tokens.
    for gone in ["gradient", "sunset", "forest", "midnight", "retro", "lavender", "candy", "coffee"] {
        assert_eq!(theme_base_of(&s, gone), "system", "{gone} should fall back");
    }
    assert_eq!(theme_base_of(&s, "ocean"), "ocean");
    assert_eq!(theme_base_of(&s, "system"), "system");
    // A custom theme built on a dropped base falls back the same way.
    s.custom_themes.push(CustomTheme {
        id: "t1".into(),
        name: "Mine".into(),
        base: "retro".into(),
        vars: HashMap::new(),
    });
    assert_eq!(theme_base_of(&s, "custom:t1"), "system");
}

// An existing install (real prompts, or the example-seeding marker set --
// even if those examples were later dismissed) must never see the first-run
// tour; only a genuinely blank store should.
#[test]
fn tour_is_marked_seen_for_an_existing_store() {
    assert!(tour_should_be_marked_seen(true, false), "prompts already exist");
    assert!(tour_should_be_marked_seen(false, true), "examples were seeded (even if later dismissed)");
    assert!(tour_should_be_marked_seen(true, true), "both signal a non-fresh store");
}

#[test]
fn tour_is_not_marked_seen_for_a_blank_store() {
    assert!(!tour_should_be_marked_seen(false, false));
}

// Double-click auto-paste is off for a new install, so an existing one is pinned to on once.
#[test]
fn existing_store_keeps_auto_paste_on() {
    let mut flags = HashMap::new();
    pin_legacy_flag_defaults(&mut flags);
    assert_eq!(flags.get("autoPaste"), Some(&true));
}

#[test]
fn pin_never_overrides_a_saved_auto_paste_choice() {
    let mut flags = HashMap::new();
    flags.insert("autoPaste".to_string(), false);
    pin_legacy_flag_defaults(&mut flags);
    assert_eq!(flags.get("autoPaste"), Some(&false));
}

#[test]
fn blank_store_has_no_auto_paste_flag() {
    let settings = Settings::default();
    assert!(!settings.ui_flags.contains_key("autoPaste"));
    assert!(!tour_should_be_marked_seen(false, settings.examples_seeded));
}

#[test]
fn a_fresh_first_run_starts_with_rotation_off() {
    let mut store = paired_fixture();
    assert!(needs_example_seed(&store));
    assert!(!store.settings.ui_flags.contains_key("rotatingPrompts"));
    let (rows, undone) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let seeded = seed_examples_core(&mut store, vec![test_prompt("e1")], paired_save(false, false, &rows, &undone)).unwrap();
    assert_eq!(store.settings.ui_flags.get("rotatingPrompts"), Some(&false));
    assert!(seeded.iter().all(|p| p.variants.is_empty()), "no rotating example prompt");
    assert!(!needs_example_seed(&store), "a second call never seeds again");
}

#[test]
fn a_fresh_install_dictates_offline_unless_the_pc_cannot_run_it() {
    let mut s = Settings::default();
    crate::whisper_cmds::seed_default_voice_engine(&mut s, &engine_profile(true));
    let want = if cfg!(feature = "whisper") { Some("whisper") } else { None };
    assert_eq!(s.ui_texts.get(VOICE_ENGINE_KEY).map(String::as_str), want);
    // No AVX2: nothing is written, so the Windows engine stays the one in use.
    let mut old_pc = Settings::default();
    crate::whisper_cmds::seed_default_voice_engine(&mut old_pc, &engine_profile(false));
    assert!(!old_pc.ui_texts.contains_key(VOICE_ENGINE_KEY));
    // An explicit choice is never overwritten.
    let mut chose = Settings::default();
    chose.ui_texts.insert(VOICE_ENGINE_KEY.to_string(), "windows".to_string());
    crate::whisper_cmds::seed_default_voice_engine(&mut chose, &engine_profile(true));
    assert_eq!(chose.ui_texts.get(VOICE_ENGINE_KEY).map(String::as_str), Some("windows"));
}

#[test]
fn the_first_run_seed_picks_the_engine_for_this_pc_and_a_failed_save_undoes_it() {
    let want = {
        let mut s = Settings::default();
        crate::whisper_cmds::seed_default_voice_engine(&mut s, &crate::whisper::system_profile());
        s.ui_texts.get(VOICE_ENGINE_KEY).cloned()
    };
    let mut store = paired_fixture();
    assert!(!store.settings.ui_texts.contains_key(VOICE_ENGINE_KEY), "an install from before has no engine row");
    let (rows, undone) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    assert!(seed_examples_core(&mut store, vec![test_prompt("e1")], paired_save(true, false, &rows, &undone)).is_err());
    assert!(!store.settings.ui_texts.contains_key(VOICE_ENGINE_KEY), "a failed first-run save leaves no engine row");
    seed_examples_core(&mut store, vec![test_prompt("e1")], paired_save(false, false, &rows, &undone)).unwrap();
    assert_eq!(store.settings.ui_texts.get(VOICE_ENGINE_KEY).cloned(), want);
}

#[test]
fn an_existing_install_keeps_its_voice_engine_when_the_library_is_not_seeded() {
    // Only a first run seeds: a library with prompts (or one emptied by the user) is untouched.
    let mut store = paired_fixture();
    store.prompts.push(test_prompt("old"));
    assert!(!needs_example_seed(&store));
    assert!(!store.settings.ui_texts.contains_key(VOICE_ENGINE_KEY));
}

#[test]
fn a_settings_reset_goes_back_to_the_default_engine_but_not_over_an_unrunnable_one() {
    let mut old = Settings::default();
    old.ui_texts.insert(VOICE_ENGINE_KEY.to_string(), "windows".to_string());
    let fresh = settings_after_reset(&old);
    let mut want = Settings::default();
    crate::whisper_cmds::seed_default_voice_engine(&mut want, &crate::whisper::system_profile());
    assert_eq!(fresh.ui_texts.get(VOICE_ENGINE_KEY), want.ui_texts.get(VOICE_ENGINE_KEY));
}

#[test]
fn a_failed_first_run_save_leaves_the_rotation_flag_unset() {
    let mut store = paired_fixture();
    let (rows, undone) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let r = seed_examples_core(&mut store, vec![test_prompt("e1")], paired_save(true, false, &rows, &undone));
    assert!(r.is_err());
    assert!(!store.settings.ui_flags.contains_key("rotatingPrompts"));
}

#[test]
fn an_existing_install_without_the_rotation_key_keeps_rotation_on() {
    // Settings saved by an older version carry no rotatingPrompts key; they must keep reading as on.
    let mut store = paired_fixture();
    store.prompts.push(test_prompt("old"));
    assert!(!needs_example_seed(&store), "a library with prompts is never seeded");
    assert!(!store.settings.ui_flags.contains_key("rotatingPrompts"));
    let mut seeded_before = paired_fixture();
    seeded_before.settings.examples_seeded = true;
    assert!(!needs_example_seed(&seeded_before), "a library emptied by the user is never reseeded");
    // An explicit "on" survives a first-run seed as well.
    let mut on = paired_fixture();
    on.settings.ui_flags.insert("rotatingPrompts".into(), true);
    let (rows, undone) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    seed_examples_core(&mut on, vec![test_prompt("e1")], paired_save(false, false, &rows, &undone)).unwrap();
    assert_eq!(on.settings.ui_flags.get("rotatingPrompts"), Some(&true));
}

#[test]
fn leftover_picture_text_is_cleared_at_boot_only_when_the_index_is_off_and_the_set_is_writable() {
    let _epoch = OCR_EPOCH_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = secret_test_store(vec![image_text_prompt("p1", "read from a picture")]);
    store.settings.ui_flags.insert("ocrIndex".into(), true);
    assert!(!heal_ocr_text_at_boot(&mut store), "index on: the text is wanted");
    assert!(!store.prompts[0].image_text.is_empty());

    store.settings.ui_flags.insert("ocrIndex".into(), false);
    store.prompts_locked = true;
    assert!(!heal_ocr_text_at_boot(&mut store), "locked prompt set is never rewritten");
    assert!(!store.prompts[0].image_text.is_empty());
    store.prompts_locked = false;

    store.settings.ui_flags.insert("demoMode".into(), true);
    assert!(!heal_ocr_text_at_boot(&mut store), "demo mode keeps its sample library");
    assert!(!store.prompts[0].image_text.is_empty());
    store.settings.ui_flags.remove("demoMode");

    assert!(heal_ocr_text_at_boot(&mut store), "index off with stored text: cleared");
    assert!(store.prompts[0].image_text.is_empty());
    assert!(!heal_ocr_text_at_boot(&mut store), "nothing left to clear");
}

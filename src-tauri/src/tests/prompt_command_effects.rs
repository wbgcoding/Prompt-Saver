use super::*;

// What a prompt command leaves alone: the tag scan, the accelerators and pills, the folder walk
// and the whole-list answer each only run when the one prompt involved makes them necessary.

fn store_of(prompts: Vec<Prompt>) -> Store {
    let mut settings = Settings::default();
    settings.migrate(); // gives the settings their first view, as a started app has
    Store {
        prompts,
        trash: Vec::new(),
        settings,
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    }
}

fn float_folder(members: &[&str]) -> FloatFolder {
    serde_json::from_value(serde_json::json!({ "id": "f", "members": members })).unwrap()
}

fn tile_folder(members: &[&str]) -> TileFolder {
    serde_json::from_value(serde_json::json!({ "id": "t", "members": members })).unwrap()
}

fn tagged(id: &str, tags: &[&str]) -> Prompt {
    Prompt { tags: tags.iter().map(|t| t.to_string()).collect(), ..test_prompt(id) }
}

// The scan for the tags of one edit gives the same casing the full map gives, for every spelling a
// tag can arrive in, and a tag nothing carries yet is simply absent.
#[test]
fn looking_up_the_wanted_tags_agrees_with_the_full_tag_map() {
    let library = vec![
        tagged("a", &["Work", "E-Mail"]),
        tagged("b", &["work", "Ärger", "ΟΔΟΣ"]),
        tagged("c", &["  Padded  ", "Straße", "ÄRGER"]),
        tagged("d", &["NEW", "new"]),
    ];
    let all = canonical_tags(&library);
    let asks: [&[&str]; 8] = [
        &["WORK"],
        &["work", "e-mail"],
        &[" padded"],
        &["ärger", "ÄRGER"],
        &["οδος", "ΟΔΟΣ"],
        &["straße", "STRASSE"],
        &["new", "unknown"],
        &[],
    ];
    for ask in asks {
        let wanted: Vec<String> = ask.iter().map(|t| t.to_string()).collect();
        let found = canonical_tags_for(&library, &wanted);
        let expected: HashMap<String, String> =
            wanted.iter().filter_map(|t| all.get(&tag_key(t)).map(|c| (tag_key(t), c.clone()))).collect();
        assert_eq!(found, expected, "wanted {ask:?}");
        // The edit then spells the tags the way sanitize_tags always has.
        assert_eq!(
            sanitize_tags(wanted.clone(), &found).unwrap(),
            sanitize_tags(wanted, &all).unwrap(),
            "sanitised {ask:?}"
        );
    }
    assert_eq!(canonical_tags_for(&library, &["NEW".to_string()])["new"], "NEW", "the first spelling in the list wins");
}

#[test]
fn a_delete_names_the_hotkey_and_pill_work_it_makes_necessary() {
    let mut bound = test_prompt("bound");
    bound.hotkey = "Ctrl+Alt+1".into();
    let mut store = store_of(vec![bound, test_prompt("plain"), test_prompt("pilled"), test_prompt("foldered")]);
    store.settings.floating.insert("pilled".into(), Default::default());
    store.settings.float_folders.push(float_folder(&["foldered"]));

    assert_eq!(DeleteEffects::of(&store, "bound"), DeleteEffects { hotkey: true, pill: false });
    assert_eq!(DeleteEffects::of(&store, "plain"), DeleteEffects { hotkey: false, pill: false });
    assert_eq!(DeleteEffects::of(&store, "pilled"), DeleteEffects { hotkey: false, pill: true });
    assert_eq!(DeleteEffects::of(&store, "foldered"), DeleteEffects { hotkey: false, pill: true });
    assert_eq!(DeleteEffects::of(&store, "missing"), DeleteEffects { hotkey: false, pill: false });
}

#[test]
fn a_delete_walks_the_folders_only_for_a_prompt_a_folder_lists() {
    let mut store = store_of(vec![test_prompt("in-grid"), test_prompt("in-pills"), test_prompt("free")]);
    store.settings.float_folders.push(float_folder(&["in-pills", "free-ghost"]));
    store.settings.tile_folders.push(tile_folder(&["in-grid"]));
    assert!(in_any_folder(&store.settings, "in-grid"));
    assert!(in_any_folder(&store.settings, "in-pills"));
    assert!(!in_any_folder(&store.settings, "free"));

    // Deleting a folder member still takes it out of its folder (the walk ran) ...
    let ok = delete_prompt_core(&mut store, "in-pills", 1, |_, _| true).unwrap();
    assert!(ok);
    assert!(store.settings.float_folders.iter().all(|f| !f.members.iter().any(|m| m == "in-pills")));
    // ... and deleting one in no folder leaves the folders exactly as they were.
    let before = serde_json::to_string(&store.settings.tile_folders).unwrap();
    assert!(delete_prompt_core(&mut store, "free", 2, |_, _| true).unwrap());
    assert_eq!(serde_json::to_string(&store.settings.tile_folders).unwrap(), before);
}

// The restored prompt is in the list afterwards, last, and the trash no longer holds it: with its
// own id, or a new one when a live prompt took the old id in the meantime.
#[test]
fn a_restored_prompt_is_back_in_the_list_under_its_id_or_a_fresh_one() {
    let mut store = store_of(vec![test_prompt("live")]);
    let mut gone = test_prompt("gone");
    gone.trashed_at = 9;
    store.trash.push(gone);
    restore_trashed_core(&mut store, "gone", |st| st.prompts.last().is_some_and(|p| p.id == "gone")).unwrap();
    assert_eq!(store.prompts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["live", "gone"]);
    assert!(store.trash.is_empty());
    assert_eq!(store.prompts[1].trashed_at, 0);

    // A trash entry whose id a live prompt holds comes back under a new one.
    let mut twin = test_prompt("live");
    twin.trashed_at = 4;
    store.trash.push(twin);
    restore_trashed_core(&mut store, "live", |_| true).unwrap();
    assert_eq!(store.prompts.len(), 3);
    let back = store.prompts.last().unwrap();
    assert_ne!(back.id, "live", "a taken id is replaced");
    assert!(store.trash.is_empty());
}

// The answer to a restore is the one prompt and the settings, whatever the library holds.
#[test]
fn the_restore_answer_carries_one_prompt_not_the_library() {
    let library: Vec<Prompt> = (0..2_000).map(|i| test_prompt(&format!("p{i}"))).collect();
    let back = slim_prompts(std::slice::from_ref(library.last().unwrap()), None).remove(0);
    let answer = RestoredPrompt { prompt: back, settings: webview_settings(&Settings::default()) };
    let json = serde_json::to_value(&answer).unwrap();
    assert_eq!(json["prompt"]["id"], "p1999");
    assert!(json["settings"].is_object());
    assert!(json.get("prompts").is_none(), "no list in the answer");
    assert!(serde_json::to_string(&json).unwrap().len() < 20_000, "the size does not grow with the library");
}

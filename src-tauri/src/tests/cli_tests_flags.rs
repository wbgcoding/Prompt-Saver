use super::*;

// ---- a theme or language set from the command line repaints the open windows ----

#[test]
fn only_theme_and_language_settings_repaint_open_windows() {
    assert_eq!(setting_repaint("theme"), Some(SettingRepaint::Theme));
    assert_eq!(setting_repaint("language"), Some(SettingRepaint::Language));
    for other in ["autostart", "alwaysOnTop", "smartSort", "Theme", ""] {
        assert_eq!(setting_repaint(other), None, "{other} needs no repaint");
    }
}

#[test]
fn the_cli_theme_and_language_repaint_reuses_the_apps_own_push() {
    let callers = include_str!("../cli_callers.rs");
    assert!(callers.contains("crate::theme::push_theme("), "theme goes through the app's own theme push");
    assert!(callers.contains("crate::settings_cmds::announce_language("), "language goes through the app's own announce");
    let settings = include_str!("../settings_cmds.rs");
    let set_language = &settings[settings.find("pub(crate) fn set_language").unwrap()..];
    assert!(set_language.contains("announce_language(&app, resolved)"), "the settings dialog uses the same announce");
}

// ---- a flag name inside another flag's value, and the `--` end-of-flags marker ----

fn parsed_add(items: &[&str]) -> (String, String, Vec<String>) {
    match parse(&args(items)).unwrap_or_else(|e| panic!("expected {items:?} to parse: {e}")) {
        Parsed::Run(Cmd::Add { name, text, tags, .. }) => (name, text, tags),
        _ => panic!("expected an add command"),
    }
}

#[test]
fn a_flag_name_inside_another_flags_value_is_not_taken_as_a_flag() {
    let (name, text, _) = parsed_add(&["add", "--text", "--name", "--name", "X"]);
    assert_eq!((name.as_str(), text.as_str()), ("X", "--name"));
    let (name, text, tags) = parsed_add(&["add", "--tags", "--text", "--text", "T", "--name", "N"]);
    assert_eq!((name.as_str(), text.as_str(), tags.as_slice()), ("N", "T", &["--text".to_string()][..]));
    // A boolean flag spelled as a value stays a value.
    match parse(&args(&["list", "--tag", "--json"])).unwrap() {
        Parsed::Run(Cmd::List { tag, json, .. }) => assert_eq!((tag.as_deref(), json), (Some("--json"), false)),
        _ => panic!("expected list"),
    }
}

#[test]
fn a_bare_double_dash_ends_the_flags() {
    match parse(&args(&["search", "--json", "--", "--json"])).unwrap() {
        Parsed::Run(Cmd::Search { query, json, .. }) => assert_eq!((query.as_str(), json), ("--json", true)),
        _ => panic!("expected search"),
    }
    match parse(&args(&["search", "--", "--tag"])).unwrap() {
        Parsed::Run(Cmd::Search { query, tag, .. }) => assert_eq!((query.as_str(), tag), ("--tag", None)),
        _ => panic!("expected search"),
    }
    match parse(&args(&["settings", "set", "--yes", "k", "--", "--v"])).unwrap() {
        Parsed::Run(Cmd::SettingsSet { key, value, confirmed }) => assert_eq!((key.as_str(), value.as_str(), confirmed), ("k", "--v", true)),
        _ => panic!("expected settings set"),
    }
    // Without the marker a flag-shaped query is still refused, and a marker with nothing behind it
    // or with a stray extra argument keeps its meaning.
    parse_err(&["search", "--json"]);
    parse_err(&["search", "--"]);
    parse_err(&["search", "q", "--", "extra"]);
    assert!(parse(&args(&["search", "q", "--"])).is_ok());
}

// ---- an old placeholder spelling is upgraded on write ----

#[test]
fn add_and_edit_store_the_new_placeholder_spelling() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["add", "--name", "Old", "--text", "Hi {#{name}#} on {#{/date\\}#}", "--yes", "--json"]);
    assert_eq!(out.code, 0);
    let added = store.prompts.last().unwrap();
    assert_eq!(added.text, "Hi {?name} on {?@date}");
    let out = run_cmd(&mut store, &dir, &["edit", "p1", "--text", "Dear {#{who=you}#}", "--yes"]);
    assert_eq!(out.code, 0);
    let edited = store.prompts.iter().find(|p| p.id == "p1").unwrap();
    assert_eq!(edited.text, "Dear {?who=you}");
}

#[test]
fn copy_refuses_a_confidential_prompt_like_get() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    store.prompts[0].secret = true;
    store.prompts[0].text = "CIPHERTEXT".to_string();
    let id = store.prompts[0].id.clone();
    let out = run_cmd(&mut store, &dir, &["copy", &id]);
    assert_eq!(out.code, 4);
    assert_eq!(run_cmd(&mut store, &dir, &["get", &id]).code, 4);
}

#[test]
fn edit_refuses_new_text_for_a_confidential_prompt() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    store.prompts[0].secret = true;
    store.prompts[0].text = "CIPHERTEXT".to_string();
    let id = store.prompts[0].id.clone();
    let out = run_cmd(&mut store, &dir, &["edit", &id, "--text", "plain", "--yes"]);
    assert_eq!(out.code, 4);
    assert_eq!(store.prompts[0].text, "CIPHERTEXT");
    let out = run_cmd(&mut store, &dir, &["edit", &id, "--name", "Renamed", "--yes"]);
    assert_eq!(out.code, 0);
    assert_eq!(store.prompts[0].name, "Renamed");
}

#[test]
fn edit_refuses_new_notes_for_a_confidential_prompt_and_search_skips_its_sealed_notes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    store.prompts[0].secret = true;
    store.prompts[0].notes = "zzsealednotezz".to_string();
    let id = store.prompts[0].id.clone();
    let out = run_cmd(&mut store, &dir, &["edit", &id, "--notes", "plain note", "--yes"]);
    assert_eq!(out.code, 4, "a note typed here would sit on disk unsealed");
    assert_eq!(store.prompts[0].notes, "zzsealednotezz");
    let by_notes = run_cmd(&mut store, &dir, &["search", "sealednote"]);
    assert!(by_notes.stdout.is_empty(), "the stored notes of a confidential prompt are not searchable");
}

#[test]
fn autostart_and_always_on_top_are_routed_to_the_app_handlers() {
    let set = |key: &str, value: &str, confirmed: bool| Cmd::SettingsSet { key: key.to_string(), value: value.to_string(), confirmed };
    assert_eq!(os_backed_toggle(&set("autostart", "false", true)), Some(("autostart", Ok(false))));
    assert_eq!(os_backed_toggle(&set("alwaysOnTop", "true", true)), Some(("alwaysOnTop", Ok(true))));
    assert_eq!(os_backed_toggle(&set("autostart", "maybe", true)), Some(("autostart", Err(()))));
    // A dry run (no --yes) and every other key take the ordinary path.
    assert_eq!(os_backed_toggle(&set("autostart", "false", false)), None);
    assert_eq!(os_backed_toggle(&set("theme", "dark", true)), None);
}

#[test]
fn settings_set_keeps_the_kind_a_key_already_has() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    store.settings.ui_texts.insert("myText".to_string(), "hello".to_string());
    store.settings.ui_values.insert("myNumber".to_string(), 3.0);
    store.settings.ui_flags.insert("myFlag".to_string(), true);
    // A number-looking or switch-looking value stays text for a text key.
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "myText", "2024", "--yes"]).code, 0);
    assert_eq!(store.settings.ui_texts.get("myText").map(String::as_str), Some("2024"));
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "myText", "true", "--yes"]).code, 0);
    assert_eq!(store.settings.ui_texts.get("myText").map(String::as_str), Some("true"));
    assert!(!store.settings.ui_flags.contains_key("myText") && !store.settings.ui_values.contains_key("myText"));
    // A mismatch is refused and leaves every map alone.
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "myNumber", "true", "--yes"]).code, 4);
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "myFlag", "5", "--yes"]).code, 4);
    assert_eq!(ui_value_stored(&store.settings, "myNumber"), Some(3.0));
    assert_eq!(store.settings.ui_flags.get("myFlag"), Some(&true));
    assert!(!store.settings.ui_flags.contains_key("myNumber") && !store.settings.ui_values.contains_key("myFlag"));
    // The matching kinds still work.
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "myNumber", "4", "--yes"]).code, 0);
    assert_eq!(ui_value_stored(&store.settings, "myNumber"), Some(4.0));
}

// The scope list the help prints, the one the parse error prints and the one valid_scope
// accepts must be the same three words.
#[test]
fn the_backup_restore_scope_texts_match_what_the_parser_accepts() {
    let listed = |text: &str| -> Vec<String> {
        let from = text.find("--scope ").expect("help names the scope flag") + "--scope ".len();
        let to = from + text[from..].find(']').expect("scope list is closed");
        text[from..to].trim_start_matches('[').split('|').map(str::to_string).collect()
    };
    for help in [command_help("backup", None), command_help("backup", Some("restore"))] {
        let scopes = listed(&help);
        assert_eq!(scopes.len(), 3, "{help}");
        for s in &scopes {
            assert!(valid_scope(s).is_ok(), "help lists {s:?}, which the parser refuses");
        }
    }
    let err = parse(&args(&["backup", "restore", "20260101-120000", "--scope", "prompts", "--yes"])).err().expect("prompts is not a scope");
    let advised = err.split("must be ").nth(1).and_then(|r| r.lines().next()).unwrap_or("");
    for word in advised.split([',', ' ']).filter(|w| !w.is_empty() && *w != "or") {
        assert!(valid_scope(word).is_ok(), "the error advises {word:?}, which the parser refuses");
    }
    assert!(parse(&args(&["backup", "restore", "20260101-120000", "--scope", "data", "--yes"])).is_ok());
}

#[test]
fn settings_set_refuses_a_theme_or_language_the_app_does_not_have() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let (theme, language) = (store.settings.theme.clone(), store.settings.language.clone());
    for (key, value) in [("theme", "drak"), ("theme", "custom:gone"), ("language", "german"), ("language", "xx")] {
        assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", key, value, "--yes"]).code, 4, "{key} {value}");
    }
    assert_eq!((store.settings.theme.clone(), store.settings.language.clone()), (theme, language));
    for (key, value) in [("theme", "ocean"), ("theme", "system"), ("language", "ja"), ("language", "en"), ("language", "auto")] {
        assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", key, value, "--yes"]).code, 0, "{key} {value}");
    }
}

#[test]
fn settings_set_language_renames_a_start_page_that_still_has_the_default_name() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    store.settings.views[0].name = crate::home_name("en").to_string();
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "language", "de", "--yes"]).code, 0);
    assert_eq!(store.settings.views[0].name, crate::home_name("de"));
    // A view the user named stays as it is.
    store.settings.views.push(crate::View { id: "v2".into(), name: "Work".into(), ..store.settings.views[0].clone() });
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "language", "en", "--yes"]).code, 0);
    assert_eq!(store.settings.views[0].name, crate::home_name("en"));
    assert_eq!(store.settings.views[1].name, "Work");
}

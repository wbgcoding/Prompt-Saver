use super::*;

#[test]
fn find_var_tokens_finds_a_plain_a_default_and_a_choice_token() {
    let text = "Hi {?name}, order {?item=widget} in {?size|S,M,L} please.";
    let tokens = find_var_tokens(text);
    let bodies: Vec<&str> = tokens.iter().map(|(_, _, b)| b.as_str()).collect();
    assert_eq!(bodies, vec!["name", "item=widget", "size|S,M,L"]);
}

#[test]
fn parse_var_token_splits_name_default_and_options() {
    assert_eq!(parse_var_token("name"), ("name".to_string(), vec![], "".to_string()));
    assert_eq!(parse_var_token("item=widget"), ("item".to_string(), vec![], "widget".to_string()));
    assert_eq!(
        parse_var_token("size|S,M,L"),
        ("size".to_string(), vec!["S".to_string(), "M".to_string(), "L".to_string()], "".to_string())
    );
    assert_eq!(
        parse_var_token("size=M|S,M,L"),
        ("size".to_string(), vec!["S".to_string(), "M".to_string(), "L".to_string()], "M".to_string())
    );
    // A bar with nothing usable after it is a plain variable, whole token as its name.
    assert_eq!(parse_var_token("weird|"), ("weird|".to_string(), vec![], "".to_string()));
}

// The same priority chain the fill-in dialog offers, minus the interactive last
// step: a remembered value beats the text's own default beats blank.
#[test]
fn resolve_static_vars_priority_is_remembered_then_default_then_blank() {
    let remembered: HashMap<String, String> = [("a".to_string(), "from-remembered".to_string())].into_iter().collect();
    // a: remembered AND a default: remembered wins.
    assert_eq!(resolve_static_vars("{?a=from-default}", &remembered), "from-remembered");
    // c: only a default, no remembered value: the default wins.
    assert_eq!(resolve_static_vars("{?c=from-default}", &remembered), "from-default");
    // d: nothing anywhere: blank, never the raw placeholder.
    assert_eq!(resolve_static_vars("{?d}", &remembered), "");
}

#[test]
fn resolve_static_vars_choice_variable_follows_the_same_priority_chain() {
    let remembered: HashMap<String, String> = [("size".to_string(), "M".to_string())].into_iter().collect();
    assert_eq!(resolve_static_vars("{?size|S,M,L}", &remembered), "M", "a remembered pick wins when it is a real option");
    let stale: HashMap<String, String> = [("size".to_string(), "XL".to_string())].into_iter().collect();
    assert_eq!(resolve_static_vars("{?size=L|S,M,L}", &stale), "L", "a remembered value that is no option falls to the text's own default");
    assert_eq!(resolve_static_vars("{?size=S|S,M,L}", &HashMap::new()), "S", "then the text's own default");
    assert_eq!(resolve_static_vars("{?size|S,M,L}", &HashMap::new()), "S", "and finally the first option");
}

#[test]
fn resolve_static_vars_leaves_a_dynamic_name_and_an_unresolved_gap_untouched() {
    let remembered: HashMap<String, String> = HashMap::new();
    // A reserved dynamic name only means something at the moment of copy --
    // a background write has no such moment, so it is left exactly as written.
    assert_eq!(resolve_static_vars("Today is {?@date}.", &remembered), "Today is {?@date}.");
}

#[test]
fn old_exports_without_notes_still_parse() {
    let txt = "### Old\nSome text\n@color #123456\n@tags Work";
    let data = parse_txt(txt);
    assert_eq!(data.prompts[0].text, "Some text");
    assert_eq!(data.prompts[0].color, "#123456");
    assert!(data.prompts[0].notes.is_empty());

    // A CSV row that stops before the notes column.
    let csv = "\"name\";\"text\"\r\n\"Old\";\"Some text\"";
    assert!(parse_csv_data(csv).prompts[0].notes.is_empty());
}

#[test]
fn notes_escaping_survives_backslashes() {
    for raw in ["a\nb", "path C:\\n\\temp", "trailing\\", "\\n literal", ""] {
        assert_eq!(notes_unescape(&notes_escape(raw)), raw, "roundtrip failed for {raw:?}");
    }
}

#[test]
fn sanitize_notes_normalizes_and_bounds() {
    assert_eq!(sanitize_notes("  a\r\nb\r  ").unwrap(), "a\nb");
    assert!(sanitize_notes(&"x".repeat(MAX_NOTES_LEN)).is_ok());
    assert!(sanitize_notes(&"x".repeat(MAX_NOTES_LEN + 1)).is_err());
}

// The whole point of private notes: a note must never reach the clipboard;
// not through a single copy, and not through a chained multi-prompt copy.
#[test]
fn notes_never_reach_the_copied_payload() {
    let mut prompts = sample_prompts();
    prompts[1].notes = "internal only: budget 5000".into();
    for p in &prompts {
        let payload = copy_payload(p);
        assert_eq!(payload, p.text);
        for line in p.notes.lines().filter(|l| !l.trim().is_empty()) {
            assert!(!payload.contains(line), "note leaked into a copy: {line}");
        }
    }
    // The chain concatenates the same payloads, so it inherits the guarantee.
    let chained = prompts.iter().map(copy_payload).collect::<Vec<_>>().join("\n\n");
    for p in &prompts {
        for line in p.notes.lines().filter(|l| !l.trim().is_empty()) {
            assert!(!chained.contains(line), "note leaked into a chain copy: {line}");
        }
    }
}

#[test]
fn tags_are_deduped_case_insensitively_keeping_known_casing() {
    let known = canonical_tags(&sample_prompts()); // "Work", "E-Mail"
    let out = sanitize_tags(
        vec![" work ".into(), "WORK".into(), "".into(), "  ".into(), "New".into()],
        &known,
    )
    .expect("valid tags");
    assert_eq!(out, vec!["Work".to_string(), "New".to_string()]);
    // An unknown tag keeps the casing it was typed with.
    assert_eq!(sanitize_tags(vec!["MiXeD".into()], &HashMap::new()).unwrap(), vec!["MiXeD"]);
}

// One pass over the whole store, so a tag on many prompts stays one operation.
#[test]
fn renaming_a_tag_rewrites_every_prompt_at_once() {
    let mut prompts = sample_prompts(); // p1: ["Work", "E-Mail"], p2: []
    prompts[1].tags = vec!["work".into(), "Draft".into()];
    assert!(rename_tag_in(&mut prompts, "work", "Job"));
    assert_eq!(prompts[0].tags, vec!["Job".to_string(), "E-Mail".to_string()]);
    assert_eq!(prompts[1].tags, vec!["Job".to_string(), "Draft".to_string()]);
    // Renaming onto a tag the prompt already has merges instead of duplicating.
    assert!(rename_tag_in(&mut prompts, "e-mail", "Job"));
    assert_eq!(prompts[0].tags, vec!["Job".to_string()]);
    // A name nobody uses changes nothing, so no save is triggered.
    assert!(!rename_tag_in(&mut prompts, "nothing", "Else"));
}

#[test]
fn deleting_a_tag_clears_it_everywhere() {
    let mut prompts = sample_prompts();
    prompts[1].tags = vec!["WORK".into()];
    assert!(remove_tag_from(&mut prompts, "work"));
    assert_eq!(prompts[0].tags, vec!["E-Mail".to_string()]);
    assert!(prompts[1].tags.is_empty());
    assert!(!remove_tag_from(&mut prompts, "work")); // idempotent
}

// Batch add: a prompt that already carries the tag is left exactly as-is (no
// duplicate, no reorder), and a fresh addition takes the casing the library
// already uses for that tag: same rule the single-prompt editor applies.
#[test]
fn batch_add_tag_skips_prompts_that_already_have_it_and_uses_known_casing() {
    let mut prompts = sample_prompts(); // p1: ["Work", "E-Mail"], p2: []
    let known = canonical_tags(&prompts);
    let ids: std::collections::HashSet<&str> = ["p1", "p2"].into_iter().collect();
    add_tag_to_ids(&mut prompts, &ids, "work", &known).unwrap();
    assert_eq!(prompts[0].tags, vec!["Work".to_string(), "E-Mail".to_string()]);
    assert_eq!(prompts[1].tags, vec!["Work".to_string()]);
}

#[test]
fn batch_add_tag_only_touches_the_given_ids() {
    let mut prompts = sample_prompts();
    let known = canonical_tags(&prompts);
    let ids: std::collections::HashSet<&str> = ["p2"].into_iter().collect();
    add_tag_to_ids(&mut prompts, &ids, "New", &known).unwrap();
    assert_eq!(prompts[0].tags, vec!["Work".to_string(), "E-Mail".to_string()], "unselected prompt must stay untouched");
    assert_eq!(prompts[1].tags, vec!["New".to_string()]);
}

// Removing a tag from a prompt that never had it is not an error, just a no-op
// for that one prompt: mirrors the single-prompt "already has it" rule above.
#[test]
fn batch_remove_tag_ignores_a_prompt_that_never_had_it() {
    let mut prompts = sample_prompts();
    let ids: std::collections::HashSet<&str> = ["p1", "p2"].into_iter().collect();
    remove_tag_from_ids(&mut prompts, &ids, "e-mail");
    assert_eq!(prompts[0].tags, vec!["Work".to_string()]);
    assert!(prompts[1].tags.is_empty());
}

#[test]
fn tag_input_is_validated() {
    let empty = HashMap::new();
    assert!(sanitize_tags(vec!["a".repeat(MAX_TAG_LEN + 1)], &empty).is_err());
    assert!(sanitize_tags(vec!["a,b".into()], &empty).is_err()); // comma = separator
    assert!(sanitize_tags(vec!["a\nb".into()], &empty).is_err()); // breaks the TXT format
    assert!(sanitize_tags(vec!["a".repeat(MAX_TAG_LEN)], &empty).is_ok());
    assert!(valid_tag_name("  ").is_err());
    assert_eq!(valid_tag_name(" Work ").unwrap(), "Work");
    // Colors: empty clears, #rrggbb is normalized, anything else is refused.
    assert_eq!(valid_tag_color("  ").unwrap(), "");
    assert_eq!(valid_tag_color("#AABBCC").unwrap(), "#aabbcc");
    assert!(valid_tag_color("red").is_err());
    assert!(valid_tag_color("#abc").is_err());
}

// The prompt colour (add, edit, batch colour) goes through the same check as the tag colours: a
// value that is not #rrggbb never reaches a CSS property in any window.
#[test]
fn a_prompt_colour_that_is_not_a_hex_triplet_is_refused() {
    for bad in ["url(https://example.invalid/x)", "red; background: url(x)", "#12345g", "#1234567", "rgb(0,0,0)"] {
        assert!(valid_tag_color(bad).is_err(), "{bad} must be refused");
    }
    assert_eq!(valid_tag_color(" #0A1B2C ").unwrap(), "#0a1b2c");
    assert_eq!(valid_tag_color("").unwrap(), "");
}

#[test]
fn custom_theme_input_is_validated() {
    assert!(valid_theme_name("  ").is_err());
    assert_eq!(valid_theme_name("  Night  ").unwrap(), "Night");
    assert!(valid_theme_name(&"a".repeat(MAX_THEME_NAME + 1)).is_err());
    assert!(valid_theme_name("Night\nshift").is_err());
    // A base must be a real built-in; "system" and another custom theme are not,
    // so inheritance can never chain.
    assert_eq!(valid_theme_base(" dark ").unwrap(), "dark");
    assert!(valid_theme_base("system").is_err());
    assert!(valid_theme_base("custom:abc").is_err());
    let mut vars = HashMap::new();
    vars.insert("accent".to_string(), "#AABBCC".to_string());
    vars.insert("bg".to_string(), "  ".to_string()); // empty = not overridden
    let clean = valid_theme_vars(&vars).unwrap();
    assert_eq!(clean.get("accent").unwrap(), "#aabbcc");
    assert!(!clean.contains_key("bg"));
    vars.insert("shadow".to_string(), "#000000".to_string());
    assert!(valid_theme_vars(&vars).is_err()); // not a themable colour token
    let mut bad = HashMap::new();
    bad.insert("accent".to_string(), "red".to_string());
    assert!(valid_theme_vars(&bad).is_err());
}

#[test]
fn custom_theme_resolves_to_its_base() {
    let mut settings = Settings::default();
    settings.custom_themes.push(CustomTheme {
        id: "t1".into(),
        name: "Night".into(),
        base: "dark".into(),
        vars: HashMap::from([("accent".to_string(), "#ff0000".to_string())]),
    });
    settings.theme = "custom:t1".into();
    assert_eq!(theme_base_of(&settings, &settings.theme), "dark");
    // The switch ships on: an untouched install paints its own theme.
    assert_eq!(theme_vars_of(&settings).get("accent").unwrap(), "#ff0000");
    // Switched off, the stored theme stays parked.
    settings.ui_flags.insert("customThemes".into(), false);
    assert!(theme_vars_of(&settings).is_empty());
    settings.ui_flags.insert("customThemes".into(), true);
    assert_eq!(theme_vars_of(&settings).get("accent").unwrap(), "#ff0000");
    // A dangling reference falls back to the system theme instead of breaking.
    settings.theme = "custom:gone".into();
    assert_eq!(theme_base_of(&settings, &settings.theme), "system");
    assert!(theme_vars_of(&settings).is_empty());
    // Built-in preferences pass through untouched.
    assert_eq!(theme_base_of(&settings, "cyberpunk"), "cyberpunk");
}

#[test]
fn custom_theme_limit_is_fixed() {
    assert_eq!(MAX_CUSTOM_THEMES, 8);
}

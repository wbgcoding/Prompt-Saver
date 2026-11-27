use super::*;

#[test]
fn a_kept_font_key_maps_to_itself() {
    for key in FONT_KEYS {
        assert_eq!(canonical_font(key), key);
    }
}

#[test]
fn every_retired_font_maps_to_the_closest_kept_one() {
    let pairs = [
        ("calibri", "system"),
        ("bahnschrift", "system"),
        ("candara", "system"),
        ("corbel", "system"),
        ("tahoma", "verdana"),
        ("trebuchet", "verdana"),
        ("impact", "arial"),
        ("times", "georgia"),
        ("cambria", "georgia"),
        ("garamond", "georgia"),
        ("palatino", "georgia"),
        ("courier", "mono"),
        ("lucida", "mono"),
        ("comic", "script"),
    ];
    for (old, kept) in pairs {
        assert_eq!(canonical_font(old), kept, "{old}");
    }
}

#[test]
fn a_font_written_as_a_display_name_maps_too() {
    assert_eq!(canonical_font("Segoe UI"), "system");
    assert_eq!(canonical_font("Consolas"), "mono");
    assert_eq!(canonical_font("  Times New Roman "), "georgia");
    assert_eq!(canonical_font("Comic Sans MS"), "script");
    assert_eq!(canonical_font("Arial"), "arial");
}

#[test]
fn an_empty_or_unknown_font_comes_back_empty() {
    assert_eq!(canonical_font(""), "");
    assert_eq!(canonical_font("Wingdings"), "");
}

#[test]
fn migrate_moves_a_retired_tile_font_and_resets_an_unknown_one() {
    let mut s = Settings { tile_font: "garamond".into(), ..Settings::default() };
    s.migrate();
    assert_eq!(s.tile_font, "georgia");
    s.tile_font = "Wingdings".into();
    s.migrate();
    assert_eq!(s.tile_font, "system");
    s.tile_font = "mono".into();
    s.migrate();
    assert_eq!(s.tile_font, "mono", "a kept font stays");
}

#[test]
fn migrate_prompts_moves_a_retired_prompt_font() {
    let mut a = test_prompt("a");
    a.font = "tahoma".into();
    let mut b = test_prompt("b");
    b.font = String::new();
    let mut c = test_prompt("c");
    c.font = "script".into();
    let mut list = vec![a, b, c];
    migrate_prompts(&mut list);
    assert_eq!(list[0].font, "verdana");
    assert_eq!(list[1].font, "", "no own font stays unset");
    assert_eq!(list[2].font, "script");
}

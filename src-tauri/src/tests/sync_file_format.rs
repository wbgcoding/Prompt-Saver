// Pure helpers: Markdown sync files, frontmatter and lock text.
use super::*;
use std::time::Duration;
use super::format_helpers_common::*;

// ---- Ids and names ----

#[test]
fn a_sync_id_may_hold_letters_digits_dash_and_underscore() {
    for id in ["a", "abc-DEF_09", "0", "_", "-", "p1"] {
        assert!(sync_safe_id(id), "{id:?} must be accepted");
    }
}

#[test]
fn a_sync_id_is_refused_when_empty_too_long_or_unsafe() {
    assert!(!sync_safe_id(""));
    assert!(sync_safe_id(&"a".repeat(64)));
    assert!(!sync_safe_id(&"a".repeat(65)));
    for id in ["a b", "a.b", "..", "a/b", "a\\b", "a:b", "caf\u{e9}", "a\n", "\u{1f600}", "a*"] {
        assert!(!sync_safe_id(id), "{id:?} must be refused");
    }
}

#[test]
fn a_sync_id_length_counts_bytes_so_multibyte_text_never_fits() {
    // 33 two-byte characters are 66 bytes, but they are refused for the character class anyway.
    assert!(!sync_safe_id(&"\u{e9}".repeat(33)));
}

#[test]
fn a_header_line_loses_its_line_breaks() {
    assert_eq!(md_escape_line("a\nb"), "a b");
    assert_eq!(md_escape_line("a\r\nb"), "a  b");
    assert_eq!(md_escape_line("\r"), " ");
    assert_eq!(md_escape_line(""), "");
    assert_eq!(md_escape_line("plain"), "plain");
}

#[test]
fn a_name_line_is_flattened_and_trimmed() {
    assert_eq!(md_name_line("  Work  "), "Work");
    assert_eq!(md_name_line("Work\n"), "Work");
    assert_eq!(md_name_line("\nWork"), "Work");
    assert_eq!(md_name_line("a\nb"), "a b");
    assert_eq!(md_name_line("   "), "");
    assert_eq!(md_name_line(""), "");
    assert_eq!(md_name_line("in  ner"), "in  ner");
}

#[test]
fn a_clean_name_matches_the_header_name_line() {
    assert_eq!(sync_clean_name(" Work \r\n"), "Work");
    assert_eq!(sync_clean_name("Work"), "Work");
}

// ---- Notes escaping ----

#[test]
fn a_single_line_note_is_written_unchanged() {
    assert_eq!(md_escape_notes(""), None);
    assert_eq!(md_escape_notes("plain"), None);
    assert_eq!(md_escape_notes("path C:\\temp\\new"), None);
}

#[test]
fn a_multi_line_note_is_escaped_with_backslashes_first() {
    assert_eq!(md_escape_notes("a\nb").as_deref(), Some("a\\nb"));
    assert_eq!(md_escape_notes("a\r\nb").as_deref(), Some("a\\r\\nb"));
    assert_eq!(md_escape_notes("\r").as_deref(), Some("\\r"));
    assert_eq!(md_escape_notes("a\\b\nc").as_deref(), Some("a\\\\b\\nc"));
    assert_eq!(md_escape_notes("\n\n").as_deref(), Some("\\n\\n"));
}

#[test]
fn a_note_escape_leaves_unicode_alone() {
    assert_eq!(md_escape_notes("caf\u{e9}\n\u{1f600}").as_deref(), Some("caf\u{e9}\\n\u{1f600}"));
}

#[test]
fn notes_unescape_reads_the_three_known_sequences() {
    assert_eq!(md_unescape_notes("a\\nb"), "a\nb");
    assert_eq!(md_unescape_notes("a\\r\\nb"), "a\r\nb");
    assert_eq!(md_unescape_notes("a\\\\b"), "a\\b");
    assert_eq!(md_unescape_notes(""), "");
}

#[test]
fn notes_unescape_keeps_an_escaped_backslash_before_n_as_two_characters() {
    // "\\n" in the file is a backslash followed by the letter n, not a line break.
    assert_eq!(md_unescape_notes("\\\\n"), "\\n");
}

#[test]
fn notes_unescape_keeps_unknown_sequences_and_a_trailing_backslash() {
    assert_eq!(md_unescape_notes("\\x"), "\\x");
    assert_eq!(md_unescape_notes("tail\\"), "tail\\");
    assert_eq!(md_unescape_notes("\\"), "\\");
    assert_eq!(md_unescape_notes("C:\\temp"), "C:\\temp");
}

#[test]
fn notes_survive_an_escape_and_unescape_round_trip() {
    for note in ["a\nb", "a\r\nb\r\n", "\\n\nreal", "back\\slash\nand more\\", "\n", "\u{e9}\n\u{1f600}\r", "\\\n\\\r\\"] {
        let escaped = md_escape_notes(note).expect("a line break is present");
        assert!(!escaped.contains(['\n', '\r']), "{note:?} still has a raw break");
        assert_eq!(md_unescape_notes(&escaped), note);
    }
}

// ---- Frontmatter ----

#[test]
fn frontmatter_needs_the_opening_line_to_be_exactly_three_dashes() {
    assert!(parse_frontmatter("").is_none());
    assert!(parse_frontmatter("---").is_none());
    assert!(parse_frontmatter("--- \nname: x\n---\n").is_none());
    assert!(parse_frontmatter("\n---\nname: x\n---\n").is_none());
    assert!(parse_frontmatter("----\nname: x\n---\n").is_none());
}

#[test]
fn frontmatter_splits_header_fields_from_the_body() {
    let (fields, body) = parse_frontmatter("---\nname: Hello\ncolor: red\n---\nline1\n\nline2\n").unwrap();
    assert_eq!(fields.get("name").map(String::as_str), Some("Hello"));
    assert_eq!(fields.get("color").map(String::as_str), Some("red"));
    assert_eq!(fields.len(), 2);
    assert_eq!(body, "line1\n\nline2\n");
}

#[test]
fn frontmatter_with_an_empty_body_gives_an_empty_body() {
    let (fields, body) = parse_frontmatter("---\nname: x\n---\n").unwrap();
    assert_eq!(fields.len(), 1);
    assert_eq!(body, "");
    let (_, body) = parse_frontmatter("---\nname: x\n---").unwrap();
    assert_eq!(body, "");
}

#[test]
fn frontmatter_reads_crlf_files_like_lf_files() {
    let (fields, body) = parse_frontmatter("---\r\nname: x\r\ntags: a\r\n---\r\nbody\r\nmore").unwrap();
    assert_eq!(fields.get("name").map(String::as_str), Some("x"));
    assert_eq!(fields.get("tags").map(String::as_str), Some("a"));
    assert_eq!(body, "body\nmore");
}

#[test]
fn frontmatter_ignores_a_leading_byte_order_mark() {
    let (fields, body) = parse_frontmatter("\u{feff}---\nname: x\n---\nb").unwrap();
    assert_eq!(fields.get("name").map(String::as_str), Some("x"));
    assert_eq!(body, "b");
}

#[test]
fn frontmatter_value_keeps_colons_after_the_first() {
    let (fields, _) = parse_frontmatter("---\nname: a: b: c\n---\n").unwrap();
    assert_eq!(fields.get("name").map(String::as_str), Some("a: b: c"));
}

#[test]
fn frontmatter_trims_keys_and_ordinary_values() {
    let (fields, _) = parse_frontmatter("---\n  name  :   spaced   \ncolor:\n---\n").unwrap();
    assert_eq!(fields.get("name").map(String::as_str), Some("spaced"));
    assert_eq!(fields.get("color").map(String::as_str), Some(""));
}

#[test]
fn frontmatter_drops_only_the_one_space_after_the_notes_colon() {
    let (fields, _) = parse_frontmatter("---\nnotes:  two lead and trail  \n---\n").unwrap();
    assert_eq!(fields.get("notes").map(String::as_str), Some(" two lead and trail  "));
    let (fields, _) = parse_frontmatter("---\nnotes:\n---\n").unwrap();
    assert_eq!(fields.get("notes").map(String::as_str), Some(""));
    let (fields, _) = parse_frontmatter("---\nnotes:tight\n---\n").unwrap();
    assert_eq!(fields.get("notes").map(String::as_str), Some("tight"));
}

#[test]
fn frontmatter_skips_header_lines_without_a_colon() {
    let (fields, _) = parse_frontmatter("---\njust words\nname: x\n\n---\nb").unwrap();
    assert_eq!(fields.len(), 1);
    assert_eq!(fields.get("name").map(String::as_str), Some("x"));
}

#[test]
fn frontmatter_later_duplicate_keys_win() {
    let (fields, _) = parse_frontmatter("---\nname: first\nname: second\n---\n").unwrap();
    assert_eq!(fields.get("name").map(String::as_str), Some("second"));
}

#[test]
fn frontmatter_body_may_contain_a_dashed_line_after_the_header_closed() {
    let (_, body) = parse_frontmatter("---\nname: x\n---\none\n---\ntwo").unwrap();
    assert_eq!(body, "one\n---\ntwo");
}

#[test]
fn frontmatter_with_a_closing_line_only_is_an_empty_header() {
    let (fields, body) = parse_frontmatter("---\n---\ntext").unwrap();
    assert!(fields.is_empty());
    assert_eq!(body, "text");
}

#[test]
fn a_file_is_ours_only_with_all_four_header_keys() {
    let all = fields_of(&[("name", "n"), ("color", "c"), ("tags", "t"), ("notes", "")]);
    assert!(md_is_ours(&all));
    for missing in ["name", "color", "tags", "notes"] {
        let mut f = all.clone();
        f.remove(missing);
        assert!(!md_is_ours(&f), "without {missing} it is somebody else's file");
    }
    assert!(!md_is_ours(&HashMap::new()));
}

// ---- Placement header ----

#[test]
fn view_grid_and_cell_are_read_from_the_header() {
    let f = fields_of(&[("view", "Work"), ("grid", "7x3"), ("cell", "2,1")]);
    assert_eq!(sync_parse_view_grid_cell(&f), ("Work", 7, 3, Some([2, 1])));
}

#[test]
fn a_missing_header_gives_empty_view_default_grid_and_no_cell() {
    let f = HashMap::new();
    assert_eq!(sync_parse_view_grid_cell(&f), ("", 5, 4, None));
}

#[test]
fn a_grid_with_spaces_around_the_numbers_still_parses() {
    let f = fields_of(&[("grid", " 3 x 2 ")]);
    let (_, cols, rows, _) = sync_parse_view_grid_cell(&f);
    assert_eq!((cols, rows), (3, 2));
}

#[test]
fn an_unparsable_grid_falls_back_to_the_default_size() {
    for bad in ["", "3", "3x", "x2", "axb", "3x2x1", "-3x2", "3,2", "3X2", "99999999999x2"] {
        let f = fields_of(&[("grid", bad)]);
        let (_, cols, rows, _) = sync_parse_view_grid_cell(&f);
        assert_eq!((cols, rows), (5, 4), "grid {bad:?} must fall back");
    }
}

#[test]
fn a_half_valid_grid_does_not_mix_with_the_default() {
    let f = fields_of(&[("grid", "3xbad")]);
    let (_, cols, rows, _) = sync_parse_view_grid_cell(&f);
    assert_eq!((cols, rows), (5, 4));
}

#[test]
fn a_cell_with_spaces_parses_and_a_bad_cell_is_none() {
    let f = fields_of(&[("cell", " 4 , 0 ")]);
    assert_eq!(sync_parse_view_grid_cell(&f).3, Some([4, 0]));
    for bad in ["", "1", "1,", ",1", "a,b", "-1,2", "1,2,3", "1;2", "1.5,2"] {
        let f = fields_of(&[("cell", bad)]);
        assert_eq!(sync_parse_view_grid_cell(&f).3, None, "cell {bad:?} must not be guessed");
    }
}

#[test]
fn a_bad_cell_does_not_disturb_a_good_grid() {
    let f = fields_of(&[("view", "V"), ("grid", "2x2"), ("cell", "oops")]);
    assert_eq!(sync_parse_view_grid_cell(&f), ("V", 2, 2, None));
}

// ---- Lock text ----

#[test]
fn a_lock_text_with_an_empty_computer_name_is_unreadable() {
    assert_eq!(sync_lock_holder("\n4242\n99\n"), SyncLockHolder::Unreadable);
    assert_eq!(sync_lock_holder("  \n4242\n99\n"), SyncLockHolder::Unreadable);
}

#[test]
fn a_lock_text_with_non_numeric_process_or_time_is_unreadable() {
    assert_eq!(sync_lock_holder("host\nabc\n99\n"), SyncLockHolder::Unreadable);
    assert_eq!(sync_lock_holder("host\n4242\nxyz\n"), SyncLockHolder::Unreadable);
    assert_eq!(sync_lock_holder("host\n-1\n99\n"), SyncLockHolder::Unreadable);
    assert_eq!(sync_lock_holder("host\n4242\n-5\n"), SyncLockHolder::Unreadable);
    assert_eq!(sync_lock_holder("only a name"), SyncLockHolder::Unreadable);
}

#[test]
fn a_lock_text_from_another_computer_is_elsewhere_even_with_crlf() {
    assert_eq!(sync_lock_holder("some-other-box-that-is-not-this\r\n4242\r\n99\r\n"), SyncLockHolder::Elsewhere);
}

#[test]
fn a_lock_text_matches_this_computer_without_regard_to_case() {
    let upper = local_host_name().to_uppercase();
    assert_eq!(sync_lock_holder(&format!("{upper}\n7\n8")), SyncLockHolder::Here { pid: 7, since_ns: 8 });
    let lower = local_host_name().to_lowercase();
    assert_eq!(sync_lock_holder(&format!(" {lower} \r\n 7 \r\n 8 \r\n")), SyncLockHolder::Here { pid: 7, since_ns: 8 });
}

#[test]
fn a_lock_text_takes_a_time_wider_than_thirty_two_bits() {
    let host = local_host_name();
    let big = u64::MAX as u128 + 5;
    assert_eq!(sync_lock_holder(&format!("{host}\n7\n{big}")), SyncLockHolder::Here { pid: 7, since_ns: big });
}

#[test]
fn a_lock_whose_file_is_gone_counts_as_stale() {
    let dir = scratch_dir("fmt2", "lock-gone");
    let lock = dir.join("missing.md.lock");
    assert!(sync_lock_text_is_stale(&lock, "other-box\n1\n2\n"));
    assert!(sync_lock_text_is_stale(&lock, ""));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_young_lock_with_unreadable_text_is_left_alone() {
    let dir = scratch_dir("fmt2", "lock-young-junk");
    let lock = dir.join("a.md.lock");
    fs::write(&lock, "junk").unwrap();
    assert!(!sync_lock_text_is_stale(&lock, "junk"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_old_lock_with_unreadable_text_is_stale() {
    let dir = scratch_dir("fmt2", "lock-old-junk");
    let lock = dir.join("a.md.lock");
    fs::write(&lock, "junk").unwrap();
    md_sync_common::backdate(&lock, Duration::from_secs(SYNC_LOCK_STALE_SECS + 30));
    assert!(sync_lock_text_is_stale(&lock, "junk"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_lock_of_another_computer_outlives_the_short_limit_but_not_the_long_one() {
    let dir = scratch_dir("fmt2", "lock-foreign");
    let lock = dir.join("a.md.lock");
    let text = "some-other-box-that-is-not-this\n1\n2\n";
    fs::write(&lock, text).unwrap();
    md_sync_common::backdate(&lock, Duration::from_secs(SYNC_LOCK_FOREIGN_STALE_SECS - 20));
    assert!(!sync_lock_text_is_stale(&lock, text));
    md_sync_common::backdate(&lock, Duration::from_secs(SYNC_LOCK_FOREIGN_STALE_SECS + 20));
    assert!(sync_lock_text_is_stale(&lock, text));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_lock_path_is_the_file_path_with_a_lock_suffix() {
    assert_eq!(sync_lock_path(Path::new("dir/a.md")), PathBuf::from("dir/a.md.lock"));
    assert_eq!(sync_lock_path(Path::new("a")), PathBuf::from("a.lock"));
}

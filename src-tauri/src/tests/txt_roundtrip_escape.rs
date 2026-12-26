use super::*;
use super::timer_common::*;

#[test]
fn a_body_line_that_looks_like_metadata_survives_the_txt_round_trip() {
    for text in [
        "a\n@file x.js\nb",
        "@tags x",
        "tail\n@color red",
        "x\n@notes hi\n@style a 1",
        r"\@file keeps its backslash",
        "a\n\\\\@file two",
        r"path \\server\share
\begin{x}",
    ] {
        let got = txt_round_trip(text);
        assert_eq!(got.text, text);
        assert_eq!(got.file_path, "");
        assert!(got.tags.is_empty());
        assert_eq!(got.color, "");
    }
}

#[test]
fn a_markdown_rule_inside_a_prompt_survives_the_txt_round_trip() {
    let got = txt_round_trip("x\n\n---\n\ny");
    assert_eq!(got.text, "x\n\n---\n\ny");
    let mut p = test_prompt("q");
    p.text = "x\n\n---\n\ny".to_string();
    let data = parse_txt(&to_txt(&[p, test_prompt("r")]));
    assert_eq!(data.prompts.len(), 2);
}

#[test]
fn a_single_text_holding_the_variant_marker_is_not_split_on_import() {
    let got = txt_round_trip("one\n<!-- next -->\ntwo");
    assert_eq!(got.text, "one\n<!-- next -->\ntwo");
    assert!(got.variants.is_empty());
    let joined = join_variants("one\n<!-- next -->\ntwo", &[]);
    assert_eq!(split_variants(&joined), ("one\n<!-- next -->\ntwo".to_string(), Vec::new()));
}

#[test]
fn real_metadata_still_round_trips_beside_an_escaped_body() {
    let mut p = test_prompt("p");
    p.text = "line\n@file inside".to_string();
    p.file_path = r"C:\docs\a.txt".to_string();
    p.tags = vec!["t1".to_string(), "t2".to_string()];
    p.color = "#112233".to_string();
    let got = parse_txt(&to_txt(&[p])).prompts.remove(0);
    assert_eq!(got.text, "line\n@file inside");
    assert_eq!(got.file_path, r"C:\docs\a.txt");
    assert_eq!(got.tags, vec!["t1".to_string(), "t2".to_string()]);
    assert_eq!(got.color, "#112233");
}

#[test]
fn an_older_txt_export_with_trailing_metadata_still_imports() {
    let got = parse_txt("### Old\nbody line\n@color #abcdef\n@file D:\\x.txt").prompts.remove(0);
    assert_eq!(got.text, "body line");
    assert_eq!(got.color, "#abcdef");
    assert_eq!(got.file_path, r"D:\x.txt");
}

#[test]
fn a_caption_with_a_line_break_survives_the_txt_round_trip() {
    let mut p = test_prompt("p");
    p.text = "the text".to_string();
    p.caption = "a\nb".to_string();
    p.color = "#112233".to_string();
    p.notes = "a note".to_string();
    p.tags = vec!["t1".to_string()];
    let got = parse_txt(&to_txt(&[p])).prompts.remove(0);
    assert_eq!(got.caption, "a b");
    assert_eq!(got.color, "#112233");
    assert_eq!(got.notes, "a note");
    assert_eq!(got.tags, vec!["t1".to_string()]);
    assert_eq!(got.text, "the text");
}

#[test]
fn an_imported_caption_is_kept_on_one_line() {
    let data = parse_import_bytes(br#"[{"name":"n","text":"t","caption":"a\r\nb"}]"#, std::path::Path::new("x.json")).unwrap();
    let mut store = Store { prompts: Vec::new(), trash: Vec::new(), settings: crate::Settings::default(), prompts_locked: false, search_index: Default::default(), written: std::cell::RefCell::new(WrittenRows::new()) };
    assert_eq!(append_imported_prompts(&mut store, data.prompts, &[]), 1);
    assert_eq!(store.prompts[0].caption, "a  b");
}

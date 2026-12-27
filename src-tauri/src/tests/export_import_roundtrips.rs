use super::*;

// Pieces that mean something to one of the file formats, and the line breaks of every system.
const PIECES: [&str; 14] = [
    "", "a", "---", "<!-- next -->", "<!-- \\next -->", "@file x.js", "\\@x", "@tags t", "### h",
    "name: v", "---\nid: x\n---", "\"q\",;", "=1+1", "  indented",
];
const BREAKS: [&str; 3] = ["\n", "\r\n", "\r"];

fn lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn cases() -> Vec<String> {
    let mut out = Vec::new();
    for br in BREAKS {
        for a in PIECES {
            for b in PIECES {
                let body = format!("top\n{a}\n\n{b}\nend\n\n").replace('\n', br);
                out.push(body);
            }
            out.push(format!("top\n\n{a}\n\n").replace('\n', br));
        }
    }
    out
}

fn imported(file: String, name: &str) -> Prompt {
    let data = parse_import_bytes(file.as_bytes(), std::path::Path::new(name)).expect("readable export");
    let mut store = blank_store();
    assert_eq!(append_imported_prompts(&mut store, data.prompts, &[]), 1, "one in, one out: {file:?}");
    store.prompts.remove(0)
}

// A row written before the line breaks were normalised: the export meets the breaks as stored.
#[test]
fn every_export_format_reads_back_every_prompt() {
    for text in cases() {
        let mut p = test_prompt("p");
        p.text = text.clone();
        p.variants = vec![text.clone(), "second".to_string()];
        let want = lf(&text);
        let variant = want.trim().to_string();
        for (name, file) in [("x.txt", to_txt(std::slice::from_ref(&p))), ("x.csv", to_csv(std::slice::from_ref(&p))), ("x.json", to_json(std::slice::from_ref(&p)))] {
            let got = imported(file, name);
            // TXT does not keep trailing line breaks.
            if name == "x.txt" {
                assert_eq!(got.text.trim_end(), want.trim_end(), "{name} {text:?}");
            } else {
                assert_eq!(got.text, want, "{name} {text:?}");
            }
            assert_eq!(got.variants, vec![variant.clone(), "second".to_string()], "{name} {text:?}");
        }
        let md = prompt_to_md(&p, &SyncPlacement::default());
        let got = apply_md_to_prompt(&test_prompt("p"), &md).unwrap_or_else(|| p.clone());
        assert_eq!(got.text.trim_end(), want.trim_end(), "md {text:?}");
        assert_eq!(got.variants, vec![variant, "second".to_string()], "md {text:?}");
    }
}

#[test]
fn a_stored_row_with_windows_breaks_is_known_again_on_import() {
    let mut p = test_prompt("p");
    p.text = "a\r\nb".to_string();
    let mut store = blank_store();
    store.prompts.push(p.clone());
    let data = parse_txt(&to_txt(&[p]));
    assert_eq!(append_imported_prompts(&mut store, data.prompts, &[]), 0);
}

#[test]
fn a_csv_row_without_a_name_is_imported() {
    let mut p = test_prompt("p");
    p.name = String::new();
    p.text = "only a text".to_string();
    let got = imported(to_csv(&[p]), "x.csv");
    assert_eq!((got.name.as_str(), got.text.as_str()), ("", "only a text"));
    // A row with neither is still no prompt.
    assert!(parse_csv_data("name,text\n,\n  , \n").prompts.is_empty());
}

#[test]
fn folder_files_take_old_mac_line_breaks() {
    let item = folder_file_item("n".to_string(), Vec::new(), "a\r<!-- next -->\rb");
    assert_eq!(item.variants, vec!["b".to_string()]);
}

#[test]
fn saved_prompts_keep_one_kind_of_line_break() {
    let src = include_str!("../prompts_crud.rs");
    for name in ["add_prompt", "update_prompt"] {
        assert!(fn_text(src, name).contains("unix_line_breaks"), "{name}");
    }
}

#[test]
fn the_statistics_export_counts_the_days_the_dashboard_counts() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&conn));
    let now = now_secs();
    let today = usage_day(now, 0);
    // One row left in the copy history, four copies in the per-day table.
    db_append_copy(&conn, &CopyEntry { id: "a".to_string(), ts: now }, 100, None).unwrap();
    for _ in 0..3 {
        db_usage_daily_add(&conn, today, "a").unwrap();
    }
    db_usage_daily_add(&conn, today - 13, "a").unwrap();
    db_usage_daily_add(&conn, today - 1, "gone").unwrap();
    let days = export_daily(&conn, 14, 0, &["a"].into());
    assert_eq!(days.len(), 14);
    assert_eq!((days[13].count, days[12].count, days[0].count), (3, 0, 1));
    assert!(fn_text(include_str!("../stats.rs"), "export_stats").contains("export_daily("));
}

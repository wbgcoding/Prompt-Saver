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

fn read_back(file: &str, name: &str) -> Vec<Prompt> {
    let data = parse_import_bytes(file.as_bytes(), std::path::Path::new(name)).expect("readable file");
    let mut store = blank_store();
    append_imported_prompts(&mut store, data.prompts, &[]);
    store.prompts
}

#[test]
fn a_file_with_many_prompts_reads_back_whole_after_an_editor_saved_it() {
    let mut rows = Vec::new();
    for (i, text) in cases().into_iter().step_by(7).enumerate() {
        let mut p = test_prompt(&format!("p{i}"));
        // Every third name repeats and every fifth is missing.
        p.name = if i % 5 == 0 { String::new() } else if i % 3 == 0 { "Same".into() } else { format!("n{i}") };
        p.text = format!("{i} {text}");
        rows.push(p);
    }
    for (name, file) in [("x.txt", to_txt(&rows)), ("x.csv", to_csv(&rows)), ("x.json", to_json(&rows))] {
        let lf_only = file.replace("\r\n", "\n");
        for saved in [file.clone(), format!("\u{feff}{file}"), lf_only.replace('\n', "\r\n"), lf_only] {
            let got = read_back(&saved, name);
            assert_eq!(got.len(), rows.len(), "{name}");
            for (g, p) in got.iter().zip(&rows) {
                assert_eq!(g.name, p.name, "{name}");
                assert_eq!(g.text.trim_end(), lf(&p.text).trim_end(), "{name}");
            }
        }
    }
}

#[test]
fn files_with_old_mac_line_breaks_keep_every_prompt() {
    let rows: Vec<Prompt> = ["one", "two", "three"].iter().map(|n| {
        let mut p = test_prompt(n);
        p.name = n.to_string();
        p.text = format!("{n} first\n{n} second");
        p
    }).collect();
    for (name, file) in [("x.txt", to_txt(&rows)), ("x.csv", to_csv(&rows))] {
        let got = read_back(&file.replace("\r\n", "\n").replace('\n', "\r"), name);
        let texts: Vec<&str> = got.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(texts, ["one first\none second", "two first\ntwo second", "three first\nthree second"], "{name}");
    }
}

#[test]
fn a_csv_row_with_only_an_attachment_is_imported() {
    let mut p = test_prompt("p");
    p.name = String::new();
    p.text = String::new();
    p.file_path = "C:/files/plan.pdf".to_string();
    assert_eq!(imported(to_csv(std::slice::from_ref(&p)), "x.csv").file_path, p.file_path);
    p.file_path = String::new();
    p.image = "data:image/png;base64,AAAA".to_string();
    assert_eq!(imported(to_csv(std::slice::from_ref(&p)), "x.csv").image, p.image);
}

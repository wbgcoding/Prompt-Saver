// Per-round work that used to scale with the whole library: the missing-files snapshot.
use super::*;

fn plain(id: String) -> Prompt {
    let mut p = sync_blank_prompt(id.clone());
    p.name = format!("Prompt {id}");
    p
}

#[test]
fn the_missing_files_snapshot_holds_only_prompts_with_a_path() {
    let mut prompts: Vec<Prompt> = (0..1000).map(|i| plain(format!("m{i:04}"))).collect();
    prompts[10].file_path = r"C:\docs\a.pdf".into();
    prompts[500].icon_path = r"C:\icons\b.gif".into();
    prompts[999].file_path = r"C:\docs\c.pdf".into();
    prompts[999].icon_path = r"C:\icons\c.gif".into();
    let entries = missing_file_entries(&prompts);
    let ids: Vec<&str> = entries.iter().map(|(id, _, _)| id.as_str()).collect();
    assert_eq!(ids, ["m0010", "m0500", "m0999"]);
    assert_eq!(entries[0], ("m0010".to_string(), r"C:\docs\a.pdf".to_string(), String::new()));
    assert_eq!(entries[2].2, r"C:\icons\c.gif");
    // The answer is the one the full snapshot gave: a prompt without a path is never missing.
    let full: Vec<(String, String, String)> = prompts.iter().map(|p| (p.id.clone(), p.file_path.clone(), p.icon_path.clone())).collect();
    let probe = |_: &str| false;
    assert_eq!(missing_ids(entries, &[], probe), missing_ids(full, &[], probe));
}

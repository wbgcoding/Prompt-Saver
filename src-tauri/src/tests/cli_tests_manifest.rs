use super::*;

// ---- `describe` / docs/automation-manifest.json ----

#[test]
fn describe_is_recognized_as_cli_and_parses_with_no_arguments() {
    assert!(looks_like_cli(&args(&["describe"])));
    assert!(matches!(parse(&args(&["describe"])), Ok(Parsed::Run(Cmd::Describe))));
}

#[test]
fn describe_json_is_valid_json_listing_every_manifest_entry_once() {
    let parsed: serde_json::Value = serde_json::from_str(&describe_json()).expect("describe output must be valid JSON");
    let commands = parsed["commands"].as_array().expect("commands must be an array");
    assert_eq!(commands.len(), MANIFEST_ENTRIES.len());
    assert_eq!(parsed["commands"][0]["name"], "list");
    assert!(parsed["exit_codes"]["4"].as_str().unwrap().contains("refused"));
}

// MUTATING_COMMAND_NAMES feeds the manifest and is_mutating() decides the refusal at run time:
// the two lists must agree for every command the manifest names.
#[test]
fn the_manifest_mutating_flag_matches_is_mutating_for_every_entry() {
    for (name, sub) in MANIFEST_ENTRIES {
        let full = match sub {
            Some(s) => format!("{name} {s}"),
            None => (*name).to_string(),
        };
        let extra: &[&str] = match full.as_str() {
            "list" | "version" | "screenshot" | "tag list" | "view list" | "backup create" | "backup list" | "sweep-recordings" | "backfill-media-meta" => &[],
            "get" | "copy" | "delete" | "restore" | "view remove" | "search" | "export" | "import" | "view add" | "edit-image" => &["x"],
            "add" => &["--name", "n", "--text", "t"],
            "edit" => &["x", "--name", "n"],
            "tag add" | "tag remove" => &["x", "t"],
            "backup restore" => &["2024-01-01_00-00-00"],
            "settings get" => &["theme"],
            "settings set" => &["theme", "dark"],
            other => panic!("add sample arguments for the new manifest entry {other:?}"),
        };
        let mut argv = vec![(*name).to_string()];
        if let Some(s) = sub {
            argv.push((*s).to_string());
        }
        argv.extend(extra.iter().map(|s| (*s).to_string()));
        let cmd = match parse(&argv) {
            Ok(Parsed::Run(c)) => c,
            _ => panic!("{argv:?} must parse as a command"),
        };
        let listed = command_manifest().into_iter().find(|c| c.name == full).unwrap().mutating;
        assert_eq!(listed, is_mutating(&cmd), "manifest flag for {full:?} disagrees with is_mutating");
    }
}

// The path docs/gen_automation_doc.py and docs/automation_doc_check.py
// also read (relative to the crate root, two levels up from src-tauri).
fn manifest_fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("docs").join("automation-manifest.json")
}

// A command added to MANIFEST_ENTRIES without regenerating
// docs/automation-manifest.json (and, downstream, docs/automation.md)
// makes this fail immediately, inside the ordinary `cargo test --lib`
// run: nobody has to remember to run the doc check separately.
#[test]
fn automation_manifest_json_matches_the_generated_source() {
    let expected = serde_json::to_value(command_manifest()).unwrap();
    let on_disk = std::fs::read_to_string(manifest_fixture_path()).expect("docs/automation-manifest.json must exist");
    let on_disk: serde_json::Value = serde_json::from_str(&on_disk).expect("docs/automation-manifest.json must be valid JSON");
    assert_eq!(
        on_disk, expected,
        "docs/automation-manifest.json is stale -- regenerate it with \
         `cargo test --lib -- --ignored regenerate_automation_manifest_json`, then rerun \
         `python tests/gen_automation_doc.py`"
    );
}

// Not run by the ordinary suite (`cargo test --lib` skips `#[ignore]`d
// tests): this is the "kleines Werkzeug" half that writes the fixture;
// `tests/gen_automation_doc.py` is the half that turns it into markdown.
#[test]
#[ignore]
fn regenerate_automation_manifest_json() {
    let json = serde_json::to_string_pretty(&command_manifest()).unwrap();
    std::fs::write(manifest_fixture_path(), format!("{json}\n")).expect("failed to write docs/automation-manifest.json");
}

// ---- docs/automation.md's four "Examples" really run, at this same
// cargo-test level, and their shape matches what the doc claims. Each
// test's name matches the doc's own numbered heading. ----

#[test]
fn docs_example_1_add_matches_the_manual() {
    let dir = TempDir::new("docs-ex1");
    let mut store = fixture_store();
    let out = run_cmd(&mut store, dir.path(), &["add", "--name", "Release checklist", "--text", "1. Bump version...", "--tags", "work,release", "--yes", "--json"]);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let body: serde_json::Value = serde_json::from_str(out.stdout.trim()).expect("add --json must print JSON");
    assert!(body["id"].as_str().is_some_and(|id| !id.is_empty()), "add --json must print {{\"id\": \"...\"}} as documented");
    assert_eq!(body.as_object().unwrap().len(), 1, "add --json's object has exactly one field, id");
}

#[test]
fn docs_example_2_search_matches_the_manual() {
    let dir = TempDir::new("docs-ex2");
    let mut store = fixture_store();
    let added = run_cmd(&mut store, dir.path(), &["add", "--name", "Release checklist", "--text", "1. Bump version...", "--tags", "work,release", "--yes", "--json"]);
    let id: String = serde_json::from_str::<serde_json::Value>(added.stdout.trim()).unwrap()["id"].as_str().unwrap().to_string();
    let out = run_cmd(&mut store, dir.path(), &["search", "release", "--tag", "work", "--json"]);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let rows: Vec<serde_json::Value> = serde_json::from_str(out.stdout.trim()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], id);
    assert_eq!(rows[0]["name"], "Release checklist");
    assert_eq!(rows[0]["tags"], serde_json::json!(["work", "release"]));
}

#[test]
fn docs_example_3_fill_a_placeholder_leaves_the_stored_prompt_alone() {
    let dir = TempDir::new("docs-ex3");
    let mut store = fixture_store();
    let added = run_cmd(&mut store, dir.path(), &["add", "--name", "Release checklist", "--text", "Version: {?version}", "--tags", "work", "--yes", "--json"]);
    let id: String = serde_json::from_str::<serde_json::Value>(added.stdout.trim()).unwrap()["id"].as_str().unwrap().to_string();
    let got = run_cmd(&mut store, dir.path(), &["get", &id, "--json"]);
    assert_eq!(got.code, 0);
    let detail: serde_json::Value = serde_json::from_str(got.stdout.trim()).unwrap();
    assert_eq!(detail["text"], "Version: {?version}", "get --json returns the template with its placeholder, as the manual shows");
}

// The copy half of the manual's third example: it writes the real clipboard.
#[test]
#[ignore = "writes the real clipboard; run on the VM with --ignored"]
fn docs_example_3_copy_leaves_the_stored_prompt_alone() {
    let dir = TempDir::new("docs-ex3-copy");
    let mut store = fixture_store();
    let added = run_cmd(&mut store, dir.path(), &["add", "--name", "Release checklist", "--text", "Version: {?version}", "--tags", "work", "--yes", "--json"]);
    let id: String = serde_json::from_str::<serde_json::Value>(added.stdout.trim()).unwrap()["id"].as_str().unwrap().to_string();
    let clip = crate::tests::rotation_settings::CLIPBOARD_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let copied = run_cmd(&mut store, dir.path(), &["copy", &id]);
    drop(clip);
    assert_eq!(copied.code, 0, "stderr: {}", copied.stderr);
    let again = run_cmd(&mut store, dir.path(), &["get", &id, "--json"]);
    let detail2: serde_json::Value = serde_json::from_str(again.stdout.trim()).unwrap();
    assert_eq!(detail2["text"], "Version: {?version}", "copy leaves the stored text as it was");
}

#[test]
fn docs_example_4_backup_create_matches_the_manual() {
    let dir = TempDir::new("docs-ex4");
    let mut conn = db_conn_at(dir.path()).expect("open store");
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &[], &mut written).ok();
    let store = fixture_store();
    let out = cmd_backup_create(&store, dir.path(), Some(10), true);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let body: serde_json::Value = serde_json::from_str(out.stdout.trim()).expect("backup create --json must print JSON");
    assert!(body["name"].as_str().is_some_and(|n| !n.is_empty()), "backup create --json must print {{\"name\": \"...\"}} as documented");
    assert_eq!(body.as_object().unwrap().len(), 1, "backup create --json's object has exactly one field, name");
}

// Taking a flag out of the argument list must not leak a copy of the rest: the
// running app parses a command for every pipe and receiver request. No red
// exists for this as a behaviour (a counting allocator is flaky under parallel
// tests), so the test pins the shape: Args owns a Vec and the leak is gone.
#[test]
fn taking_a_flag_does_not_leak_the_remaining_arguments() {
    let source = include_str!("../cli_grammar.rs");
    let needle = ["Box", "::", "leak"].concat();
    assert!(!source.contains(&needle), "cli_grammar.rs must not leak argument lists");
    let a = Args::new(&args(&["list", "--json", "--tag", "x"]));
    let _owned: &Vec<String> = &a.items;
    let mut a = Args::new(&args(&["--json", "--tag", "x", "rest"]));
    assert!(take_flag(&mut a, "--json"));
    assert_eq!(take_flag_value(&mut a, "--tag").unwrap().as_deref(), Some("x"));
    assert_eq!(a.items, vec!["rest".to_string()]);
}

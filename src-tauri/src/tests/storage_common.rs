use super::*;

pub(super) fn secret_test_store(prompts: Vec<Prompt>) -> Store {
    Store {
        prompts,
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    }
}

pub(super) fn prompts_json(store: &Store) -> String {
    serde_json::to_string(&store.prompts).unwrap()
}

pub(super) fn placement_fixture() -> Store {
    let mut settings = Settings::default();
    settings.migrate();
    settings.views = serde_json::from_value(serde_json::json!([
        {"id": "a", "name": "A", "cols": 4, "rows": 3,
        "members": ["p1", "p2", "p3", "p4", "p5"],
        "layouts": {"4x3": {"p3": [0, 0], "p4": [1, 0], "p5": [3, 0]}}},
        {"id": "b", "name": "B", "cols": 4, "rows": 3,
        "members": ["p3", "p6"],
        "layouts": {"4x3": {"p3": [1, 1], "p6": [0, 0]}}}
    ]))
    .unwrap();
    settings.active_view = "a".into();
    settings.tile_folders = serde_json::from_value(serde_json::json!([
        {"id": "tf", "name": "T", "view_id": "a", "cell": [2, 0], "members": ["p1", "p2"]}
    ]))
    .unwrap();
    settings.float_folders = serde_json::from_value(serde_json::json!([
        {"id": "ff", "name": "F", "members": ["p4", "p5"]}
    ]))
    .unwrap();
    settings.floating.insert("p3".into(), Pos { x: 40, y: 50, screen: String::new() });
    settings.float_scale.insert("p3".into(), 1.5);
    let prompts = ["p1", "p2", "p3", "p4", "p5", "p6"].iter().map(|id| test_prompt(id)).collect();
    Store { prompts, trash: Vec::new(), settings, prompts_locked: false, search_index: Default::default(), written: Default::default() }
}

pub(super) fn view_of<'a>(store: &'a Store, id: &str) -> &'a View {
    store.settings.views.iter().find(|v| v.id == id).unwrap()
}

pub(super) fn edit_state_test_conn() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE edit_state(id TEXT PRIMARY KEY, kind TEXT NOT NULL, target TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, ops TEXT NOT NULL, updated_at INTEGER NOT NULL);",
    )
    .unwrap();
    conn
}

pub(super) fn editor_drafts_test_conn() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE editor_drafts(id TEXT PRIMARY KEY, prompt_id TEXT NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL, variants TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);",
    )
    .unwrap();
    conn
}

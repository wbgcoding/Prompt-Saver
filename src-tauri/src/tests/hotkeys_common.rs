use super::*;

pub(super) fn migrated_with_folder_flags(flags: &[(&str, bool)]) -> Settings {
    let mut s = Settings::default();
    for (k, v) in flags {
        s.ui_flags.insert((*k).into(), *v);
    }
    s.migrate();
    s
}

pub(super) fn test_view(id: &str) -> View {
    View {
        id: id.to_string(),
        name: id.to_uppercase(),
        cols: default_cols(),
        rows: default_rows(),
        layouts: HashMap::new(),
        color: String::new(),
        members: Vec::new(),
        sync_ids: Vec::new(),
    }
}

pub(super) fn test_tile_folder(id: &str, view_id: &str, cell: [u32; 2], members: &[&str]) -> TileFolder {
    TileFolder {
        id: id.to_string(),
        name: String::new(),
        color: String::new(),
        view_id: view_id.to_string(),
        cell,
        members: members.iter().map(|s| s.to_string()).collect(),
    }
}

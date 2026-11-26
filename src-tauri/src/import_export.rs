use super::*;

// ---------- Import / export ----------

#[path = "import_export_text.rs"]
mod text;
pub(crate) use text::*;

#[path = "import_export_export.rs"]
mod export;
pub(crate) use export::*;
pub(crate) use export::{pick_export_file, __cmd__pick_export_file, __tauri_command_name_pick_export_file};
pub(crate) use export::{export_prompts, __cmd__export_prompts, __tauri_command_name_export_prompts};

#[path = "import_export_parse.rs"]
mod parse;
pub(crate) use parse::*;

#[path = "import_export_import.rs"]
mod import;
pub(crate) use import::*;
pub(crate) use import::{preview_import, __cmd__preview_import, __tauri_command_name_preview_import};
pub(crate) use import::{import_prompts, __cmd__import_prompts, __tauri_command_name_import_prompts};

#[path = "import_export_folder.rs"]
mod folder;
#[allow(unused_imports)]
pub(crate) use folder::*;
pub(crate) use folder::{preview_import_folder, __cmd__preview_import_folder, __tauri_command_name_preview_import_folder};
pub(crate) use folder::{import_folder_files, __cmd__import_folder_files, __tauri_command_name_import_folder_files};

// Full backup: prompts + settings as one JSON file ("export/import everything").
#[derive(Serialize, Deserialize)]
pub(crate) struct Backup {
    pub(crate) prompts: Vec<Prompt>,
    pub(crate) settings: Settings,
}

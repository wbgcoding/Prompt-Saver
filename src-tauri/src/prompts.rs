use super::*;

// Prompt commands and the helpers around them, one part per responsibility.

// Each command and its generated macros are re-exported by name: a glob cannot carry them,
// and the handler list in lib.rs names commands as `prompts::<command>`.

#[path = "prompts_crud.rs"]
mod crud;
pub(crate) use crud::*;
pub(crate) use crud::{
    get_prompt, __cmd__get_prompt, __tauri_command_name_get_prompt,
    add_prompt, __cmd__add_prompt, __tauri_command_name_add_prompt,
    update_prompt, __cmd__update_prompt, __tauri_command_name_update_prompt,
};

#[path = "prompts_view.rs"]
mod view;
pub(crate) use view::*;

#[path = "prompts_files.rs"]
mod files;
pub(crate) use files::*;

#[path = "prompts_rec_sweep.rs"]
mod rec_sweep;
pub(crate) use rec_sweep::*;
pub(crate) use rec_sweep::{
    take_recording_sweep_notice, __cmd__take_recording_sweep_notice, __tauri_command_name_take_recording_sweep_notice,
    sweep_discarded_recordings_now, __cmd__sweep_discarded_recordings_now, __tauri_command_name_sweep_discarded_recordings_now,
    set_pending_recording, __cmd__set_pending_recording, __tauri_command_name_set_pending_recording,
    release_recording_take, __cmd__release_recording_take, __tauri_command_name_release_recording_take,
    set_editor_recording, __cmd__set_editor_recording, __tauri_command_name_set_editor_recording,
};
#[cfg(test)]
pub(crate) use rec_sweep::{release_take, show_pending_take};

#[path = "prompts_examples.rs"]
mod examples;
// Only the unit tests reach the helpers by glob; the commands are re-exported by name below.
#[cfg(test)]
pub(crate) use examples::*;
pub(crate) use examples::{
    seed_example_prompts, __cmd__seed_example_prompts, __tauri_command_name_seed_example_prompts,
    dismiss_example_prompts, __cmd__dismiss_example_prompts, __tauri_command_name_dismiss_example_prompts,
    example_prompts_pending, __cmd__example_prompts_pending, __tauri_command_name_example_prompts_pending,
};

#[path = "prompts_versions.rs"]
mod versions;
#[cfg(test)]
pub(crate) use versions::*;
pub(crate) use versions::{
    list_versions, __cmd__list_versions, __tauri_command_name_list_versions,
    last_edited_map, __cmd__last_edited_map, __tauri_command_name_last_edited_map,
    restore_version, __cmd__restore_version, __tauri_command_name_restore_version,
    restore_version_as_new, __cmd__restore_version_as_new, __tauri_command_name_restore_version_as_new,
};

#[path = "prompts_batch.rs"]
mod batch;
pub(crate) use batch::*;
pub(crate) use batch::{
    set_favorite, __cmd__set_favorite, __tauri_command_name_set_favorite,
    delete_prompt, __cmd__delete_prompt, __tauri_command_name_delete_prompt,
    batch_prompts, __cmd__batch_prompts, __tauri_command_name_batch_prompts,
};

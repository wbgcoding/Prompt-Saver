use super::*;
use crate::scheduler::Scheduler;
use std::time::Instant;

// The text-recognition epoch is one global counter: tests that read it or bump it run one
// at a time, or a parallel bump makes a pass look stale.
pub(super) static OCR_EPOCH_TEST_LOCK: Mutex<()> = Mutex::new(());

// The video editor lives in several part files; source-text checks read them as one text.
fn video_editor_source() -> String {
    [
        include_str!("../video_editor_probe.rs"),
        include_str!("../video_editor_mux.rs"),
        include_str!("../video_editor_frames.rs"),
        include_str!("../video_editor_export_guard.rs"),
        include_str!("../video_editor_export.rs"),
        include_str!("../video_editor_batch.rs"),
        include_str!("../video_editor_encode.rs"),
        include_str!("../video_editor_window.rs"),
    ]
    .concat()
    .replace("\r\n", "\n")
}

// The floating windows live in several part files; source-text checks read them as one text.
fn floating_source() -> String {
    [
        include_str!("../floating_basics.rs"),
        include_str!("../floating_reveal.rs"),
        include_str!("../floating_windows.rs"),
        include_str!("../floating_layout.rs"),
        include_str!("../floating_state.rs"),
        include_str!("../floating_sync.rs"),
        include_str!("../floating_resize.rs"),
        include_str!("../floating_capture.rs"),
    ]
    .concat()
    .replace("\r\n", "\n")
}

// Import and export live in several part files; source-text checks read them as one text.
fn import_export_source() -> String {
    [
        include_str!("../import_export_text.rs"),
        include_str!("../import_export_export.rs"),
        include_str!("../import_export_parse.rs"),
        include_str!("../import_export_import.rs"),
        include_str!("../import_export_folder.rs"),
    ]
    .concat()
    .replace("\r\n", "\n")
}

// Prompts and the vault live in several part files; source-text checks read them as one text.
fn prompts_source() -> String {
    [
        include_str!("../prompts_crud.rs"),
        include_str!("../prompts_view.rs"),
        include_str!("../prompts_files.rs"),
        include_str!("../prompts_rec_sweep.rs"),
        include_str!("../prompts_examples.rs"),
        include_str!("../prompts_versions.rs"),
        include_str!("../prompts_batch.rs"),
    ]
    .concat()
    .replace("\r\n", "\n")
}

fn vault_source() -> String {
    [
        include_str!("../vault_backup.rs"),
        include_str!("../vault_secret.rs"),
        include_str!("../vault_session.rs"),
        include_str!("../vault_unlock.rs"),
        include_str!("../vault_export.rs"),
        include_str!("../vault_import.rs"),
    ]
    .concat()
    .replace("\r\n", "\n")
}

mod shots;
mod asset_scope;
mod ffmpeg_jobs;
mod rec_conversion;
mod video;
mod video_graph;
mod recording_audio;
mod prompts_voice;
mod search_index;
mod md_sync_1;
mod md_sync_2;
mod md_sync_multi;
mod storage_1;
mod storage_2;
mod app_state;
mod text_scale_tests;
mod diff_writes;
mod backup_dir;
mod data_lock;
mod cli_tests;
mod command_threads;
#[cfg(windows)]
mod keylog_tests;
mod backup_import_1;
mod backup_import_2;
mod copy_html;
mod rotation_settings;
mod hotkeys_1;
mod hotkeys_2;
mod tray_pills;
mod media_manager;
mod timer;
mod placeholders;
mod fonts_tests;
#[cfg(windows)]
mod win_windows;
mod http_client;
mod data_dir_cleanup;
mod store_tests;
mod db_migrations;
mod store_persist;
mod trash_tests;
mod paths_tests;
mod vault_tests;
mod vault_recovery;
mod vault_kdf;
mod vault_renewal;
mod vault_changes;
mod vault_reauth;
mod parallel_tests;
#[cfg(windows)]
mod registry_tests;
mod crypto_fixtures;
mod media_files_tests;
mod video_editor_tests;
mod views_tests;
mod clipwatch_tests;
mod logging_tests;
mod stats_tests;
mod stop_tone;
mod update_tests;
mod os_integration;
mod float_resize;
mod clipboard_image;
mod format_helpers;
mod format_helpers_2;
mod util_helpers;
mod util_helpers_2;
mod util_helpers_3;
mod whisper;
mod whisper_engine;
mod whisper_eval;

#[allow(unused_imports)]
pub(super) use shots::*;
#[allow(unused_imports)]
pub(super) use ffmpeg_jobs::*;
#[allow(unused_imports)]
pub(super) use rec_conversion::*;
#[allow(unused_imports)]
pub(super) use video::*;
#[allow(unused_imports)]
pub(super) use recording_audio::*;
#[allow(unused_imports)]
pub(super) use prompts_voice::*;
#[allow(unused_imports)]
pub(super) use md_sync_1::*;
#[allow(unused_imports)]
pub(super) use md_sync_2::*;
#[allow(unused_imports)]
pub(super) use md_sync_multi::*;
#[allow(unused_imports)]
pub(super) use storage_1::*;
#[allow(unused_imports)]
pub(super) use storage_2::*;
#[allow(unused_imports)]
pub(super) use diff_writes::*;
#[allow(unused_imports)]
pub(super) use data_lock::*;
#[allow(unused_imports)]
pub(super) use backup_import_1::*;
#[allow(unused_imports)]
pub(super) use backup_import_2::*;
#[allow(unused_imports)]
pub(super) use rotation_settings::*;
#[allow(unused_imports)]
pub(super) use hotkeys_1::*;
#[allow(unused_imports)]
pub(super) use hotkeys_2::*;
#[allow(unused_imports)]
pub(super) use tray_pills::*;
#[allow(unused_imports)]
pub(super) use media_manager::*;
#[allow(unused_imports)]
pub(super) use timer::*;
#[allow(unused_imports)]
pub(super) use placeholders::*;
#[allow(unused_imports)]
pub(super) use data_dir_cleanup::*;
#[cfg(windows)]
#[allow(unused_imports)]
pub(super) use win_windows::*;
#[allow(unused_imports)]
pub(super) use store_tests::*;
#[allow(unused_imports)]
pub(super) use trash_tests::*;
#[allow(unused_imports)]
pub(super) use paths_tests::*;
#[allow(unused_imports)]
pub(super) use vault_tests::*;
#[allow(unused_imports)]
pub(super) use media_files_tests::*;
#[allow(unused_imports)]
pub(super) use video_editor_tests::*;
#[allow(unused_imports)]
pub(super) use views_tests::*;
#[allow(unused_imports)]
pub(super) use clipwatch_tests::*;
#[allow(unused_imports)]
pub(super) use logging_tests::*;
#[allow(unused_imports)]
pub(super) use stats_tests::*;
#[allow(unused_imports)]
pub(super) use update_tests::*;
#[allow(unused_imports)]
pub(super) use os_integration::*;

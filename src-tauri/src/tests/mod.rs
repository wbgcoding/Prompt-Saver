use super::*;
use crate::scheduler::Scheduler;
use std::time::Instant;

// The text-recognition epoch is one global counter: tests that read it or bump it run one
// at a time, or a parallel bump makes a pass look stale.
pub(super) static OCR_EPOCH_TEST_LOCK: Mutex<()> = Mutex::new(());

// The export generation counter is global: a test that reserves a generation or cancels every
// running export holds this lock for its whole body, or a parallel test's cancel or reservation
// ends its export early.
pub(super) static EXPORT_GEN_TEST_LOCK: Mutex<()> = Mutex::new(());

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
        include_str!("../floating_display.rs"),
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

mod common;
mod shots;
mod capture_fixes;
mod asset_scope;
mod ffmpeg_jobs;
mod rec_conversion;
mod video_common;
mod media_kind_probe;
mod media_meta_export;
mod video_overlay_export;
mod video_export_cancel_batch;
mod export_gen_lock;
mod source_scan;
mod temp_dir_names;
mod video_graph;
mod recording_audio_common;
mod rec_state_limits;
mod audio_convert_mix;
mod rec_audio_real;
mod frame_canvas_ops;
mod export_paths_names;
mod restore_unreadable;
mod rec_start_stop_guards;
mod window_show_state;
mod prompts_voice_common;
mod slim_prompt_takeover;
mod ocr_text_helpers;
mod voice_dictation;
mod mic_choice;
mod language_pack_elevation;
mod image_text_search;
mod first_run_defaults;
mod pick_history_failed_writes;
mod search_index;
mod md_sync_common;
mod md_sync_placement;
mod md_sync_crash_media;
mod md_sync_sweep_conflicts;
mod md_sync_poll_decode;
mod md_sync_folder_ops;
mod pins_and_seals;
mod temp_sweeps_video_folder;
mod prompt_writes_misc;
mod md_sync_multi_common;
mod md_sync_two_copies;
mod md_sync_lock_file;
mod md_sync_names_views;
mod md_sync_restarts_markers;
mod md_sync_failed_io;
mod md_sync_data_loss;
mod storage_common;
mod folder_import_scan;
mod storage_stats_discard;
mod folder_pickers_grants;
mod recording_sweeps;
mod backup_retention_crypto;
mod confidential_secrets;
mod settings_reset_ocr;
mod fix_pins;
mod edit_state_drafts;
mod trash_placement;
mod app_state;
mod text_scale_tests;
mod diff_writes_common;
mod diff_writes_sealing;
mod diff_writes_delta_map;
mod crash_log_scrub;
mod log_rotation_strip;
mod backup_pack_rotation;
mod startup_registry_two_state;
mod db_load_flags_checks;
mod backup_dir;
mod backup_places;
mod data_lock_common;
mod data_dir_lock;
mod row_diff_writes;
mod row_change_writes;
mod change_save_paths;
mod prompt_command_effects;
mod store_load_hash;
mod md_sync_scan_listing;
mod perf_snapshots;
mod md_sync_write_listing;
mod store_row_signature;
mod perf_store_bench;
mod perf_prompt_commands;
mod store_rowkey;
mod data_folder_move;
mod demo_mode;
mod instance_detection;
mod read_only_gate;
mod fallback_files;
mod cli_tests;
mod command_threads;
#[cfg(windows)]
mod keylog_common;
#[cfg(windows)]
mod keylog_capture_gaps;
#[cfg(windows)]
mod keylog_control_stalls;
#[cfg(windows)]
mod keylog_clock_ledger;
mod backup_import_common;
mod restore_selective;
mod similar_prompts;
mod import_all_scope;
mod import_denied_keys;
mod import_vault_atomic;
mod copy_log_journal;
mod import_formats_misc;
mod copy_html;
mod rotation_settings;
mod hotkeys_common;
mod hotkeys_prompt;
mod settings_load_prune;
mod clip_history_writes;
mod export_import_roundtrips;
mod export_roundtrip_formats;
mod stats_tool_usage;
mod vars_tags_notes_themes;
mod views_layout;
mod float_spots_tiles;
mod tray_pills_common;
mod tray_menu;
mod pill_folders;
mod color_picker_loupe;
mod media_manager;
mod timer_common;
mod timer_thread;
mod release_notes_startup;
mod view_folder_cells;
mod staged_restore_files;
mod txt_roundtrip_escape;
mod snip_overlay_float;
mod defaults_and_cli_writes;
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
mod take_keep;
mod takeover_media;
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
mod format_helpers_common;
mod sync_file_format;
mod filter_graph;
mod cli_arg_checks;
mod backup_dates_retention;
mod util_helpers;
mod util_helpers_2;
mod util_helpers_3;
mod webview_profiles;
mod whisper;
mod whisper_engine;
mod whisper_eval;
#[cfg(feature = "whisper")]
mod whisper_gpu;
mod whisper_custom;
mod whisper_host;
mod whisper_keep;
mod whisper_move;
mod whisper_noise;
mod whisper_pool;
mod whisper_prehash;
mod whisper_preload;
mod whisper_progress;
mod whisper_queue;
mod whisper_vram;

#[allow(unused_imports)]
pub(super) use shots::*;
#[allow(unused_imports)]
pub(super) use ffmpeg_jobs::*;
#[allow(unused_imports)]
pub(super) use rec_conversion::*;
#[allow(unused_imports)]
pub(super) use rotation_settings::*;
#[allow(unused_imports)]
pub(super) use media_manager::*;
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
#[allow(unused_imports)]
pub(super) use hotkeys_common::*;
#[allow(unused_imports)]
pub(super) use md_sync_multi_common::*;
#[allow(unused_imports)]
pub(super) use md_sync_common::*;
#[allow(unused_imports)]
pub(super) use backup_import_common::*;
#[allow(unused_imports)]
pub(super) use storage_common::*;
#[allow(unused_imports)]
pub(super) use prompts_voice_common::*;
#[allow(unused_imports)]
pub(super) use data_lock_common::*;
#[allow(unused_imports)]
pub(super) use video_common::*;
#[allow(unused_imports)]
pub(super) use recording_audio_common::*;
#[allow(unused_imports)]
pub(super) use timer_common::*;
#[allow(unused_imports)]
pub(super) use tray_pills_common::*;
#[allow(unused_imports)]
pub(super) use diff_writes_common::*;
#[allow(unused_imports)]
pub(super) use common::*;

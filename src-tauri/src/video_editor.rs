use super::*;

// Video editor: probe, mux, filmstrip, waveform and still-frame helpers are read-only or
// one-shot commands the editor calls while a recording is open. export_video is the one
// additional ffmpeg entry point beyond convert_recording, sharing run_ffmpeg_to_staged so
// there is a single argument-building, progress and cancel implementation.

#[path = "video_editor_probe.rs"]
mod probe;
pub(crate) use probe::*;
pub(crate) use probe::{windows_fonts_dir, __cmd__windows_fonts_dir, __tauri_command_name_windows_fonts_dir};
pub(crate) use probe::{probe_recording, __cmd__probe_recording, __tauri_command_name_probe_recording};
pub(crate) use probe::{probe_extra_video_source, __cmd__probe_extra_video_source, __tauri_command_name_probe_extra_video_source};
#[cfg(windows)]
pub(crate) use probe::{read_key_sidecar, __cmd__read_key_sidecar, __tauri_command_name_read_key_sidecar};
pub(crate) use probe::{backfill_media_meta, __cmd__backfill_media_meta, __tauri_command_name_backfill_media_meta};

#[path = "video_editor_mux.rs"]
mod mux;
#[allow(unused_imports)]
pub(crate) use mux::*;
pub(crate) use mux::{mux_mic_track, __cmd__mux_mic_track, __tauri_command_name_mux_mic_track};

#[path = "video_editor_frames.rs"]
mod frames;
pub(crate) use frames::*;
pub(crate) use frames::{generate_filmstrip, __cmd__generate_filmstrip, __tauri_command_name_generate_filmstrip};
pub(crate) use frames::{generate_waveform_peaks, __cmd__generate_waveform_peaks, __tauri_command_name_generate_waveform_peaks};
pub(crate) use frames::{extract_still_frame, __cmd__extract_still_frame, __tauri_command_name_extract_still_frame};

#[path = "video_editor_export_guard.rs"]
mod export_guard;
pub(crate) use export_guard::*;
pub(crate) use export_guard::{reveal_export_output, __cmd__reveal_export_output, __tauri_command_name_reveal_export_output};
pub(crate) use export_guard::{open_export_output, __cmd__open_export_output, __tauri_command_name_open_export_output};
pub(crate) use export_guard::{cancel_export, __cmd__cancel_export, __tauri_command_name_cancel_export};
pub(crate) use export_guard::{clear_export_cancel, __cmd__clear_export_cancel, __tauri_command_name_clear_export_cancel};
pub(crate) use export_guard::{cancel_export_job, __cmd__cancel_export_job, __tauri_command_name_cancel_export_job};

#[path = "video_editor_export.rs"]
mod export;
pub(crate) use export::*;
pub(crate) use export::{export_video, __cmd__export_video, __tauri_command_name_export_video};

#[path = "video_editor_batch.rs"]
mod batch;
#[allow(unused_imports)]
pub(crate) use batch::*;
pub(crate) use batch::{export_recordings_batch, __cmd__export_recordings_batch, __tauri_command_name_export_recordings_batch};

#[path = "video_editor_encode.rs"]
mod encode;
pub(crate) use encode::*;
pub(crate) use encode::{estimate_export_size, __cmd__estimate_export_size, __tauri_command_name_estimate_export_size};

#[path = "video_editor_window.rs"]
mod window;
pub(crate) use window::*;
pub(crate) use window::{video_editor_load_ack, __cmd__video_editor_load_ack, __tauri_command_name_video_editor_load_ack};
pub(crate) use window::{video_editor_close_ack, __cmd__video_editor_close_ack, __tauri_command_name_video_editor_close_ack};
pub(crate) use window::{video_editor_add_tile, __cmd__video_editor_add_tile, __tauri_command_name_video_editor_add_tile};
pub(crate) use window::{open_video_editor, __cmd__open_video_editor, __tauri_command_name_open_video_editor};

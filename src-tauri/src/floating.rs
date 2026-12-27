use super::*;

// ---------- Floating windows ----------

#[path = "floating_basics.rs"]
mod basics;
pub(crate) use basics::*;

#[path = "floating_reveal.rs"]
mod reveal;
pub(crate) use reveal::*;

#[path = "floating_windows.rs"]
mod windows;
pub(crate) use windows::*;

#[path = "floating_layout.rs"]
mod layout;
pub(crate) use layout::*;

#[path = "floating_state.rs"]
mod state;
pub(crate) use state::*;
pub(crate) use state::{is_float_parked, __cmd__is_float_parked, __tauri_command_name_is_float_parked};

#[path = "floating_sync.rs"]
mod sync;
pub(crate) use sync::*;
pub(crate) use sync::{float_recall, __cmd__float_recall, __tauri_command_name_float_recall};
pub(crate) use sync::{hide_float_for_now, __cmd__hide_float_for_now, __tauri_command_name_hide_float_for_now};
pub(crate) use sync::{toggle_floating, __cmd__toggle_floating, __tauri_command_name_toggle_floating};

#[path = "floating_resize.rs"]
mod resize;
pub(crate) use resize::*;
pub(crate) use resize::{set_float_scale, __cmd__set_float_scale, __tauri_command_name_set_float_scale};
pub(crate) use resize::{set_video_prefs, __cmd__set_video_prefs, __tauri_command_name_set_video_prefs};
pub(crate) use resize::{resize_float_pill, __cmd__resize_float_pill, __tauri_command_name_resize_float_pill};
pub(crate) use resize::{resize_float_media, __cmd__resize_float_media, __tauri_command_name_resize_float_media};
pub(crate) use resize::{set_float_bounds, __cmd__set_float_bounds, __tauri_command_name_set_float_bounds};
pub(crate) use resize::{float_resize_start, __cmd__float_resize_start, __tauri_command_name_float_resize_start};
pub(crate) use resize::{float_resize_move, __cmd__float_resize_move, __tauri_command_name_float_resize_move};
pub(crate) use resize::{float_resize_end, __cmd__float_resize_end, __tauri_command_name_float_resize_end};

#[path = "floating_display.rs"]
mod display;
pub(crate) use display::*;

#[path = "floating_capture.rs"]
mod capture;
pub(crate) use capture::*;

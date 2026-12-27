// Command line: `prompt-saver <command> ...`. A launch whose first argument names one of the
// commands below never opens a window. If the app is already running, the launch hands its
// arguments to that instance over a named pipe and prints the answer; otherwise it opens the
// store itself, runs the command alone, prints the result and exits. Either way only one
// process touches the database at a time.
//
// Layout: `parse()` turns argv into a `Cmd`; `exec()` is the pure core that runs a `Cmd`
// against a `Store` in memory (shared by the standalone path and the running instance, so
// they cannot drift apart); `run_standalone()` and `run_in_process_deferred()` are the two thin
// callers that load and persist the store around it; the pipe framing and the launch-side
// dispatcher sit at the top.

use crate::{
    acquire_data_dir_lock, append_crash_log, append_imported_prompts, backup_db_file, canonical_tags,
    data_dir, data_dir_headless, db_add_version, db_conn_at, db_load, db_load_trash,
    db_write_prompts, db_write_prompts_and_trash, db_write_settings, do_backup_at, gen_id,
    gfs_from_settings, history_cap, history_enabled, list_backups_impl_at, lock, migrate_prompts, parse_import_bytes,
    parse_ui_text_map, read_file_capped, resolved_for_export, restore_selective, sanitize_notes,
    sanitize_tags, show_main, stage_restorable_backup, tag_key, to_csv, to_json, to_txt,
    unix_line_breaks, upgrade_placeholders, valid_backup_name, valid_scope, valid_tag_color, valid_tag_name, Db, Prompt,
    Store, WrittenRows, MAX_IMPORT_BYTES, ui_value, ui_value_stored,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};

#[path = "cli_callers.rs"]
mod callers;
pub(crate) use callers::*;

#[path = "cli_launch.rs"]
mod launch;
pub(crate) use launch::*;

#[path = "cli_turn.rs"]
mod turn;
pub(crate) use turn::*;

#[path = "cli_pipe.rs"]
mod pipe;
pub(crate) use pipe::*;

#[path = "cli_handshake.rs"]
mod handshake;
pub(crate) use handshake::*;

#[path = "cli_grammar.rs"]
mod grammar;
pub(crate) use grammar::*;

#[path = "cli_commands.rs"]
mod commands;
use commands::*;

#[path = "cli_help.rs"]
mod help;
#[cfg(not(test))]
use help::{command_help, describe_json, top_level_help};

#[cfg(test)]
pub(crate) use commands::{
    clear_ocr_text_after_restore, cmd_backfill_media_meta, cmd_backup_create, cmd_backup_list, copy_source,
    confirmed_of, dry_run_description, exec, is_mutating, restore_backup_standalone,
    writes_data_folder, Outcome,
};
#[cfg(test)]
pub(crate) use help::{
    command_help, command_manifest, describe_json, top_level_help, MANIFEST_ENTRIES,
};

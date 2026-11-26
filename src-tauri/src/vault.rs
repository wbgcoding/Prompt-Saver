use super::*;

// Backups and the confidential-entry vault, one part per responsibility.

// Each command and its generated macros are re-exported by name: a glob cannot carry them,
// and the handler list in lib.rs names commands as `vault::<command>`.

#[path = "vault_backup.rs"]
mod backup;
pub(crate) use backup::*;

#[path = "vault_secret.rs"]
mod secret;
pub(crate) use secret::*;

#[path = "vault_session.rs"]
mod session;
pub(crate) use session::*;
pub(crate) use session::{
    secret_vault_status, __cmd__secret_vault_status, __tauri_command_name_secret_vault_status,
};

#[path = "vault_unlock.rs"]
mod unlock;
pub(crate) use unlock::*;
pub(crate) use unlock::{
    secret_vault_unlock, __cmd__secret_vault_unlock, __tauri_command_name_secret_vault_unlock,
    secret_recovery_save, __cmd__secret_recovery_save, __tauri_command_name_secret_recovery_save,
    secret_recovery_offered, __cmd__secret_recovery_offered, __tauri_command_name_secret_recovery_offered,
    secret_recovery_unlock, __cmd__secret_recovery_unlock, __tauri_command_name_secret_recovery_unlock,
    set_prompt_secret, __cmd__set_prompt_secret, __tauri_command_name_set_prompt_secret,
};

#[path = "vault_export.rs"]
mod export;
pub(crate) use export::*;
pub(crate) use export::{
    set_backup_password, __cmd__set_backup_password, __tauri_command_name_set_backup_password,
    has_backup_password, __cmd__has_backup_password, __tauri_command_name_has_backup_password,
    export_all, __cmd__export_all, __tauri_command_name_export_all,
    pick_backup_file, __cmd__pick_backup_file, __tauri_command_name_pick_backup_file,
    export_settings_only, __cmd__export_settings_only, __tauri_command_name_export_settings_only,
    pick_settings_import_file, __cmd__pick_settings_import_file, __tauri_command_name_pick_settings_import_file,
    preview_settings_import, __cmd__preview_settings_import, __tauri_command_name_preview_settings_import,
    apply_settings_import, __cmd__apply_settings_import, __tauri_command_name_apply_settings_import,
};

#[path = "vault_import.rs"]
mod import;
pub(crate) use import::*;
pub(crate) use import::{
    import_all, __cmd__import_all, __tauri_command_name_import_all,
};

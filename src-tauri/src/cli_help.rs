
// ---------- Help text ----------

pub(crate) fn top_level_help() -> String {
    "Prompt Saver command line\n\n\
     Usage: prompt-saver <command> [arguments] [--json] [--yes]\n\n\
     Commands:\n\
     \x20 list       list prompts\n\
     \x20 get        show one prompt\n\
     \x20 copy       copy a prompt's text to the clipboard\n\
     \x20 add        add a prompt\n\
     \x20 edit       change a prompt\n\
     \x20 delete     move a prompt to the trash\n\
     \x20 restore    restore a prompt from the trash\n\
     \x20 tag        list|add|remove tags\n\
     \x20 view       list|add|remove views\n\
     \x20 search     search prompts\n\
     \x20 export     export prompts to a file\n\
     \x20 import     import prompts from a file\n\
     \x20 backup     create|list|restore backups\n\
     \x20 sweep-recordings      delete recordings nobody kept\n\
     \x20 backfill-media-meta   measure attachments that have no size yet\n\
     \x20 settings   get|set a setting\n\
     \x20 screenshot start a screenshot (region selection)\n\
     \x20 edit-image open an image in the screenshot editor\n\
     \x20 version    print the app version\n\n\
     Every command takes --help. Every command that changes something needs\n\
     --yes, or it only prints what it would have done. --json switches a\n\
     command's output to machine-readable JSON. Exit codes: 0 ok, 1 bad\n\
     invocation, 2 not found, 3 store locked/unavailable, 4 refused."
        .to_string()
}

pub(crate) fn command_help(cmd: &str, sub: Option<&str>) -> String {
    match (cmd, sub) {
        ("list", _) => "prompt-saver list [--tag NAME] [--favorite] [--trash] [--json]\n\nList prompts, one per line as id, name, favorite mark, tags.".to_string(),
        ("get", _) => "prompt-saver get <id> [--json]\n\nShow one prompt's fields. Exit 2 if the id does not exist.".to_string(),
        ("copy", _) => "prompt-saver copy <id>\n\nCopy a prompt's text to the clipboard. Exit 2 if the id does not exist.".to_string(),
        ("add", _) => "prompt-saver add --name NAME --text TEXT [--tags a,b] [--favorite] [--notes TEXT] [--color #rrggbb] --yes [--json]\n\nAdd a new prompt. Prints its new id.".to_string(),
        ("edit", _) => "prompt-saver edit <id> [--name NAME] [--text TEXT] [--tags a,b] [--favorite|--no-favorite] [--notes TEXT] [--color #rrggbb] --yes [--json]\n\nChange one or more fields of an existing prompt.".to_string(),
        ("delete", _) => "prompt-saver delete <id> --yes\n\nMove a prompt to the trash.".to_string(),
        ("restore", _) => "prompt-saver restore <id> --yes [--json]\n\nRestore a prompt out of the trash.".to_string(),
        ("tag", None) => "prompt-saver tag list [--json]\nprompt-saver tag add <id> <tag> --yes\nprompt-saver tag remove <id> <tag> --yes".to_string(),
        ("tag", Some("list")) => "prompt-saver tag list [--json]\n\nList every tag in use with its prompt count.".to_string(),
        ("tag", Some("add")) => "prompt-saver tag add <id> <tag> --yes\n\nAdd one tag to one prompt.".to_string(),
        ("tag", Some("remove")) => "prompt-saver tag remove <id> <tag> --yes\n\nRemove one tag from one prompt.".to_string(),
        ("view", None) => "prompt-saver view list [--json]\nprompt-saver view add <name> [--color #rrggbb] --yes\nprompt-saver view remove <id> --yes".to_string(),
        ("view", Some("list")) => "prompt-saver view list [--json]\n\nList every view.".to_string(),
        ("view", Some("add")) => "prompt-saver view add <name> [--color #rrggbb] --yes\n\nAdd a new, empty view. Prints its new id.".to_string(),
        ("view", Some("remove")) => "prompt-saver view remove <id> --yes\n\nRemove a view (refused for the last remaining one).".to_string(),
        ("search", _) => "prompt-saver search <query> [--tag NAME] [--json]\n\nCase-insensitive search over name, text, notes and tags (text and notes of confidential prompts excluded).".to_string(),
        ("export", _) => "prompt-saver export <path> [--format json|csv|txt] [--ids a,b,c] [--yes]\n\nWrite prompts to a file. --yes is only needed to overwrite an existing file.".to_string(),
        ("import", _) => "prompt-saver import <path> --yes\n\nAppend prompts read from a file this app exported.".to_string(),
        ("backup", None) => "prompt-saver backup create [--keep N] [--json]\nprompt-saver backup list [--json]\nprompt-saver backup restore <name> [--scope all|data|settings] [--keep N] --yes [--json]".to_string(),
        ("backup", Some("create")) => "prompt-saver backup create [--keep N] [--json]\n\nSnapshot the store now. Prints the new backup's name.".to_string(),
        ("backup", Some("list")) => "prompt-saver backup list [--json]\n\nList existing backups, newest first.".to_string(),
        ("backup", Some("restore")) => "prompt-saver backup restore <name> [--scope all|data|settings] [--keep N] --yes [--json]\n\nReplace the store with a backup. Always takes a safety snapshot first. Entries of the backup this Windows account cannot open are left out, and their number is printed; `all` is refused when the backup holds entries and none of them opens.".to_string(),
        ("sweep-recordings", _) => "prompt-saver sweep-recordings --yes [--json]\n\nDelete the recordings in the recording folder that no prompt keeps and nobody decided on, the broken ones, the ones past the retention age and the discarded ones past their keep time. Prints how many files and bytes went. A recording in progress is never touched.".to_string(),
        ("backfill-media-meta", _) => "prompt-saver backfill-media-meta --yes [--json]\n\nMeasure the attached videos and images that have no duration, size or dimensions stored yet. Prints how many prompts got a measurement; files that cannot be read are skipped.".to_string(),
        ("settings", None) => "prompt-saver settings get <key> [--json]\nprompt-saver settings set <key> <value> --yes".to_string(),
        ("settings", Some("get")) => "prompt-saver settings get <key> [--json]\n\nRead one setting. Exit 2 if the key is unknown or was never changed from its default.".to_string(),
        ("settings", Some("set")) => "prompt-saver settings set <key> <value> --yes\n\nWrite one setting. The value is read as a whole number/decimal, true/false, or plain text, in that order, unless the key is one of the app's own fixed settings (theme, language, autostart, alwaysOnTop). Settings that grant access (folders, the vault, the backup password, the clipboard switches, the voice consent and the data folder lock) are refused; change them in the app. The app's other fixed settings (hotkeys, window behaviour, updates) are refused as well.".to_string(),
        ("screenshot", _) => "prompt-saver screenshot\n\nStart a screenshot: the region selection opens at once, in the running app or, if it is not running, in a freshly started one that stays in the tray. With the app running, exit 0 once the capture was opened, 3 if it could not start; otherwise this call becomes the app and keeps running, so do not wait for it. Exit 4 if capture tools are switched off.".to_string(),
        ("edit-image", _) => "prompt-saver edit-image <path>\n\nOpen an existing image (png, jpg, jpeg, bmp, webp, gif) in the screenshot editor, in the running app or, if it is not running, in a freshly started one that stays in the tray. Nothing is saved until you save in the editor. Exit 1 for another file type, 2 if the file is missing or unreadable, 4 for a network path. With the app running, exit 0 once the image was handed over; otherwise this call becomes the app and keeps running, so do not wait for it. Exit 4 if capture tools are switched off.".to_string(),
        ("version", _) => "prompt-saver version\n\nPrint the app name and version.".to_string(),
        _ => top_level_help(),
    }
}

// ---------- Machine-readable self-description (`prompt-saver describe`) ----------
//
// docs/automation.md's command table is generated from this, so adding a command here
// without regenerating the doc is caught by tests/automation_doc_check.py (see
// tests/README.md). The (name, subcommand) pairs are exactly the ones parse() recognizes;
// each entry's usage/description is command_help()'s own text split at its first blank line,
// so the two cannot drift apart.
pub(crate) const MANIFEST_ENTRIES: &[(&str, Option<&str>)] = &[
    ("list", None),
    ("get", None),
    ("copy", None),
    ("add", None),
    ("edit", None),
    ("delete", None),
    ("restore", None),
    ("tag", Some("list")),
    ("tag", Some("add")),
    ("tag", Some("remove")),
    ("view", Some("list")),
    ("view", Some("add")),
    ("view", Some("remove")),
    ("search", None),
    ("export", None),
    ("import", None),
    ("backup", Some("create")),
    ("backup", Some("list")),
    ("backup", Some("restore")),
    ("sweep-recordings", None),
    ("backfill-media-meta", None),
    ("settings", Some("get")),
    ("settings", Some("set")),
    ("screenshot", None),
    ("edit-image", None),
    ("version", None),
];

// Full names as in the "name" field below (top-level command, or "<command> <subcommand>"):
// the commands that need --yes.
pub(super) const MUTATING_COMMAND_NAMES: &[&str] =
    &["add", "edit", "delete", "restore", "tag add", "tag remove", "view add", "view remove", "import", "backup restore", "sweep-recordings", "backfill-media-meta", "settings set"];

#[derive(serde::Serialize)]
pub(crate) struct CommandSpec {
    pub(crate) name: String,
    pub(super) usage: String,
    pub(super) description: String,
    pub(crate) mutating: bool,
}

pub(crate) fn command_manifest() -> Vec<CommandSpec> {
    MANIFEST_ENTRIES
        .iter()
        .map(|(name, sub)| {
            let full_name = match sub {
                Some(s) => format!("{name} {s}"),
                None => (*name).to_string(),
            };
            let help = command_help(name, *sub);
            let (usage, description) = match help.split_once("\n\n") {
                Some((u, d)) => (u.to_string(), d.trim().to_string()),
                None => (help, String::new()),
            };
            let mutating = MUTATING_COMMAND_NAMES.contains(&full_name.as_str());
            CommandSpec { name: full_name, usage, description, mutating }
        })
        .collect()
}

// The JSON `prompt-saver describe` prints: enough for a program to drive the tool without
// reading source, with the full command list and the exit codes every command shares (see
// top_level_help()).
pub(crate) fn describe_json() -> String {
    let doc = serde_json::json!({
        "app": crate::brand::DISPLAY_NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "commands": command_manifest(),
        "exit_codes": {
            "0": "ok",
            "1": "bad invocation",
            "2": "not found",
            "3": "store locked or unavailable",
            "4": "refused",
        },
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

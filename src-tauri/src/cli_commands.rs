use super::*;

// ---------- Outcome ----------

pub(crate) struct Outcome {
    pub(crate) code: i32,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
    pub(crate) mutated_prompts: bool,
    pub(crate) mutated_trash: bool,
    pub(crate) mutated_settings: bool,
    // What an edit overwrote: (prompt id, name, text, variants). The caller writes it as a
    // restore point once the prompt write went through, the way the app's own save does.
    pub(super) version_before: Option<(String, String, String, Vec<String>)>,
}

impl Outcome {
    pub(super) fn ok(stdout: impl Into<String>) -> Self {
        Outcome { code: 0, stdout: stdout.into(), stderr: String::new(), mutated_prompts: false, mutated_trash: false, mutated_settings: false, version_before: None }
    }
    pub(super) fn err(code: i32, stderr: impl Into<String>) -> Self {
        Outcome { code, stdout: String::new(), stderr: stderr.into(), mutated_prompts: false, mutated_trash: false, mutated_settings: false, version_before: None }
    }
    pub(super) fn mutating(mut self) -> Self {
        self.mutated_prompts = true;
        self
    }
    pub(super) fn with_version_before(mut self, before: Option<(String, String, String, Vec<String>)>) -> Self {
        self.version_before = before;
        self
    }
    pub(super) fn mutating_trash(mut self) -> Self {
        self.mutated_trash = true;
        self
    }
    pub(super) fn mutating_settings(mut self) -> Self {
        self.mutated_settings = true;
        self
    }
}

pub(crate) fn is_mutating(cmd: &Cmd) -> bool {
    matches!(
        cmd,
        Cmd::Add { .. }
            | Cmd::Edit { .. }
            | Cmd::Delete { .. }
            | Cmd::Restore { .. }
            | Cmd::TagAdd { .. }
            | Cmd::TagRemove { .. }
            | Cmd::ViewAdd { .. }
            | Cmd::ViewRemove { .. }
            | Cmd::Import { .. }
            | Cmd::BackupRestore { .. }
            | Cmd::SweepRecordings { .. }
            | Cmd::BackfillMediaMeta { .. }
            | Cmd::SettingsSet { .. }
    )
}

// Every command that writes into the data folder, so a read-only instance refuses it. Wider than
// is_mutating: a backup create needs no confirmation and no store snapshot, but it still adds a
// backup and prunes older ones in the folder another machine owns.
pub(crate) fn writes_data_folder(cmd: &Cmd) -> bool {
    is_mutating(cmd) || matches!(cmd, Cmd::BackupCreate { .. })
}

pub(crate) fn confirmed_of(cmd: &Cmd) -> bool {
    match cmd {
        Cmd::Add { confirmed, .. }
        | Cmd::Edit { confirmed, .. }
        | Cmd::Delete { confirmed, .. }
        | Cmd::Restore { confirmed, .. }
        | Cmd::TagAdd { confirmed, .. }
        | Cmd::TagRemove { confirmed, .. }
        | Cmd::ViewAdd { confirmed, .. }
        | Cmd::ViewRemove { confirmed, .. }
        | Cmd::Import { confirmed, .. }
        | Cmd::BackupRestore { confirmed, .. }
        | Cmd::SweepRecordings { confirmed, .. }
        | Cmd::BackfillMediaMeta { confirmed, .. }
        | Cmd::SettingsSet { confirmed, .. } => *confirmed,
        _ => true,
    }
}

// What a rejected mutating command would have done, shown instead of doing it, so a script
// that forgot --yes learns what it almost triggered.
pub(crate) fn dry_run_description(cmd: &Cmd) -> String {
    match cmd {
        Cmd::Add { name, .. } => format!("would add a prompt named \"{name}\""),
        Cmd::Edit { id, .. } => format!("would edit prompt {id}"),
        Cmd::Delete { id, .. } => format!("would move prompt {id} to the trash"),
        Cmd::Restore { id, .. } => format!("would restore prompt {id} from the trash"),
        Cmd::TagAdd { id, tag, .. } => format!("would add tag \"{tag}\" to prompt {id}"),
        Cmd::TagRemove { id, tag, .. } => format!("would remove tag \"{tag}\" from prompt {id}"),
        Cmd::ViewAdd { name, .. } => format!("would add a view named \"{name}\""),
        Cmd::ViewRemove { id, .. } => format!("would remove view {id}"),
        Cmd::Import { path, .. } => format!("would import prompts from \"{path}\""),
        Cmd::BackupRestore { name, .. } => format!("would replace the store with backup \"{name}\""),
        Cmd::SweepRecordings { .. } => "would delete the recordings nobody kept, the broken ones and the aged-out ones".to_string(),
        Cmd::BackfillMediaMeta { .. } => "would measure the attached media files that have no measurement yet".to_string(),
        Cmd::SettingsSet { key, value, .. } => format!("would set setting \"{key}\" to \"{value}\""),
        _ => "would make a change".to_string(),
    }
}

// ---------- Pure core: runs one command against a Store already in memory ----------

pub(crate) fn exec(store: &mut Store, dir: &Path, cmd: &Cmd, cwd: &Path) -> Outcome {
    if is_mutating(cmd) && !confirmed_of(cmd) {
        return Outcome::err(4, format!("refused: {}. Pass --yes to actually do it.\n", dry_run_description(cmd)));
    }
    match cmd {
        Cmd::Version => Outcome::ok(String::new()), // handled before exec() is reached
        Cmd::Describe => Outcome::ok(String::new()), // handled before exec() is reached
        // Needs the app's windows: the running instance opens it, a launch without one becomes the app.
        Cmd::Screenshot => Outcome::err(3, "the screenshot needs the app itself; start Prompt Saver first\n"),
        Cmd::EditImage { .. } => Outcome::err(3, "the image editor needs the app itself; start Prompt Saver first\n"),
        Cmd::List { tag, favorite, trash, json } => cmd_list(store, tag.as_deref(), *favorite, *trash, *json),
        Cmd::Get { id, json } => cmd_get(store, id, *json),
        Cmd::Copy { id } => cmd_copy(store, id),
        Cmd::Add { name, text, tags, favorite, notes, color, json, .. } => {
            cmd_add(store, name, text, tags, *favorite, notes.as_deref(), color.as_deref(), *json)
        }
        Cmd::Edit { id, name, text, tags, favorite, notes, color, json, .. } => {
            cmd_edit(store, id, name.as_deref(), text.as_deref(), tags.clone(), *favorite, notes.as_deref(), color.as_deref(), *json)
        }
        Cmd::Delete { id, .. } => cmd_delete(store, id),
        Cmd::Restore { id, json, .. } => cmd_restore(store, id, *json),
        Cmd::TagList { json } => cmd_tag_list(store, *json),
        Cmd::TagAdd { id, tag, .. } => cmd_tag_add(store, id, tag),
        Cmd::TagRemove { id, tag, .. } => cmd_tag_remove(store, id, tag),
        Cmd::ViewList { json } => cmd_view_list(store, *json),
        Cmd::ViewAdd { name, color, json, .. } => cmd_view_add(store, name, color.as_deref(), *json),
        Cmd::ViewRemove { id, .. } => cmd_view_remove(store, id),
        Cmd::Search { query, tag, json } => cmd_search(store, query, tag.as_deref(), *json),
        Cmd::Export { path, format, ids, confirmed } => cmd_export(store, cwd, path, format, ids.as_deref(), *confirmed),
        Cmd::Import { path, .. } => cmd_import(store, dir, cwd, path),
        Cmd::BackupCreate { keep, json } => cmd_backup_create(store, dir, *keep, *json),
        Cmd::BackupList { json } => cmd_backup_list(store, dir, *json),
        Cmd::BackupRestore { .. } => Outcome::err(1, "backup restore is handled by its own caller\n"), // never reached: special-cased before exec()
        // Nothing is running to protect here; the running instance answers these itself (see
        // run_in_process_inner) so a recording in progress stays out of the sweep.
        Cmd::SweepRecordings { json, .. } => {
            let (count, bytes) = crate::prompts::RecordingSweepPlan::of(store).run(dir, &[]);
            sweep_outcome(count, bytes, *json)
        }
        Cmd::BackfillMediaMeta { json, .. } => {
            let ffmpeg = crate::ffmpeg::find_ffmpeg();
            cmd_backfill_media_meta(store, &|p| crate::video_editor::probe_media_meta(ffmpeg.as_deref(), p), *json)
        }
        Cmd::SettingsGet { key, json } => cmd_settings_get(store, key, *json),
        Cmd::SettingsSet { key, value, .. } => cmd_settings_set(store, key, value),
    }
}

// ---------- Housekeeping: recording sweep, media measurements ----------

pub(super) fn sweep_outcome(count: u32, bytes: u64, json: bool) -> Outcome {
    if json {
        Outcome::ok(format!("{{\"removed\":{count},\"bytes\":{bytes}}}\n"))
    } else {
        Outcome::ok(format!("removed {count} file(s), {bytes} bytes\n"))
    }
}

pub(super) fn backfill_outcome(updated: usize, json: bool) -> Outcome {
    let out = if json { Outcome::ok(format!("{{\"updated\":{updated}}}\n")) } else { Outcome::ok(format!("updated {updated} prompt(s)\n")) };
    if updated > 0 {
        out.mutating()
    } else {
        out
    }
}

// Measures every attachment that has no measurement yet. `probe` reads one file (duration, width,
// height, size); a file still unreadable is left alone and measured on a later run.
pub(crate) fn cmd_backfill_media_meta(store: &mut Store, probe: &dyn Fn(&Path) -> (u64, u32, u32, u64), json: bool) -> Outcome {
    let mut updated = 0usize;
    for (id, path) in crate::video_editor::media_backfill_jobs(store) {
        let meta = probe(Path::new(&path));
        if crate::video_editor::apply_media_backfill(store, &id, &path, meta).is_some() {
            updated += 1;
        }
    }
    backfill_outcome(updated, json)
}

// ---------- List / get / copy / search ----------

#[derive(serde::Serialize)]
pub(super) struct PromptSummary<'a> {
    pub(super) id: &'a str,
    pub(super) name: &'a str,
    pub(super) favorite: bool,
    pub(super) tags: &'a [String],
}

pub(super) fn summary_line(p: &Prompt) -> String {
    format!("{}\t{}\t{}\t{}", p.id, p.name, if p.favorite { "*" } else { "" }, p.tags.join(","))
}

pub(super) fn cmd_list(store: &Store, tag: Option<&str>, favorite: bool, trash: bool, json: bool) -> Outcome {
    let key = tag.map(tag_key);
    let source: &[Prompt] = if trash { &store.trash } else { &store.prompts };
    let filtered: Vec<&Prompt> = source
        .iter()
        .filter(|p| !favorite || p.favorite)
        .filter(|p| key.as_deref().is_none_or(|k| p.tags.iter().any(|t| tag_key(t) == k)))
        .collect();
    if json {
        let items: Vec<PromptSummary> = filtered.iter().map(|p| PromptSummary { id: &p.id, name: &p.name, favorite: p.favorite, tags: &p.tags }).collect();
        Outcome::ok(format!("{}\n", serde_json::to_string(&items).unwrap_or_default()))
    } else {
        let lines: String = filtered.iter().map(|p| summary_line(p)).collect::<Vec<_>>().join("\n");
        Outcome::ok(if lines.is_empty() { String::new() } else { format!("{lines}\n") })
    }
}

pub(super) fn find_prompt<'a>(store: &'a Store, id: &str) -> Option<&'a Prompt> {
    store.prompts.iter().find(|p| p.id == id).or_else(|| store.trash.iter().find(|p| p.id == id))
}

#[derive(serde::Serialize)]
pub(super) struct PromptDetail<'a> {
    pub(super) id: &'a str,
    pub(super) name: &'a str,
    pub(super) text: &'a str,
    pub(super) favorite: bool,
    pub(super) tags: &'a [String],
    pub(super) notes: &'a str,
    pub(super) color: &'a str,
    pub(super) trashed: bool,
}

pub(super) fn cmd_get(store: &Store, id: &str, json: bool) -> Outcome {
    let Some(p) = find_prompt(store, id) else {
        return Outcome::err(2, format!("no prompt with id {id}\n"));
    };
    if p.secret {
        return Outcome::err(4, format!("prompt {id} is confidential and can only be read in the app itself\n"));
    }
    let trashed = p.trashed_at > 0;
    if json {
        let d = PromptDetail { id: &p.id, name: &p.name, text: &p.text, favorite: p.favorite, tags: &p.tags, notes: &p.notes, color: &p.color, trashed };
        Outcome::ok(format!("{}\n", serde_json::to_string(&d).unwrap_or_default()))
    } else {
        let mut out = String::new();
        out.push_str(&format!("id: {}\n", p.id));
        out.push_str(&format!("name: {}\n", p.name));
        out.push_str(&format!("favorite: {}\n", p.favorite));
        out.push_str(&format!("tags: {}\n", p.tags.join(", ")));
        out.push_str(&format!("color: {}\n", p.color));
        out.push_str(&format!("trashed: {trashed}\n"));
        out.push_str(&format!("notes: {}\n", p.notes));
        out.push_str(&format!("text:\n{}\n", p.text));
        Outcome::ok(out)
    }
}

// The text `copy` puts on the clipboard, or the refusal. Split from the write so the running
// instance can release the store before it touches the clipboard.
pub(crate) fn copy_source(store: &Store, id: &str) -> Result<String, Box<Outcome>> {
    let Some(p) = store.prompts.iter().find(|p| p.id == id) else {
        return Err(Box::new(Outcome::err(2, format!("no prompt with id {id}\n"))));
    };
    // Same rule as `get`: a confidential prompt's text is only shown in the app, and the store
    // holds ciphertext for it.
    if p.secret {
        return Err(Box::new(Outcome::err(4, format!("prompt {id} is confidential and can only be copied in the app itself\n"))));
    }
    Ok(p.text.clone())
}

// Emptying the clipboard waits for its current owner, which can be the clipboard watcher whose
// window thread may be waiting for the store: no store lock may be held across this call.
pub(super) fn copy_to_clipboard(text: &str) -> Outcome {
    // Our own copy: the clipboard watcher must not take it for a foreign one and can see the
    // change before the write returns, so note it first.
    crate::note_own_copy(text);
    match arboard::Clipboard::new().and_then(|mut c| c.set_text(text.to_string())) {
        Ok(()) => Outcome::ok(String::new()),
        Err(e) => Outcome::err(3, format!("clipboard unavailable: {e}\n")),
    }
}

pub(super) fn cmd_copy(store: &Store, id: &str) -> Outcome {
    match copy_source(store, id) {
        Ok(text) => copy_to_clipboard(&text),
        Err(refusal) => *refusal,
    }
}

pub(super) fn cmd_search(store: &Store, query: &str, tag: Option<&str>, json: bool) -> Outcome {
    let q = query.to_lowercase();
    let key = tag.map(tag_key);
    let filtered: Vec<&Prompt> = store
        .prompts
        .iter()
        .filter(|p| key.as_deref().is_none_or(|k| p.tags.iter().any(|t| tag_key(t) == k)))
        .filter(|p| {
            q.is_empty()
                || p.name.to_lowercase().contains(&q)
                // A confidential prompt's stored text is ciphertext: matching it is noise.
                || (!p.secret && p.text.to_lowercase().contains(&q))
                // Its notes are sealed as well.
                || (!p.secret && p.notes.to_lowercase().contains(&q))
                || p.tags.iter().any(|t| t.to_lowercase().contains(&q))
        })
        .collect();
    if json {
        let items: Vec<PromptSummary> = filtered.iter().map(|p| PromptSummary { id: &p.id, name: &p.name, favorite: p.favorite, tags: &p.tags }).collect();
        Outcome::ok(format!("{}\n", serde_json::to_string(&items).unwrap_or_default()))
    } else {
        let lines: String = filtered.iter().map(|p| summary_line(p)).collect::<Vec<_>>().join("\n");
        Outcome::ok(if lines.is_empty() { String::new() } else { format!("{lines}\n") })
    }
}

// ---------- Add / edit / delete / restore ----------
//
// A prompt made or changed here gets every field the store needs (id, timestamps, defaults)
// but is never placed into a view's grid layout, like a prompt whose view was deleted (see
// View::layouts: "a member with no cell ... is an overflow entry, not a lost one"). It shows
// in list/get/search at once; arranging it on a grid is the app's job.

#[allow(clippy::too_many_arguments)]
pub(super) fn cmd_add(store: &mut Store, name: &str, text: &str, tags: &[String], favorite: bool, notes: Option<&str>, color: Option<&str>, json: bool) -> Outcome {
    let tags = match sanitize_tags(tags.to_vec(), &canonical_tags(&store.prompts)) {
        Ok(t) => t,
        Err(e) => return Outcome::err(4, format!("{e}\n")),
    };
    let notes = match sanitize_notes(notes.unwrap_or("")) {
        Ok(n) => n,
        Err(e) => return Outcome::err(4, format!("{e}\n")),
    };
    let color = match color.map(valid_tag_color).transpose() {
        Ok(c) => c.unwrap_or_default(),
        Err(e) => return Outcome::err(4, format!("{e}\n")),
    };
    let prompt = Prompt {
        id: gen_id(),
        name: crate::md_sync::sync_clean_name(name),
        text: unix_line_breaks(&upgrade_placeholders(text)),
        color,
        image: String::new(),
        show_image: false,
        copy_image: false,
        file_path: String::new(),
        pdf_page: 0,
        icon_path: String::new(),
        caption: String::new(),
        caption_size: 0,
        font: String::new(),
        font_size: 0,
        favorite,
        tags,
        notes,
        hotkey: String::new(),
        hotkey_paste: String::new(),
        trashed_at: 0,
        variants: Vec::new(),
        rotate_mode: String::new(),
        rotate_auto: false,
        media_duration_ms: 0,
        media_width: 0,
        media_height: 0,
        media_size_bytes: 0,
        image_text: String::new(),
        secret: false,
    };
    let id = prompt.id.clone();
    store.prompts.push(prompt);
    let body = if json { format!("{{\"id\":\"{id}\"}}\n") } else { format!("{id}\n") };
    Outcome::ok(body).mutating()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn cmd_edit(store: &mut Store, id: &str, name: Option<&str>, text: Option<&str>, tags: Option<Vec<String>>, favorite: Option<bool>, notes: Option<&str>, color: Option<&str>, json: bool) -> Outcome {
    let tags = match tags {
        Some(list) => match sanitize_tags(list, &canonical_tags(&store.prompts)) {
            Ok(t) => Some(t),
            Err(e) => return Outcome::err(4, format!("{e}\n")),
        },
        None => None,
    };
    let notes = match notes.map(sanitize_notes).transpose() {
        Ok(n) => n,
        Err(e) => return Outcome::err(4, format!("{e}\n")),
    };
    let color = match color.map(valid_tag_color).transpose() {
        Ok(c) => c,
        Err(e) => return Outcome::err(4, format!("{e}\n")),
    };
    let Some(p) = store.prompts.iter_mut().find(|p| p.id == id) else {
        return Outcome::err(2, format!("no prompt with id {id}\n"));
    };
    // A confidential entry's text is sealed with the vault key, which the command line never
    // holds: plain text written here would sit on disk as is and fail to open in the app.
    // Its notes are sealed the same way, so they are refused too.
    if p.secret && (text.is_some() || notes.is_some()) {
        return Outcome::err(4, format!("prompt {id} is confidential and its text and notes can only be changed in the app itself\n"));
    }
    let (old_name, old_text, old_variants) = (p.name.clone(), p.text.clone(), p.variants.clone());
    if let Some(n) = name {
        p.name = crate::md_sync::sync_clean_name(n);
    }
    if let Some(t) = text {
        p.text = unix_line_breaks(&upgrade_placeholders(t));
    }
    // Only a real change to the name or text leaves a restore point, like the app's own save. A
    // confidential entry keeps its sealed text as stored, which is what the app writes for it too.
    let version_before = (history_enabled(&store.settings) && (old_name != p.name || old_text != p.text))
        .then(|| (id.to_string(), old_name, old_text, old_variants));
    if let Some(t) = tags {
        p.tags = t;
    }
    if let Some(f) = favorite {
        p.favorite = f;
    }
    if let Some(n) = notes {
        p.notes = n;
    }
    if let Some(c) = color {
        p.color = c;
    }
    let body = if json { "{\"ok\":true}\n".to_string() } else { String::new() };
    Outcome::ok(body).mutating().with_version_before(version_before)
}

pub(super) fn cmd_delete(store: &mut Store, id: &str) -> Outcome {
    // The app's own delete: every cleanup it grows reaches the command line too. The save step is
    // the caller's, so it always passes here.
    match crate::prompts::delete_prompt_core(store, id, crate::now_secs(), |_, _| true) {
        Ok(true) => Outcome::ok(String::new()).mutating_trash().mutating_settings(),
        Ok(false) => Outcome::err(2, format!("no prompt with id {id}\n")),
        Err(e) => Outcome::err(3, format!("{e}\n")),
    }
}

pub(super) fn cmd_restore(store: &mut Store, id: &str, json: bool) -> Outcome {
    // The app's own restore: same seat on the active view, a fresh id when a live prompt holds
    // this one, and the sync marks cleared. The save step is the caller's, so it always passes.
    if crate::trash::restore_trashed_core(store, id, |_| true).is_err() {
        return Outcome::err(2, format!("no prompt with id {id} in the trash\n"));
    }
    let body = if json { "{\"ok\":true}\n".to_string() } else { String::new() };
    Outcome::ok(body).mutating_trash().mutating_settings()
}

// ---------- Tags ----------

#[derive(serde::Serialize)]
pub(super) struct TagCount {
    pub(super) name: String,
    pub(super) count: usize,
}

pub(super) fn cmd_tag_list(store: &Store, json: bool) -> Outcome {
    let mut counts: std::collections::HashMap<String, (String, usize)> = std::collections::HashMap::new();
    for p in &store.prompts {
        for t in &p.tags {
            let entry = counts.entry(tag_key(t)).or_insert_with(|| (t.clone(), 0));
            entry.1 += 1;
        }
    }
    let mut rows: Vec<TagCount> = counts.into_values().map(|(name, count)| TagCount { name, count }).collect();
    rows.sort_by_key(|r| r.name.to_lowercase());
    if json {
        Outcome::ok(format!("{}\n", serde_json::to_string(&rows).unwrap_or_default()))
    } else {
        let lines: String = rows.iter().map(|r| format!("{}\t{}", r.name, r.count)).collect::<Vec<_>>().join("\n");
        Outcome::ok(if lines.is_empty() { String::new() } else { format!("{lines}\n") })
    }
}

pub(super) fn cmd_tag_add(store: &mut Store, id: &str, tag: &str) -> Outcome {
    let known = canonical_tags(&store.prompts);
    let Some(p) = store.prompts.iter_mut().find(|p| p.id == id) else {
        return Outcome::err(2, format!("no prompt with id {id}\n"));
    };
    let mut tags = p.tags.clone();
    tags.push(tag.to_string());
    match sanitize_tags(tags, &known) {
        Ok(t) => {
            p.tags = t;
            Outcome::ok(String::new()).mutating()
        }
        Err(e) => Outcome::err(4, format!("{e}\n")),
    }
}

pub(super) fn cmd_tag_remove(store: &mut Store, id: &str, tag: &str) -> Outcome {
    let key = tag_key(tag);
    let Some(p) = store.prompts.iter_mut().find(|p| p.id == id) else {
        return Outcome::err(2, format!("no prompt with id {id}\n"));
    };
    let before = p.tags.len();
    p.tags.retain(|t| tag_key(t) != key);
    if p.tags.len() == before {
        return Outcome::err(2, format!("prompt {id} does not carry tag \"{tag}\"\n"));
    }
    Outcome::ok(String::new()).mutating()
}

// ---------- Views ----------

#[derive(serde::Serialize)]
pub(super) struct ViewSummary<'a> {
    pub(super) id: &'a str,
    pub(super) name: &'a str,
    pub(super) members: usize,
}

pub(super) fn cmd_view_list(store: &Store, json: bool) -> Outcome {
    if json {
        let items: Vec<ViewSummary> = store.settings.views.iter().map(|v| ViewSummary { id: &v.id, name: &v.name, members: v.members.len() }).collect();
        Outcome::ok(format!("{}\n", serde_json::to_string(&items).unwrap_or_default()))
    } else {
        let lines: String = store.settings.views.iter().map(|v| format!("{}\t{}\t{}", v.id, v.name, v.members.len())).collect::<Vec<_>>().join("\n");
        Outcome::ok(if lines.is_empty() { String::new() } else { format!("{lines}\n") })
    }
}

pub(super) const MAX_VIEWS_CLI: usize = 200; // mirrors MAX_VIEWS -- kept independent so the CLI's own cap never silently drifts if the GUI's changes

pub(super) fn cmd_view_add(store: &mut Store, name: &str, color: Option<&str>, json: bool) -> Outcome {
    if store.settings.views.len() >= MAX_VIEWS_CLI {
        return Outcome::err(4, format!("max {MAX_VIEWS_CLI} views\n"));
    }
    let view = crate::View {
        id: gen_id(),
        name: crate::md_sync::sync_clean_name(name),
        cols: 5,
        rows: 4,
        layouts: std::collections::HashMap::new(),
        color: color.unwrap_or("").to_string(),
        members: Vec::new(),
        sync_ids: Vec::new(),
    };
    let id = view.id.clone();
    store.settings.views.push(view);
    let body = if json { format!("{{\"id\":\"{id}\"}}\n") } else { format!("{id}\n") };
    Outcome::ok(body).mutating_settings()
}

pub(super) fn cmd_view_remove(store: &mut Store, id: &str) -> Outcome {
    if !store.settings.views.iter().any(|v| v.id == id) {
        return Outcome::err(2, format!("no view with id {id}\n"));
    }
    if store.settings.views.len() <= 1 {
        return Outcome::err(4, "cannot remove the last view\n".to_string());
    }
    // Also dissolves the view's grid folders, so their members are not left claimed by a folder
    // nobody can reach.
    let prompt_ids: Vec<String> = store.prompts.iter().map(|p| p.id.clone()).collect();
    if let Err(e) = crate::views::remove_view_from_settings(&mut store.settings, id, &prompt_ids) {
        return Outcome::err(4, format!("{e}\n"));
    }
    Outcome::ok(String::new()).mutating_settings()
}

// ---------- Export / import ----------

// Export and import are split at the file: the running app copies its data out or in under the
// store lock and touches the file without it, so a sleeping network share never holds the lock.
pub(super) fn cmd_export(store: &Store, cwd: &Path, path: &str, format: &str, ids: Option<&[String]>, confirmed: bool) -> Outcome {
    match export_selection(store, ids) {
        Ok(resolved) => cmd_export_file(&resolved, cwd, path, format, confirmed),
        Err(refusal) => *refusal,
    }
}

pub(super) fn export_selection(store: &Store, ids: Option<&[String]>) -> Result<Vec<Prompt>, Box<Outcome>> {
    let selected: Vec<Prompt> = match ids {
        Some(list) => {
            let set: std::collections::HashSet<&str> = list.iter().map(String::as_str).collect();
            let unknown: Vec<&str> = list.iter().map(String::as_str).filter(|id| !store.prompts.iter().any(|p| p.id == *id)).collect();
            if !unknown.is_empty() {
                return Err(Box::new(Outcome::err(2, format!("no prompt with id {}\n", unknown.join(", ")))));
            }
            let hidden: Vec<&str> = list.iter().map(String::as_str).filter(|id| store.prompts.iter().any(|p| p.id == *id && p.secret)).collect();
            if !hidden.is_empty() {
                return Err(Box::new(Outcome::err(4, format!("confidential prompts cannot be exported here: {}\n", hidden.join(", ")))));
            }
            store.prompts.iter().filter(|p| set.contains(p.id.as_str())).cloned().collect()
        }
        None => store.prompts.clone(),
    };
    // A confidential entry holds sealed ciphertext in its text fields and never leaves in a file,
    // as with the app's own export.
    let selected = crate::filter_export_secrets(selected, false);
    let remembered = if store.settings.ui_flags.get("varDefaults") != Some(&false) { parse_ui_text_map(&store.settings, "varDefaults") } else { std::collections::HashMap::new() };
    Ok(selected.iter().map(|p| resolved_for_export(p, &remembered)).collect())
}

pub(super) fn cmd_export_file(resolved: &[Prompt], cwd: &Path, path: &str, format: &str, confirmed: bool) -> Outcome {
    let content = match format {
        "csv" => to_csv(resolved),
        "txt" => to_txt(resolved),
        _ => to_json(resolved),
    };
    let out_path = match resolve_path_arg(cwd, path) {
        Ok(p) => p,
        Err(e) => return Outcome::err(1, format!("{e}\n")),
    };
    if out_path.exists() && !confirmed {
        // Overwriting an existing file is the one export side effect that can destroy something, so
        // it is the only spot that needs confirmation.
        return Outcome::err(4, format!("refused: \"{}\" already exists. Pass --yes to overwrite it.\n", out_path.display()));
    }
    match crate::write_bytes_atomic(&out_path, content.as_bytes()) {
        Ok(()) => Outcome::ok(format!("exported {} prompt(s) to {}\n", resolved.len(), out_path.display())),
        Err(e) => Outcome::err(1, format!("could not write {}: {e}\n", out_path.display())),
    }
}

pub(super) fn cmd_import(store: &mut Store, dir: &Path, cwd: &Path, path: &str) -> Outcome {
    match read_import(cwd, path) {
        Ok(prompts) => apply_import(store, dir, prompts),
        Err(refusal) => *refusal,
    }
}

pub(super) fn read_import(cwd: &Path, path: &str) -> Result<Vec<Prompt>, Box<Outcome>> {
    let in_path = match resolve_path_arg(cwd, path) {
        Ok(p) => p,
        Err(e) => return Err(Box::new(Outcome::err(1, format!("{e}\n")))),
    };
    let bytes = match read_file_capped(&in_path, MAX_IMPORT_BYTES) {
        Ok(b) => b,
        // A bad path is the caller's to fix, not a store problem to retry later.
        Err(e) => return Err(Box::new(Outcome::err(if in_path.exists() { 1 } else { 2 }, format!("{e}\n")))),
    };
    match parse_import_bytes(&bytes, &in_path) {
        Ok(data) => Ok(data.prompts),
        Err(e) => Err(Box::new(Outcome::err(4, format!("{e}\n")))),
    }
}

pub(super) fn apply_import(store: &mut Store, dir: &Path, prompts: Vec<Prompt>) -> Outcome {
    // No app folders are known here beyond the data folder: an attachment path the file names
    // anywhere else is marked untrusted, exactly as the app's own import does.
    let marks_before = store.settings.untrusted_paths.clone();
    let count = append_imported_prompts(store, prompts, &[dir.to_path_buf()]);
    let out = Outcome::ok(format!("imported {count} prompt(s)\n")).mutating();
    if store.settings.untrusted_paths != marks_before {
        return out.mutating_settings();
    }
    out
}

// ---------- Backups ----------

pub(super) fn default_keep(settings: &crate::Settings) -> usize {
    ui_value(settings, "backupKeep") as usize
}

#[derive(serde::Serialize)]
pub(super) struct BackupSummary {
    pub(super) name: String,
    pub(super) size: u64,
    pub(super) prompts: Option<usize>,
}

pub(crate) fn cmd_backup_create(store: &Store, dir: &Path, keep: Option<usize>, json: bool) -> Outcome {
    let keep = keep.unwrap_or_else(|| default_keep(&store.settings));
    let gfs = gfs_from_settings(&store.settings);
    match do_backup_at(dir, &crate::backups_dir_for(dir, &store.settings), keep, gfs, !store.prompts_locked) {
        Ok(name) => {
            let body = if json { format!("{{\"name\":\"{name}\"}}\n") } else { format!("{name}\n") };
            Outcome::ok(body)
        }
        Err(e) => Outcome::err(3, format!("{e}\n")),
    }
}

pub(crate) fn cmd_backup_list(store: &Store, dir: &Path, json: bool) -> Outcome {
    cmd_backup_list_at(&crate::backups_dir_for(dir, &store.settings), json)
}

pub(super) fn cmd_backup_list_at(root: &Path, json: bool) -> Outcome {
    let items = list_backups_impl_at(root);
    if json {
        let rows: Vec<BackupSummary> = items.iter().map(|b| BackupSummary { name: b.name.clone(), size: b.size, prompts: b.prompts }).collect();
        Outcome::ok(format!("{}\n", serde_json::to_string(&rows).unwrap_or_default()))
    } else {
        let lines: String = items
            .iter()
            .map(|b| format!("{}\t{}\t{}", b.name, b.size, b.prompts.map(|n| n.to_string()).unwrap_or_else(|| "?".to_string())))
            .collect::<Vec<_>>()
            .join("\n");
        Outcome::ok(if lines.is_empty() { String::new() } else { format!("{lines}\n") })
    }
}

// Shared by both callers of `backup restore`, which is special-cased outside exec(): the
// live path reuses the production restore_backup command end to end, including its app
// restart. This is the standalone half: the same safety snapshot, staging and swap, minus
// anything that needs a running app.
pub(crate) fn restore_backup_standalone(dir: &Path, name: &str, keep: usize, scope: &str, store: &Store) -> Result<usize, String> {
    let settings = &store.settings;
    let target = dir.join("data.db");
    if crate::db_schema_is_newer(&target) {
        return Err(crate::NEWER_DB_ERROR.to_string());
    }
    let backups_root = crate::backups_dir_for(dir, settings);
    let backup_db = backup_db_file(&backups_root.join(name)).ok_or_else(|| "missing".to_string())?;
    let gfs = gfs_from_settings(settings);
    // Before the safety snapshot: a refused backup leaves the store and the backup list as they are.
    let (staged, dropped) = stage_restorable_backup(&backup_db, dir, scope)?;
    if let Err(e) = crate::do_backup_protecting_at(dir, &backups_root, keep, gfs, name, !store.prompts_locked) {
        let _ = std::fs::remove_file(&staged);
        return Err(format!("safety-snapshot-failed: {e}"));
    }
    if scope == "all" {
        if let Err(e) = crate::keep_machine_in_staged(&target, &staged) {
            let _ = std::fs::remove_file(&staged);
            return Err(e);
        }
        if let Err(e) = std::fs::rename(&staged, &target) {
            let _ = std::fs::remove_file(&staged);
            return Err(e.to_string());
        }
        // The old journal files belong to the replaced database; a selective restore keeps the
        // live database, so its journal may hold committed rows and stays.
        let _ = std::fs::remove_file(dir.join("data.db-wal"));
        let _ = std::fs::remove_file(dir.join("data.db-shm"));
    } else {
        let result = restore_selective(&target, &staged, scope);
        let _ = std::fs::remove_file(&staged);
        result?;
    }
    crate::set_aside_restored_leftovers(dir, scope);
    // A restore that brings settings may have switched the picture-text index off while the
    // prompts that stay still carry its text.
    if scope != "data" {
        clear_ocr_text_after_restore(dir, settings.ui_flags.get("ocrIndex").copied().unwrap_or(false))?;
    }
    Ok(dropped)
}

// What `backup restore` prints, for both callers.
pub(crate) fn restore_answer(name: &str, dropped: usize, json: bool) -> String {
    if json {
        return format!("{}\n", serde_json::json!({ "ok": true, "dropped": dropped }));
    }
    let mut out = format!("restored backup {name}\n");
    if dropped > 0 {
        out.push_str(&format!("entries left out, not readable with this Windows account: {dropped}\n"));
    }
    out
}

// Erases the picture text in the restored data when the index was on before and the restored
// settings have it off; writes only when something was cleared.
pub(crate) fn clear_ocr_text_after_restore(dir: &Path, was_on: bool) -> Result<(), String> {
    if !was_on {
        return Ok(());
    }
    let mut fresh = load_store_headless(dir);
    if fresh.prompts_locked || !crate::clear_ocr_text_if_switched_off(true, &mut fresh) {
        return Ok(());
    }
    let mut conn = db_conn_at(dir).ok_or_else(|| "could not open the restored store".to_string())?;
    let ok = db_write_prompts_and_trash(&mut conn, &fresh.prompts, &fresh.trash, &mut fresh.written.borrow_mut()).is_ok();
    if ok { Ok(()) } else { Err("could not write the restored store".to_string()) }
}

pub(super) fn map_restore_err_code(e: &str) -> i32 {
    if e == "missing" {
        2
    } else {
        3
    }
}

// ---------- Settings ----------

pub(super) fn cmd_settings_get(store: &Store, key: &str, json: bool) -> Outcome {
    // Leftover receiver secrets from an earlier version, the vault salt and verifier and the
    // sealed backup password never travel over the command line: they would give anyone who
    // reads them what an offline guess needs.
    if crate::is_remote_secret_key(key) || crate::is_vault_key(key) || key == crate::BACKUP_PW_KEY {
        return Outcome::err(2, format!("no setting named \"{key}\"\n"));
    }
    let s = &store.settings;
    let value: serde_json::Value = match key {
        "theme" => serde_json::Value::String(s.theme.clone()),
        "language" => serde_json::Value::String(s.language.clone()),
        "autostart" => serde_json::Value::Bool(s.autostart),
        "alwaysOnTop" => serde_json::Value::Bool(s.always_on_top),
        crate::CAPTURE_TOOLS_KEY => serde_json::Value::Bool(crate::capture_tools_enabled(&s.ui_flags)),
        _ => {
            if let Some(v) = s.ui_flags.get(key) {
                serde_json::Value::Bool(*v)
            } else if let Some(v) = ui_value_stored(s, key) {
                serde_json::json!(v)
            } else if let Some(v) = s.ui_texts.get(key) {
                serde_json::Value::String(v.clone())
            } else {
                return Outcome::err(2, format!("no stored value for \"{key}\": the setting is unknown or was never changed from its default\n"));
            }
        }
    };
    if json {
        Outcome::ok(format!("{value}\n"))
    } else {
        let text = match &value {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        Outcome::ok(format!("{text}\n"))
    }
}

// The app's own typed settings, in both spellings. Written as a generic key they would only
// leave a row nothing reads.
fn is_typed_settings_key(key: &str) -> bool {
    // Left out of the default object while empty.
    const UNLISTED: [&str; 8] = ["sync_agreed", "sync_file_cells", "sync_float_members", "sync_off_deletes", "sync_trash_marks", "sync_tomb_seen", "sync_restore_owed", "untrusted_paths"];
    let camel = |name: &str| {
        let mut parts = name.split('_');
        let mut out = parts.next().unwrap_or_default().to_string();
        for part in parts {
            let mut chars = part.chars();
            out.extend(chars.next().map(|c| c.to_ascii_uppercase()));
            out.push_str(chars.as_str());
        }
        out
    };
    let same = |name: &str| key == name || key == camel(name);
    let defaults = serde_json::to_value(crate::Settings::default()).unwrap_or_default();
    UNLISTED.into_iter().any(&same) || defaults.as_object().is_some_and(|o| o.keys().any(|name| same(name)))
}

pub(super) fn cmd_settings_set(store: &mut Store, key: &str, value: &str) -> Outcome {
    if crate::is_remote_secret_key(key) {
        return Outcome::err(4, format!("{key} is managed by the app and cannot be set\n"));
    }
    // Folder authority, the vault keys, the backup password and the import-denied switches
    // have dedicated writers and are refused for an import too; this generic setter must not
    // bypass them.
    if crate::is_protected_folder_key(key)
        || crate::is_vault_key(key)
        || key == crate::BACKUP_PW_KEY
        // The key display is closed to files only; the command line still sets it.
        || (crate::is_import_denied_flag(key) && !matches!(key, "keyOverlay" | "keyOverlayShortcutsOnly"))
        || crate::is_import_denied_value(key)
        // `varDefaults` is an on/off switch as well as the remembered text.
        || (crate::is_machine_text_key(key) && !(key == "varDefaults" && matches!(value, "true" | "false")))
    {
        return Outcome::err(4, format!("{key} can only be changed in the app itself\n"));
    }
    let s = &mut store.settings;
    match key {
        "theme" => {
            let known = match value.strip_prefix("custom:") {
                Some(id) => s.custom_themes.iter().any(|c| c.id == id),
                None => value == "system" || crate::theme::BUILTIN_THEMES.contains(&value),
            };
            if !known {
                return Outcome::err(4, format!("no theme named \"{value}\"; use system, {} or custom:<id>\n", crate::theme::BUILTIN_THEMES.join(", ")));
            }
            s.theme = value.to_string();
        }
        "language" => {
            if !matches!(value, "auto" | "en") && !crate::LANG_CODES.contains(&value) {
                return Outcome::err(4, format!("no language \"{value}\"; use auto, en, {}\n", crate::LANG_CODES.join(", ")));
            }
            s.language = value.to_string();
            // Same as the app's own switch: a start page still carrying a default name follows.
            let home = crate::home_name(crate::resolve_lang(&s.language));
            for view in &mut s.views {
                if crate::HOME_NAMES.contains(&view.name.as_str()) {
                    view.name = home.to_string();
                }
            }
        }
        "autostart" => match value.parse::<bool>() {
            Ok(b) => s.autostart = b,
            Err(_) => return Outcome::err(4, "autostart takes true or false\n".to_string()),
        },
        "alwaysOnTop" => match value.parse::<bool>() {
            Ok(b) => s.always_on_top = b,
            Err(_) => return Outcome::err(4, "alwaysOnTop takes true or false\n".to_string()),
        },
        _ => {
            // These names are switches as well as typed settings.
            let switch_too = matches!(key, "floating" | "customThemes" | "voiceHotkey" | "recStopHotkey" | "recPauseHotkey") && value.parse::<bool>().is_ok();
            if !switch_too && is_typed_settings_key(key) {
                return Outcome::err(4, format!("{key} can only be changed in the app itself\n"));
            }
            // A key that already holds a value keeps its kind: a text setting "2024" stays text, and a
            // switch never turns into a stray number.
            let held = if key == crate::CAPTURE_TOOLS_KEY || s.ui_flags.contains_key(key) {
                "flag"
            } else if s.ui_values.contains_key(key) {
                "number"
            } else if s.ui_texts.contains_key(key) {
                "text"
            } else {
                ""
            };
            let as_flag = if held == "flag" || held.is_empty() { value.parse::<bool>().ok() } else { None };
            let as_number = if held == "number" || held.is_empty() { value.parse::<f64>().ok() } else { None };
            if as_flag.is_none() && as_number.is_none() && !(held.is_empty() || held == "text") {
                let wants = if held == "flag" { "true or false" } else { "a number" };
                return Outcome::err(4, format!("{key} takes {wants}\n"));
            }
            if let Some(b) = as_flag {
                // Switching the picture-text index off here erases its text, as the switch in the app does.
                if key == "ocrIndex" && !b && s.ui_flags.get(key).copied().unwrap_or(false) {
                    let cleared = crate::clear_ocr_index_text(store);
                    store.settings.ui_flags.insert(key.to_string(), b);
                    let out = Outcome::ok(String::new()).mutating_settings();
                    return if cleared { out.mutating().mutating_trash() } else { out };
                }
                s.ui_flags.insert(key.to_string(), b);
            } else if let Some(n) = as_number {
                // "NaN", "inf" and "1e999" parse as numbers but cannot be stored: they are written as null
                // and the whole settings block fails to load.
                let Some(n) = crate::clamp_ui_value(key, n) else {
                    return Outcome::err(4, format!("{key} needs a finite number\n"));
                };
                s.ui_values.insert(key.to_string(), n);
            } else {
                s.ui_texts.insert(key.to_string(), value.to_string());
            }
        }
    }
    Outcome::ok(String::new()).mutating_settings()
}

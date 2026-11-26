use super::*;

// One example prompt as the frontend supplies it: name/text come from i18n.js
// (resolved to whatever language the UI is actually showing), the image is the
// one small embedded asset shared by all languages.
#[derive(Deserialize)]
pub(crate) struct NewExample {
    pub(crate) name: String,
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) image: String,
}

// Seeds the three onboarding examples once, on a genuinely fresh install. Checked and
// flipped atomically under one lock so racing calls (a double invoke from a slow first
// paint) cannot seed twice. A library emptied again by the user does not reseed;
// examples_seeded remembers.
#[tauri::command]
pub(crate) async fn seed_example_prompts(app: AppHandle, state: State<'_, Db>, examples: Vec<NewExample>) -> Result<Vec<Prompt>, String> {
    let created = {
        let mut store = lock(&state);
        if !needs_example_seed(&store) {
            return Ok(Vec::new());
        }
        let mut created = Vec::new();
        for ex in examples {
            let prompt = Prompt {
                id: gen_id(),
                trashed_at: 0,
                name: crate::md_sync::sync_clean_name(&ex.name),
                text: ex.text,
                color: String::new(),
                show_image: !ex.image.is_empty(),
                image: ex.image,
                copy_image: false,
                file_path: String::new(),
                pdf_page: 0,
                icon_path: String::new(),
                caption: String::new(),
                caption_size: 0,
                font: String::new(),
                font_size: 0,
                favorite: false,
                tags: Vec::new(),
                notes: String::new(),
                hotkey: String::new(),
                hotkey_paste: String::new(),
                variants: Vec::new(),
                rotate_mode: String::new(),
                rotate_auto: false,
                media_duration_ms: 0,
                media_width: 0,
                media_height: 0,
                media_size_bytes: 0,
                // Onboarding examples are never OCR-indexed: ocrIndex ships off,
                // and seeding runs before the user has ever seen the switch.
                image_text: String::new(),
                secret: false,
            };
            created.push(prompt);
        }
        seed_examples_core(&mut store, created, |st, original| {
            save_settings_then_rows(&app, st, original, |s| save_prompts(&app, s))
        })?
    };
    rebuild_tray(&app); // Mirrors add_prompt: the tray's recent/fav sections can list these too
    Ok(created)
}

// True only on a first run: an empty library whose examples were never seeded. Anything an
// earlier version stored has prompts or the seeded mark, so an existing install never counts.
pub(crate) fn needs_example_seed(store: &Store) -> bool {
    store.prompts.is_empty() && !store.settings.examples_seeded
}

// Places the seeded examples in the active view, flags the library as seeded and persists the
// settings row and the prompt rows as one unit. A failed write puts the store back exactly as it
// was (nothing seeded, no placement), so a retry cannot duplicate a batch that half landed.
pub(crate) fn seed_examples_core(store: &mut Store, created: Vec<Prompt>, save: impl FnOnce(&Store, &Settings) -> bool) -> Result<Vec<Prompt>, String> {
    let original_settings = store.settings.clone();
    for prompt in &created {
        let view = store.settings.active_view_mut();
        if let Some(cell) = first_free_cell(view) {
            let key = grid_key(view.cols, view.rows);
            view.layouts.entry(key).or_default().insert(prompt.id.clone(), cell);
        }
        view.members.push(prompt.id.clone());
        store.settings.example_prompt_ids.push(prompt.id.clone());
        store.settings.example_prompt_seeds.insert(
            prompt.id.clone(),
            example_seed_fingerprint(&prompt.name, &prompt.text, &prompt.image),
        );
        store.prompts.push(prompt.clone());
    }
    store.settings.examples_seeded = true;
    // A fresh install starts with rotation off. A missing key means "on" everywhere else, so this
    // is the one place that writes it, and only for a store seeded for the first time.
    store.settings.ui_flags.entry("rotatingPrompts".to_string()).or_insert(false);
    // Dictation starts offline: the first microphone click then opens the model window.
    crate::whisper_cmds::seed_default_voice_engine(&mut store.settings, &crate::whisper::system_profile());
    if !save(store, &original_settings) {
        let ids: std::collections::HashSet<&str> = created.iter().map(|p| p.id.as_str()).collect();
        store.prompts.retain(|p| !ids.contains(p.id.as_str()));
        store.settings = original_settings;
        return Err("save-failed".into());
    }
    Ok(created)
}

// Of ids (normally settings.example_prompt_ids), which are still unedited. No entry in
// seeds (seeded before the field existed) counts as unchanged, as does an id whose prompt
// is already gone. Shared by dismiss_example_prompts and example_prompts_pending so they
// cannot disagree.
pub(crate) fn examples_still_pristine<'a>(
    ids: impl IntoIterator<Item = &'a String>,
    seeds: &HashMap<String, u64>,
    prompts: &[Prompt],
) -> Vec<String> {
    ids.into_iter()
        .filter(|id| match seeds.get(*id) {
            None => true,
            Some(&seed) => prompts
                .iter()
                .find(|p| &p.id == *id)
                .map(|p| example_seed_fingerprint(&p.name, &p.text, &p.image) == seed)
                .unwrap_or(true),
        })
        .cloned()
        .collect()
}

// "Remove examples": deletes exactly the ids seed_example_prompts recorded that the user has
// not edited, through the same batch-delete path (to trash) as a manual multi-select
// delete.
#[tauri::command]
pub(crate) async fn dismiss_example_prompts(app: AppHandle, state: State<'_, Db>) -> Result<(), String> {
    let (ids_to_delete, taken_ids, taken_seeds) = {
        let mut store = lock(&state);
        let ids = std::mem::take(&mut store.settings.example_prompt_ids);
        let seeds = std::mem::take(&mut store.settings.example_prompt_seeds);
        (examples_still_pristine(&ids, &seeds, &store.prompts), ids, seeds)
    };
    // The lists were cleared in memory above; nothing else may write the settings soon, so
    // persist the cleared lists here or they come back on the next start.
    let persist = |app: &AppHandle| {
        let store = lock(&state);
        save_settings(app, &store.settings);
    };
    if ids_to_delete.is_empty() {
        persist(&app);
        return Ok(());
    }
    let app_for_save = app.clone();
    let result = batch_prompts(app, state.clone(), ids_to_delete, "delete".to_string(), None, None, None, None, None)
        .await
        .map(|_| ());
    if result.is_err() {
        // The delete did not happen: the examples stay, so the lists naming them must
        // too, or "Remove examples" could never be retried.
        let mut store = lock(&state);
        store.settings.example_prompt_ids = taken_ids;
        store.settings.example_prompt_seeds = taken_seeds;
    } else {
        persist(&app_for_save);
    }
    result
}

// The ids "Remove examples" would actually delete now: the unedited ones that still exist.
// examples_still_pristine alone also lists an id whose prompt the user already deleted by hand,
// which would inflate the button's count.
pub(crate) fn examples_pending_ids<'a>(
    ids: impl IntoIterator<Item = &'a String>,
    seeds: &HashMap<String, u64>,
    prompts: &[Prompt],
) -> Vec<String> {
    let mut out = examples_still_pristine(ids, seeds, prompts);
    out.retain(|id| prompts.iter().any(|p| &p.id == id));
    out
}

// Count for the "Remove examples (n)" button label: how many seeded examples would
// actually be deleted right now, same rule dismiss_example_prompts itself applies.
#[tauri::command(async)]
pub(crate) fn example_prompts_pending(state: State<Db>) -> usize {
    let store = lock(&state);
    examples_pending_ids(&store.settings.example_prompt_ids, &store.settings.example_prompt_seeds, &store.prompts).len()
}

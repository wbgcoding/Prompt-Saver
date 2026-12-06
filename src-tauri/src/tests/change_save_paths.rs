use super::*;
use std::cell::Cell;

// The decisions of the one-prompt save (write_change and the two-step path around it) and of the
// restore, kept apart from the app handle so each branch is reachable here, and the wait that
// keeps a background close from holding the data file under a rename or a remove.

fn src(text: &str) -> String {
    text.replace("\r\n", "\n")
}

// ---- Which way a one-prompt save goes ----

#[test]
fn a_blocked_folder_fails_a_rows_only_save_and_sends_a_combined_one_apart() {
    assert_eq!(precheck(true, false, true, false), Some(Saved::Failed));
    assert_eq!(precheck(true, true, true, false), Some(Saved::Apart), "the two-step path reports the failure itself");
    // Blocked wins over every other reason.
    assert_eq!(precheck(true, false, false, true), Some(Saved::Failed));
}

#[test]
fn a_prompt_out_of_place_or_rows_still_owed_take_the_full_save() {
    assert_eq!(precheck(false, false, false, false), Some(Saved::Apart), "the changed prompt is not where it should be");
    assert_eq!(precheck(false, true, true, true), Some(Saved::Apart), "an earlier prompt write is still owed");
    assert_eq!(precheck(false, false, true, false), None, "otherwise the narrow write goes ahead");
    assert_eq!(precheck(false, true, true, false), None);
}

#[test]
fn locked_or_owed_settings_are_saved_after_the_rows() {
    assert!(settings_go_apart(true, false));
    assert!(settings_go_apart(false, true));
    assert!(settings_go_apart(true, true));
    assert!(!settings_go_apart(false, false));
}

#[test]
fn the_write_outcome_maps_to_done_failed_or_apart() {
    assert_eq!(saved_of::<()>(&None), Saved::Failed, "a write that failed for good");
    assert_eq!(saved_of::<()>(&Some(None)), Saved::Apart, "the narrow write declined, nothing written");
    assert_eq!(saved_of(&Some(Some(()))), Saved::Done);
}

#[test]
fn only_a_combined_save_that_went_through_or_failed_settles_the_settings() {
    assert_eq!(settle_of(true, &Saved::Done), Some(SettingsWrite::Written));
    assert_eq!(settle_of(true, &Saved::Failed), Some(SettingsWrite::Failed));
    assert_eq!(settle_of(true, &Saved::Apart), None, "handed on: the two-step path writes them");
    for saved in [Saved::Done, Saved::Failed, Saved::Apart] {
        assert_eq!(settle_of(false, &saved), None, "a rows-only save settles nothing");
    }
}

#[test]
fn the_write_that_belongs_to_a_saved_change_runs_on_its_own_connection() {
    let ran = Cell::new(0);
    let also = |_: &Connection| ran.set(ran.get() + 1);
    let open = || Some(Connection::open_in_memory().unwrap());
    assert!(run_also(true, Some(&also), open));
    assert_eq!(ran.get(), 1);
    // A change that did not save runs nothing and never opens a connection.
    assert!(!run_also(false, Some(&also), || panic!("must not open")));
    assert_eq!(ran.get(), 1);
    // No connection: skipped, the save still counts.
    assert!(run_also(true, Some(&also), || None));
    assert_eq!(ran.get(), 1);
    // Nothing to run: no connection is opened.
    assert!(run_also(true, None, || panic!("must not open")));
}

#[test]
fn the_apart_and_failed_branches_are_wired_through_the_helpers() {
    let save = src(include_str!("../store_save.rs"));
    let apart = save.split("pub(crate) fn save_settings_and_change").nth(1).unwrap().split("fn save_change").next().unwrap();
    assert!(apart.contains("settings_go_apart(SETTINGS_LOCKED.load(Ordering::Relaxed), persist_pending(\"settings\"))"));
    assert!(apart.contains("run_also(saved, also, || db_conn(app))"));
    let write = save.split("fn write_change").nth(1).unwrap().split("pub(crate) fn save_trash").next().unwrap();
    assert!(write.contains("precheck(data_dir_write_blocked(app) || store.prompts_locked, settings.is_some(), row.is_some(), persist_pending_prompt_data())"));
    assert!(write.contains("saved_of(&outcome)"));
    assert!(write.contains("settle_of(settings.is_some(), &saved)"));
}

// ---- A restore re-arms the accelerators only when the prompt has one ----

fn trashed(prompt: Prompt) -> Store {
    let mut settings = Settings::default();
    settings.migrate();
    Store {
        prompts: Vec::new(),
        trash: vec![prompt],
        settings,
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    }
}

fn restored_hotkey(prompt: Prompt) -> String {
    let id = prompt.id.clone();
    let mut store = trashed(prompt);
    restore_trashed_core(&mut store, &id, |_| true).unwrap();
    let back = store.prompts.last().unwrap().clone();
    slim_prompts(std::slice::from_ref(&back), None).remove(0).hotkey
}

#[test]
fn a_restored_prompt_with_a_hotkey_re_arms_the_accelerators_and_one_without_leaves_them() {
    let with = Prompt { hotkey: "Ctrl+Alt+7".into(), ..test_prompt("keyed") };
    let key = restored_hotkey(with);
    assert_eq!(key, "Ctrl+Alt+7", "the restored prompt still carries its hotkey");
    assert!(restore_rearms_hotkeys(&key));
    let without = restored_hotkey(test_prompt("plain"));
    assert!(without.is_empty());
    assert!(!restore_rearms_hotkeys(&without));
}

#[test]
fn restore_prompt_asks_the_helper_before_it_re_arms() {
    let trash = src(include_str!("../trash.rs"));
    let body = trash.split("pub(crate) async fn restore_prompt").nth(1).unwrap().split("pub(crate) fn restore_rearms_hotkeys").next().unwrap();
    let ask = body.find("if !restore_rearms_hotkeys(&restored.hotkey)").expect("the decision goes through the helper");
    let arm = body.find("rearm_hotkeys(&app)").expect("a restored hotkey is re-armed");
    assert!(ask < arm, "the helper decides before the accelerators are touched");
    assert_eq!(body.matches("rearm_hotkeys(&app)").count(), 1);
}

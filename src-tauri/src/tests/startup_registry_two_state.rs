use super::*;
use super::diff_writes_common::*;

#[test]
fn two_state_change_success_changes_both_sides() {
    let mut w = TwoStateWorld { setting: false, os: None, save_fails: false, os_fails: false, restore_save_fails: false };
    run_two_state(&mut w, true).unwrap();
    assert!(w.setting);
    assert_eq!(w.os.as_deref(), Some("new-true"));
}

#[test]
fn two_state_change_keeps_both_old_when_the_save_fails() {
    let mut w = TwoStateWorld { setting: false, os: Some("old".into()), save_fails: true, os_fails: false, restore_save_fails: false };
    assert_eq!(run_two_state(&mut w, true).unwrap_err(), "save-failed");
    assert!(!w.setting);
    assert_eq!(w.os.as_deref(), Some("old"), "the registry is not touched when the setting did not save");
}

#[test]
fn two_state_change_keeps_both_old_when_the_registry_fails_after_the_save() {
    let mut w = TwoStateWorld { setting: false, os: Some("old".into()), save_fails: false, os_fails: true, restore_save_fails: false };
    assert_eq!(run_two_state(&mut w, true).unwrap_err(), "registry");
    assert!(!w.setting, "the saved setting is put back");
    assert_eq!(w.os.as_deref(), Some("old"), "a half-applied registry change is put back");
    let mut w = TwoStateWorld { setting: true, os: None, save_fails: false, os_fails: true, restore_save_fails: false };
    assert!(run_two_state(&mut w, false).is_err());
    assert!(w.setting);
    assert_eq!(w.os, None);
}

#[test]
fn registry_owner_tells_this_copy_from_another() {
    let here = r"C:\Apps\Prompt Saver\prompt-saver.exe";
    let exists = |p: &str| p.to_lowercase().contains("other");
    assert_eq!(registry_owner(None, here, exists), RegistryOwner::Missing);
    assert_eq!(registry_owner(Some(r#""C:\Apps\Prompt Saver\prompt-saver.exe" --minimized"#), here, exists), RegistryOwner::ThisExe);
    assert_eq!(registry_owner(Some(r#""c:/apps/prompt saver/PROMPT-SAVER.EXE" "%1""#), here, exists), RegistryOwner::ThisExe);
    assert_eq!(registry_owner(Some(r#""D:\other\prompt-saver.exe""#), here, exists), RegistryOwner::OtherExe);
    assert_eq!(registry_owner(Some(r#""E:\moved\prompt-saver.exe""#), here, exists), RegistryOwner::Gone);
    assert_eq!(registry_owner(Some(""), here, exists), RegistryOwner::Missing);
}

#[test]
fn the_settings_switch_follows_what_windows_backs() {
    use EffectiveSync::*;
    use RegistryOwner::*;
    for owner in [Missing, ThisExe, Gone, OtherExe] {
        for tm_disabled in [false, true] {
            for setting_on in [false, true] {
                let backed = owner == ThisExe && !tm_disabled;
                let want = match (backed, setting_on) {
                    (false, true) => SettingOff,
                    (true, false) => SettingOnAndRefresh,
                    _ => Keep,
                };
                assert_eq!(
                    effective_sync(owner, tm_disabled, setting_on, true),
                    want,
                    "owner={owner:?} tm_disabled={tm_disabled} setting_on={setting_on}"
                );
            }
        }
    }
    // The case behind the rule: a boot turned the setting off, the person then enabled the
    // entry again in Task Manager.
    assert_eq!(effective_sync(ThisExe, false, false, true), SettingOnAndRefresh);
}

#[test]
fn demo_or_locked_settings_never_refresh_the_real_run_entry() {
    use EffectiveSync::*;
    use RegistryOwner::*;
    // The real entry is ours and enabled while the stored setting is the in-memory default
    // (off): turning it on and rewriting the value would drop the real start-minimized flag.
    assert_eq!(effective_sync(ThisExe, false, false, false), Keep);
    for owner in [Missing, ThisExe, Gone, OtherExe] {
        for tm_disabled in [false, true] {
            assert_ne!(effective_sync(owner, tm_disabled, false, false), SettingOnAndRefresh);
        }
    }
}

#[test]
fn boot_reconcile_only_writes_and_never_removes() {
    use BootAutostart::*;
    use RegistryOwner::*;
    for owner in [Missing, ThisExe, Gone, OtherExe] {
        for demo in [false, true] {
            for setting_on in [false, true] {
                for tm_disabled in [false, true] {
                    let got = boot_reconcile_action(setting_on, demo, owner, tm_disabled);
                    let want = if demo || owner == OtherExe || !setting_on {
                        Nothing
                    } else if tm_disabled {
                        TurnSettingOff
                    } else {
                        Write
                    };
                    assert_eq!(got, want, "setting_on={setting_on} demo={demo} owner={owner:?} tm_disabled={tm_disabled}");
                }
            }
        }
    }
}

#[test]
fn startup_approved_bytes_tell_disabled_from_enabled() {
    let with = |first: u8| {
        let mut b = vec![0u8; 12];
        b[0] = first;
        b
    };
    assert!(!startup_approved_disabled(None));
    assert!(!startup_approved_disabled(Some(&[])));
    for enabled in [0x02u8, 0x06] {
        assert!(!startup_approved_disabled(Some(&with(enabled))), "{enabled:#x} is enabled");
    }
    for disabled in [0x03u8, 0x07] {
        assert!(startup_approved_disabled(Some(&with(disabled))), "{disabled:#x} is disabled");
    }
}

#[test]
fn switching_off_leaves_another_copys_entry_alone() {
    use RegistryOwner::*;
    assert!(skip_registry_removal(false, OtherExe));
    assert!(!skip_registry_removal(false, ThisExe));
    assert!(!skip_registry_removal(false, Gone));
    assert!(!skip_registry_removal(false, Missing));
    assert!(!skip_registry_removal(true, OtherExe), "switching on is never skipped");
}

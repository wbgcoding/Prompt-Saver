use super::*;
use crate::audio::MicDevice;
use crate::mic_choice::{plain_name, remember, resolve, stored};

fn devices(list: &[(&str, &str)]) -> Vec<MicDevice> {
    list.iter().map(|(id, name)| MicDevice { id: id.to_string(), name: name.to_string() }).collect()
}

#[test]
fn mic_choice_follows_the_name_when_the_id_changed() {
    let d = devices(&[("a", "Mikrofon (Webcam)"), ("new", "Mikrofon (2- USB Audio)")]);
    let found = |id: &str, name: &str| resolve(&d, id, name).map(|m| m.id.as_str());
    assert_eq!(found("a", "Mikrofon (2- USB Audio)"), Some("a"), "a connected id wins over any name");
    assert_eq!(found("old", "Mikrofon (2- USB Audio)"), Some("new"));
    assert_eq!(found("old", "Mikrofon (USB Audio)"), Some("new"), "the number Windows adds does not count");
    assert_eq!(found("old", "Mikrofon (Headset)"), None);
    assert_eq!(found("old", ""), None);
    assert_eq!(found("", "Mikrofon (Webcam)"), None, "the Windows default stays the default");
}

#[test]
fn mic_choice_prefers_the_exact_name() {
    let d = devices(&[("one", "Mic (USB)"), ("two", "Mic (2- USB)")]);
    assert_eq!(resolve(&d, "old", "Mic (2- USB)").map(|m| m.id.as_str()), Some("two"));
}

#[test]
fn mic_plain_name_only_drops_the_windows_number() {
    assert_eq!(plain_name("Mikrofon (12- Größe 3- x)"), "mikrofon (größe 3- x)");
    assert_eq!(plain_name("2- Headset"), "headset");
    assert_eq!(plain_name("2nd Mic (4K Cam)"), "2nd mic (4k cam)");
    assert_eq!(plain_name("(2- "), "(");
}

#[test]
fn mic_choice_is_kept_and_never_overwrites_a_newer_pick() {
    let mut s = Settings::default();
    s.ui_texts.insert("voiceMic".into(), "old".into());
    assert!(remember(&mut s, "voiceMic", "old", "new", "Mic"));
    assert_eq!(stored(&s, "voiceMic"), ("new".to_string(), "Mic".to_string()));
    assert!(!remember(&mut s, "voiceMic", "new", "new", "Mic"), "nothing to write twice");
    assert!(!remember(&mut s, "voiceMic", "old", "other", "Other"), "the choice changed meanwhile");
    assert_eq!(stored(&s, "voiceMic").0, "new");
    assert!(!remember(&mut s, "voiceLang", "", "x", "y"), "only microphone rows");
}

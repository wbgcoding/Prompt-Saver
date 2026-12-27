// The chosen microphone, kept by name as well as by id. Windows gives a microphone a new endpoint
// id when it is plugged into another port or its driver is installed again, so an id alone loses
// the choice; the name finds the same device again.
use crate::audio::MicDevice;
use crate::Settings;

// The settings that hold a microphone id, each with the row its name is kept in.
pub(crate) const MIC_ROWS: [(&str, &str); 2] = [("voiceMic", "voiceMicName"), ("recMicDevice", "recMicDeviceName")];

// Windows numbers a device it has seen before: "Microphone (2- USB Audio)" is "Microphone (USB Audio)".
pub(crate) fn plain_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    let mut at_start = true;
    while let Some(c) = rest.chars().next() {
        if at_start {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 {
                if let Some(after) = rest[digits..].strip_prefix("- ") {
                    rest = after;
                    at_start = false;
                    continue;
                }
            }
        }
        at_start = c == '(';
        out.extend(c.to_lowercase());
        rest = &rest[c.len_utf8()..];
    }
    out.trim().to_string()
}

// The device a stored choice means: the same id, else the same name, else the same name without
// the number Windows puts in front.
pub(crate) fn resolve<'a>(devices: &'a [MicDevice], id: &str, name: &str) -> Option<&'a MicDevice> {
    if id.is_empty() {
        return None;
    }
    if let Some(d) = devices.iter().find(|d| d.id == id) {
        return Some(d);
    }
    if name.is_empty() {
        return None;
    }
    let plain = plain_name(name);
    devices.iter().find(|d| d.name == name).or_else(|| devices.iter().find(|d| plain_name(&d.name) == plain))
}

// Whether a found device is the chosen one: the same id or exactly the same name. One that matches
// only without the Windows number may be its twin; it serves this run and the choice stays.
pub(crate) fn is_the_choice(found: (&str, &str), id: &str, name: &str) -> bool {
    found.0 == id || found.1 == name
}

// What the settings say about one choice: the id and the name, both empty for the Windows default.
pub(crate) fn stored(settings: &Settings, id_key: &str) -> (String, String) {
    let text = |k: &str| settings.ui_texts.get(k).cloned().unwrap_or_default();
    let name_key = MIC_ROWS.iter().find(|(id, _)| *id == id_key).map_or("", |(_, name)| *name);
    (text(id_key), text(name_key))
}

// Writes a found device into the settings. False when nothing changed, or when the choice was
// changed while the devices were listed (`was` is the id the search started from).
pub(crate) fn remember(settings: &mut Settings, id_key: &str, was: &str, id: &str, name: &str) -> bool {
    let Some((_, name_key)) = MIC_ROWS.iter().find(|(k, _)| *k == id_key) else { return false };
    let now = stored(settings, id_key);
    if now.0 != was || (now.0 == id && now.1 == name) {
        return false;
    }
    settings.ui_texts.insert(id_key.to_string(), id.to_string());
    settings.ui_texts.insert(name_key.to_string(), name.to_string());
    true
}

// The microphone to open for one setting right now. A device that is not connected keeps its place
// in the settings and the Windows default stands in for it (empty id).
#[cfg(windows)]
pub(crate) fn current(app: &tauri::AppHandle, id_key: &str) -> (String, Option<String>) {
    use tauri::Manager;
    let state = app.state::<crate::Db>();
    let (id, _) = stored(&crate::lock(&state).settings, id_key);
    if id.is_empty() {
        return (id, crate::audio::default_mic_name());
    }
    let devices = crate::audio::list_mic_devices();
    match refresh_row(app, &devices, id_key) {
        Some((id, name)) => (id, Some(name)),
        None => (String::new(), crate::audio::default_mic_name()),
    }
}

// Finds one choice among the connected devices and keeps what was learned. The store is released
// while Windows is asked.
#[cfg(windows)]
fn refresh_row(app: &tauri::AppHandle, devices: &[MicDevice], id_key: &str) -> Option<(String, String)> {
    use tauri::Manager;
    let state = app.state::<crate::Db>();
    let (id, mut name) = stored(&crate::lock(&state).settings, id_key);
    if id.is_empty() {
        return None;
    }
    // A choice stored without a name: Windows still knows the name of a device that is gone.
    if name.is_empty() && !devices.iter().any(|d| d.id == id) {
        name = crate::audio::device_name(&id).unwrap_or_default();
    }
    let found = resolve(devices, &id, &name).map(|d| (d.id.clone(), d.name.clone()));
    let chosen = found.clone().filter(|(i, n)| is_the_choice((i, n), &id, &name));
    let (new_id, new_name) = chosen.unwrap_or_else(|| (id.clone(), name));
    let mut store = crate::lock(&state);
    if remember(&mut store.settings, id_key, &id, &new_id, &new_name) {
        crate::save_settings(app, &store.settings);
    }
    found
}

// Brings both choices up to date with the connected devices and returns the rows as they stand now.
#[cfg(windows)]
#[tauri::command(async)]
pub(crate) fn refresh_mic_choices(app: tauri::AppHandle) -> std::collections::HashMap<String, String> {
    use tauri::Manager;
    let devices = crate::audio::list_mic_devices();
    for (id_key, _) in MIC_ROWS {
        refresh_row(&app, &devices, id_key);
    }
    let state = app.state::<crate::Db>();
    let store = crate::lock(&state);
    MIC_ROWS.iter().flat_map(|(id, name)| [*id, *name])
        .filter_map(|k| store.settings.ui_texts.get(k).map(|v| (k.to_string(), v.clone())))
        .collect()
}

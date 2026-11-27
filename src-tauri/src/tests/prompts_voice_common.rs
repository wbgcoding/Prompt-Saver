use super::*;

// ---- The prompt list the window gets, and what a save may do to an image ----

pub(super) const TEST_PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg==";

pub(super) fn prompt_with_image() -> Prompt {
    serde_json::from_str(&format!(
        r#"{{"id":"p1","name":"Screenshot","text":"body","image":"{TEST_PNG}","show_image":true}}"#
    ))
    .expect("prompt fixture")
}

// ---- Takeover offer must not be hidden by the onboarding examples ----

pub(super) fn prompt_named(id: &str) -> Prompt {
    serde_json::from_str(&format!(r#"{{"id":"{id}","name":"n","text":"t"}}"#))
        .expect("prompt fixture")
}

pub(super) const OCR_PREFIX: &str = "Language.OCR~~~";
pub(super) const SPEECH_PREFIX: &str = "Language.Speech~~~";

// ---- Kind-generalized language-pack elevation ----

// start_request keeps one pending nonce per kind: the tests that start requests take turns.
#[cfg(windows)]
pub(super) static ELEVATION_REQUEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(super) fn real_png_data_url() -> String {
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 255, 255, 255])))
        .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
        .expect("png fixture");
    format!("data:image/png;base64,{}", base64_encode(&bytes))
}

pub(super) fn image_text_prompt(id: &str, image_text: &str) -> Prompt {
    let mut p = test_prompt(id);
    p.image_text = image_text.into();
    p
}

// ---- Colour-picker history ----

// PICK_HISTORY is one process-wide list: the tests that fill and clear it take turns.
pub(super) static PICK_HISTORY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

//
// The writers are stood in for by closures: `settings_fails` makes the settings write return
// false (a real write failure, not a locked row), `rows_called` records whether the prompt
// rows were written at all.

pub(super) fn paired_fixture() -> Store {
    let mut settings = Settings::default();
    settings.migrate();
    Store { prompts: Vec::new(), trash: Vec::new(), settings, prompts_locked: false, search_index: Default::default(), written: Default::default() }
}

pub(super) fn paired_save<'a>(settings_fails: bool, rows_fail: bool, rows_called: &'a std::cell::Cell<bool>, undone: &'a std::cell::Cell<bool>) -> impl Fn(&Store, &Settings) -> bool + 'a {
    move |_st, _orig| {
        save_pair_or_undo_first(
            || !settings_fails,
            || {
                rows_called.set(true);
                !rows_fail
            },
            || undone.set(true),
        )
    }
}

pub(super) fn engine_profile(avx2: bool) -> SystemProfile {
    SystemProfile { physical_cores: 4, logical_cores: 8, ram_gb: 16, avx2 }
}

pub(super) fn fn_body<'a>(src: &'a str, signature: &str) -> &'a str {
    let at = src.find(signature).unwrap_or_else(|| panic!("{signature} not found"));
    let rest = &src[at..];
    &rest[..rest.find("\n}\n").unwrap_or(rest.len())]
}

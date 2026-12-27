use super::*;
use super::prompts_voice_common::*;

// Pure text-logic tests for ocr_join_lines: no Windows API involved, so
// these run on any platform via plain `cargo test --lib`.
#[test]
fn ocr_join_lines_joins_a_wrapped_sentence() {
    let lines = vec!["This line wraps".to_string(), "into the next one.".to_string()];
    assert_eq!(ocr_join_lines(&lines), "This line wraps into the next one.");
}

#[test]
fn ocr_join_lines_keeps_complete_sentences_separate() {
    let lines = vec!["First sentence.".to_string(), "Second sentence.".to_string()];
    assert_eq!(ocr_join_lines(&lines), "First sentence.\nSecond sentence.");
}

#[test]
fn ocr_join_lines_blank_line_separates_paragraphs() {
    let lines = vec![
        "Paragraph one.".to_string(),
        "".to_string(),
        "Paragraph two.".to_string(),
    ];
    assert_eq!(ocr_join_lines(&lines), "Paragraph one.\n\nParagraph two.");
}

#[test]
fn ocr_join_lines_empty_input_yields_empty_string() {
    let lines: Vec<String> = vec![];
    assert_eq!(ocr_join_lines(&lines), "");
}

// An image whose lines all come back empty must assemble to a genuinely
// empty string (a whitespace-only join, e.g. "\n\n", used to slip through
// and open the result dialog with nothing visible in it).
#[test]
fn ocr_assemble_text_all_empty_lines_yields_empty_string() {
    let lines = vec!["".to_string(), "".to_string()];
    assert_eq!(ocr_assemble_text(&lines, false), "");
    assert_eq!(ocr_assemble_text(&lines, true), "");
}

#[test]
fn ocr_assemble_text_trims_surrounding_whitespace_from_real_text() {
    let lines = vec!["  Hello world  ".to_string()];
    assert_eq!(ocr_assemble_text(&lines, false), "Hello world");
}

// A hyphen is not sentence-ending punctuation, so a hyphen-wrapped word is
// space-joined the same as any other mid-sentence wrap: there is no special
// dehyphenation: one rule, no script-specific cases.
#[test]
fn ocr_join_lines_hyphenated_wrap_gets_a_plain_space_join() {
    let lines = vec!["This is a hyphen-".to_string(), "ated example.".to_string()];
    assert_eq!(ocr_join_lines(&lines), "This is a hyphen- ated example.");
}

// Right-to-left scripts are not special-cased: the same edge-only rule applies,
// and it never assumes an LTR character order, so a joined Arabic line is
// untouched beyond the same whitespace handling as any other script.
#[test]
fn ocr_join_lines_right_to_left_script_is_not_reordered() {
    let lines = vec!["مرحبا بالعالم".to_string()];
    assert_eq!(ocr_join_lines(&lines), "مرحبا بالعالم");
}

// Capability-name allowlist: the gate everything in
// ocr_install_language relies on. Valid, realistic tags pass; anything
// malformed or injection-flavored is rejected outright.
#[test]
fn ocr_capability_name_accepts_realistic_tags() {
    for name in [
        "Language.OCR~~~de-DE~0.0.1.0",
        "Language.OCR~~~en-US~0.0.1.0",
        "Language.OCR~~~ja-JP~0.0.1.0",
        "Language.OCR~~~zh-Hans-CN~0.0.1.0",
    ] {
        assert!(ocr_capability_name_is_well_formed(OCR_PREFIX, name), "expected {name} to be accepted");
    }
}

// The whole point of this fix: a real speech capability name (the
// exact shape voice_install_language actually gets called with) used to be
// rejected outright because the check hardcoded the OCR prefix regardless
// of kind, so no speech language pack could ever be installed.
#[test]
fn ocr_capability_name_accepts_speech_names_with_the_speech_prefix() {
    assert!(ocr_capability_name_is_well_formed(SPEECH_PREFIX, "Language.Speech~~~de-DE~0.0.1.0"));
}

// No cross-wiring between the two: an OCR-shaped name must not pass under
// the speech prefix and vice versa.
#[test]
fn ocr_capability_name_rejects_the_other_kinds_prefix() {
    assert!(!ocr_capability_name_is_well_formed(SPEECH_PREFIX, "Language.OCR~~~de-DE~0.0.1.0"));
    assert!(!ocr_capability_name_is_well_formed(OCR_PREFIX, "Language.Speech~~~de-DE~0.0.1.0"));
}

#[test]
fn ocr_capability_name_rejects_the_spec_example_payload() {
    assert!(!ocr_capability_name_is_well_formed(OCR_PREFIX, "Language.OCR~~~de-DE~0.0.1.0; rm -rf"));
}

#[test]
fn ocr_capability_name_rejects_command_injection_payloads() {
    for name in [
        "Language.OCR~~~de-DE~0.0.1.0;whoami",
        "Language.OCR~~~de-DE~0.0.1.0`whoami`",
        "Language.OCR~~~de-DE~0.0.1.0|whoami",
        "Language.OCR~~~de-DE~0.0.1.0\nwhoami",
    ] {
        assert!(!ocr_capability_name_is_well_formed(OCR_PREFIX, name), "expected {name} to be rejected");
    }
}

#[test]
fn ocr_capability_name_rejects_empty_string() {
    assert!(!ocr_capability_name_is_well_formed(OCR_PREFIX, ""));
}

#[test]
fn ocr_capability_name_rejects_missing_prefix() {
    assert!(!ocr_capability_name_is_well_formed(OCR_PREFIX, "de-DE~0.0.1.0"));
}

#[test]
fn ocr_capability_name_rejects_wrong_trailing_version() {
    assert!(!ocr_capability_name_is_well_formed(OCR_PREFIX, "Language.OCR~~~de-DE~1.0.0.0"));
}

#[test]
fn ocr_capability_name_rejects_a_tag_over_12_chars() {
    assert!(!ocr_capability_name_is_well_formed(OCR_PREFIX, "Language.OCR~~~thirteenchars~0.0.1.0"));
}

#[test]
fn ocr_capability_name_rejects_tag_chars_outside_the_allowed_class() {
    assert!(!ocr_capability_name_is_well_formed(OCR_PREFIX, "Language.OCR~~~de_DE~0.0.1.0"));
    assert!(!ocr_capability_name_is_well_formed(OCR_PREFIX, "Language.OCR~~~de DE~0.0.1.0"));
}

// Same allowlist string, as a tag extractor: pulls the tag back out of an
// already-valid name.
#[test]
fn ocr_tag_from_capability_name_extracts_the_tag() {
    assert_eq!(ocr_tag_from_capability_name(OCR_PREFIX, "Language.OCR~~~de-DE~0.0.1.0"), Some("de-DE".to_string()));
    assert_eq!(ocr_tag_from_capability_name(OCR_PREFIX, "not-a-capability-name"), None);
}

// The same extraction under the speech prefix: this used to always
// return None for a real speech name (empty tag -> every speech install's
// result/script file collided under the same "-voice-install-.json" path).
#[test]
fn ocr_tag_from_capability_name_extracts_the_tag_for_speech() {
    assert_eq!(ocr_tag_from_capability_name(SPEECH_PREFIX, "Language.Speech~~~de-DE~0.0.1.0"), Some("de-DE".to_string()));
}

// PowerShell `Get-WindowsCapability | ConvertTo-Json` output parsing --
// fixed sample strings standing in for the three shapes PowerShell actually
// produces.
#[test]
fn ocr_parse_capabilities_json_handles_a_single_object() {
    let json = r#"{
            "Name": "Language.OCR~~~de-DE~0.0.1.0",
            "State": "Installed",
            "Version": "0.0.1.0",
            "DownloadSize": 12345678,
            "InstallSize": 23456789
        }"#;
    let caps = ocr_parse_capabilities_json(OCR_PREFIX, json).unwrap();
    assert_eq!(caps.len(), 1);
    assert_eq!(caps[0].name, "Language.OCR~~~de-DE~0.0.1.0");
    assert_eq!(caps[0].tag, "de-DE");
    assert_eq!(caps[0].state, "Installed");
    assert_eq!(caps[0].version, "0.0.1.0");
    assert_eq!(caps[0].download_size, Some(12345678));
    assert_eq!(caps[0].install_size, Some(23456789));
}

#[test]
fn ocr_parse_capabilities_json_handles_an_array() {
    let json = r#"[
            {
                "Name": "Language.OCR~~~de-DE~0.0.1.0",
                "State": "NotPresent",
                "Version": "0.0.1.0",
                "DownloadSize": 12345678,
                "InstallSize": 23456789
            },
            {
                "Name": "Language.OCR~~~en-US~0.0.1.0",
                "State": "Installed",
                "Version": "0.0.1.0",
                "DownloadSize": 9999999,
                "InstallSize": 8888888
            }
        ]"#;
    let caps = ocr_parse_capabilities_json(OCR_PREFIX, json).unwrap();
    assert_eq!(caps.len(), 2);
    assert_eq!(caps[0].tag, "de-DE");
    assert_eq!(caps[0].state, "NotPresent");
    assert_eq!(caps[1].tag, "en-US");
    assert_eq!(caps[1].state, "Installed");
}

// An already-installed capability commonly has no DownloadSize/InstallSize
// at all: that must become None, never Some(0) or a panic.
#[test]
fn ocr_parse_capabilities_json_missing_size_becomes_none() {
    let json = r#"{
            "Name": "Language.OCR~~~fr-FR~0.0.1.0",
            "State": "Installed",
            "Version": "0.0.1.0",
            "DownloadSize": null,
            "InstallSize": null
        }"#;
    let caps = ocr_parse_capabilities_json(OCR_PREFIX, json).unwrap();
    assert_eq!(caps.len(), 1);
    assert_eq!(caps[0].download_size, None);
    assert_eq!(caps[0].install_size, None);
}

// Real capture from a VM: `State` comes back as a bare integer, `Version` as
// JSON null, and DownloadSize/InstallSize as a literal 0 rather than absent
//: none of which the original hand-authored fixtures above (a wrong guess
// at the real shape, not tested against actual PowerShell output) exercised.
// A second-opinion review + a real VM capture both caught this; the
// automated suite passed the whole time regardless. State 4 = Installed
// (confirmed against a capability independently proven installed by using
// it for real OCR), 0 = NotPresent.
#[test]
fn ocr_parse_capabilities_json_handles_the_real_numeric_shape() {
    let json = r#"[
            { "Name": "Language.OCR~~~de-DE~0.0.1.0", "State": 4, "Version": null, "DownloadSize": 0, "InstallSize": 0 },
            { "Name": "Language.OCR~~~fr-FR~0.0.1.0", "State": 0, "Version": null, "DownloadSize": 0, "InstallSize": 0 },
            { "Name": "Language.OCR~~~ar-SA~0.0.1.0", "State": 4, "Version": null, "DownloadSize": 0, "InstallSize": 1053812 }
        ]"#;
    let caps = ocr_parse_capabilities_json(OCR_PREFIX, json).unwrap();
    assert_eq!(caps.len(), 3);
    assert_eq!(caps[0].state, "Installed");
    assert_eq!(caps[0].version, "");
    assert_eq!(caps[0].download_size, None);
    assert_eq!(caps[0].install_size, None); // literal 0 is "not reported", not a real zero-byte install
    assert_eq!(caps[1].state, "NotPresent");
    assert_eq!(caps[2].state, "Installed");
    assert_eq!(caps[2].install_size, Some(1053812)); // a real nonzero size still comes through
}

// An unrecognized numeric state code must not be mistaken for Installed --
// understating readiness is the safe direction to be wrong in.
#[test]
fn ocr_parse_capabilities_json_unknown_numeric_state_is_not_present() {
    let json = r#"{ "Name": "Language.OCR~~~de-DE~0.0.1.0", "State": 2, "Version": null, "DownloadSize": 0, "InstallSize": 0 }"#;
    let caps = ocr_parse_capabilities_json(OCR_PREFIX, json).unwrap();
    assert_eq!(caps[0].state, "NotPresent");
}

// Parsed under the speech prefix, a real speech capability entry gets
// its tag too: this used to come out empty for every single row (the
// shared parser hardcoded the OCR prefix), which is why "manage languages"
// showed a blank/garbage label for every speech language even before an
// install was ever attempted.
#[test]
fn ocr_parse_capabilities_json_extracts_the_tag_for_speech_entries() {
    let json = r#"{ "Name": "Language.Speech~~~de-DE~0.0.1.0", "State": "Installed", "Version": "0.0.1.0", "DownloadSize": null, "InstallSize": null }"#;
    let caps = ocr_parse_capabilities_json(SPEECH_PREFIX, json).unwrap();
    assert_eq!(caps[0].tag, "de-DE");
}

// "Updatable?" decision: table-driven per the spec's five cases.
#[test]
fn ocr_lang_needs_update_table() {
    let installed = |v: &str| Some(OcrCapSnapshot { version: v.to_string(), installed: true });
    let not_installed = |v: &str| Some(OcrCapSnapshot { version: v.to_string(), installed: false });

    // same version + Installed -> not updatable
    assert!(!ocr_lang_needs_update(installed("0.0.1.0").as_ref(), "Installed", "0.0.1.0"));
    // different version + Installed -> updatable
    assert!(ocr_lang_needs_update(installed("0.0.1.0").as_ref(), "Installed", "0.0.2.0"));
    // previously Installed, now NotPresent -> updatable
    assert!(ocr_lang_needs_update(installed("0.0.1.0").as_ref(), "NotPresent", "0.0.1.0"));
    // never-installed NotPresent (a remembered-but-never-installed snapshot) -> not updatable
    assert!(!ocr_lang_needs_update(not_installed("0.0.1.0").as_ref(), "NotPresent", "0.0.1.0"));
    // first-time-seen language, no previous snapshot at all -> not updatable
    assert!(!ocr_lang_needs_update(None, "NotPresent", "0.0.1.0"));
}

#[cfg(windows)]
fn lang_snap(version: &str) -> HashMap<String, OcrCapSnapshot> {
    HashMap::from([("de-DE".to_string(), OcrCapSnapshot { version: version.to_string(), installed: true })])
}

// A round that put a notice out records nothing: the update stays due after a restart until the
// user answers, and the next-check time does not move.
#[cfg(windows)]
#[test]
fn lang_round_with_a_notice_out_persists_nothing() {
    let mut settings = Settings::default();
    lang_save_snapshots(&mut settings, ocr::CapKind::Ocr, &lang_snap("0.0.1.0"));
    let before = settings.ui_texts.clone();
    assert!(!lang_settle_round(&mut settings, ocr::CapKind::Ocr, 1_000, true, &lang_snap("0.0.2.0")));
    assert_eq!(settings.ui_texts, before);
    let kept = lang_load_snapshots(&settings, ocr::CapKind::Ocr);
    assert_eq!(kept["de-DE"].version, "0.0.1.0");
}

#[cfg(windows)]
#[test]
fn lang_quiet_round_saves_the_snapshot_and_waits_a_check_interval() {
    let mut settings = Settings::default();
    assert!(lang_settle_round(&mut settings, ocr::CapKind::Speech, 1_000, false, &lang_snap("0.0.2.0")));
    assert_eq!(lang_load_snapshots(&settings, ocr::CapKind::Speech)["de-DE"].version, "0.0.2.0");
    let next: u64 = settings.ui_texts[&lang_next_check_key(ocr::CapKind::Speech)].parse().unwrap();
    assert_eq!(next, 1_000 + (VOICE_LANG_CHECK_H * 3600.0) as u64);
}

// Later only waits the snooze time: the update is still due afterwards. Opening the manage dialog
// records the notice as seen and waits the check interval; with no remembered notice only the
// next-check time changes.
#[cfg(windows)]
#[test]
fn lang_answer_records_the_snapshot_and_sets_the_next_notice_time() {
    let mut settings = Settings::default();
    lang_save_snapshots(&mut settings, ocr::CapKind::Ocr, &lang_snap("0.0.1.0"));
    lang_settle_answer(&mut settings, ocr::CapKind::Ocr, 5_000, Some(&lang_snap("0.0.2.0")), true);
    let kept = lang_load_snapshots(&settings, ocr::CapKind::Ocr);
    assert!(ocr_lang_needs_update(kept.get("de-DE"), "Installed", "0.0.2.0"), "Later keeps the update due");
    let next: u64 = settings.ui_texts[&lang_next_check_key(ocr::CapKind::Ocr)].parse().unwrap();
    assert_eq!(next, 5_000 + (OCR_LANG_SNOOZE_H * 3600.0) as u64, "Later snoozes for the snooze time");

    lang_settle_answer(&mut settings, ocr::CapKind::Ocr, 5_000, Some(&lang_snap("0.0.2.0")), false);
    assert_eq!(lang_load_snapshots(&settings, ocr::CapKind::Ocr)["de-DE"].version, "0.0.2.0", "the manage dialog records it");

    let mut settings = Settings::default();
    lang_save_snapshots(&mut settings, ocr::CapKind::Ocr, &lang_snap("0.0.1.0"));
    lang_settle_answer(&mut settings, ocr::CapKind::Ocr, 5_000, None, false);
    assert_eq!(lang_load_snapshots(&settings, ocr::CapKind::Ocr)["de-DE"].version, "0.0.1.0", "no remembered notice, no snapshot change");
    let next: u64 = settings.ui_texts[&lang_next_check_key(ocr::CapKind::Ocr)].parse().unwrap();
    assert_eq!(next, 5_000 + (OCR_LANG_CHECK_H * 3600.0) as u64);
}

// Which paths the text-recognition command accepts: a real image file, and nothing else (a
// wrong extension, a missing file, or a network path, which is refused on its text alone).
#[test]
fn ocr_validate_path_accepts_only_a_real_local_image_file() {
    let dir = scratch_dir("ocr", "validate-path");
    let text = dir.join("ocr_validate_path_test.txt");
    fs::write(&text, b"not an image").unwrap();
    assert!(ocr_validate_path(text.to_str().unwrap()).is_err(), "a disallowed extension is refused");

    let missing = dir.join("ocr_validate_path_does_not_exist.png");
    assert!(ocr_validate_path(missing.to_str().unwrap()).is_err(), "a missing file is refused");

    let image = dir.join("ocr_validate_path_test.png");
    fs::write(&image, b"\x89PNG\r\n\x1a\nnot a real png body, just a valid extension/size check").unwrap();
    assert!(ocr_validate_path(image.to_str().unwrap()).is_ok(), "a real image file is accepted");

    for p in [r"\\host\share\a.png", "//host/share/a.png", r"\\?\UNC\host\share\a.png"] {
        assert_eq!(ocr_validate_path(p), Err("unsupported image type".to_string()), "{p}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn winrt_file_path_flattens_slashes_and_verbatim_prefixes() {
    assert_eq!(winrt_file_path("C:/bfb/media/a.jpg"), r"C:\bfb\media\a.jpg");
    assert_eq!(winrt_file_path(r"C:\x\a.jpg"), r"C:\x\a.jpg");
    assert_eq!(winrt_file_path(r"\\?\C:\x\a.jpg"), r"C:\x\a.jpg");
    assert_eq!(winrt_file_path(r"\\?\UNC\srv\share\a.jpg"), r"\\srv\share\a.jpg");
    assert_eq!(winrt_file_path(r"\\srv/share/a.jpg"), r"\\srv\share\a.jpg");
}

#[test]
fn ocr_resize_target_enlarges_a_flat_strip_to_the_recognizers_minimum() {
    for (w, h) in [(420, 24), (420, 39), (160, 16), (24, 420), (800, 20)] {
        let (nw, nh) = ocr_resize_target(w, h, 10000, 300).unwrap_or_else(|| panic!("{w}x{h} passed on unchanged"));
        assert!(nw.min(nh) >= 40, "{w}x{h} -> {nw}x{nh}");
        assert!(nw.max(nh) <= 10000, "{w}x{h} -> {nw}x{nh}");
    }
}

#[test]
fn ocr_pad_to_min_fills_what_the_size_cap_leaves_short() {
    let (nw, nh) = ocr_resize_target(4000, 10, 4200, 300).unwrap();
    assert!(nw <= 4200 && nh < 40);
    let strip = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(nw, nh, image::Rgba([10, 20, 30, 255])));
    let padded = ocr_pad_to_min(&strip).unwrap().to_rgba8();
    assert!(padded.width() == nw && padded.height() >= 40);
    assert_eq!(padded.get_pixel(0, 0).0, [10, 20, 30, 255]);
    assert!(ocr_pad_to_min(&image::DynamicImage::new_rgba8(300, 48)).is_none());
}

#[test]
fn ocr_resize_target_leaves_a_normally_sized_image_alone() {
    assert_eq!(ocr_resize_target(800, 600, 4200, 300), None);
}

#[test]
fn ocr_resize_target_downscales_an_oversized_image_proportionally() {
    let (nw, nh) = ocr_resize_target(8400, 4200, 4200, 300).unwrap();
    assert_eq!((nw, nh), (4200, 2100));
}

#[test]
fn ocr_resize_target_upscales_a_small_crop_2x() {
    assert_eq!(ocr_resize_target(120, 80, 4200, 300), Some((240, 160)));
}

#[test]
fn ocr_hands_winrt_a_png_copy_of_any_type_it_may_not_decode() {
    for ok in ["a.png", "a.JPG", "a.jpeg", "a.bmp"] {
        assert!(!ocr_needs_png_copy(Path::new(ok)), "{ok} is read natively");
    }
    for copy in ["a.webp", "a.WEBP", "a", "a.gif"] {
        assert!(ocr_needs_png_copy(Path::new(copy)), "{copy} needs the copy");
    }
    // resize_for_ocr needs WinRT-free decoding only, but sits in the windows-only module: the
    // wiring is checked on its source.
    let src = include_str!("../ocr.rs").replace("\r\n", "\n");
    let body = src.split("fn resize_for_ocr(").nth(1).and_then(|b| b.split("\nfn recognize(").next()).unwrap();
    assert!(body.contains("super::ocr_needs_png_copy(path)"), "the copy decision must feed the resize result");
}

#[test]
fn data_url_within_limit_rejects_one_byte_over_and_accepts_exactly_at() {
    let at_limit = "x".repeat(10);
    let one_over = "x".repeat(11);
    assert!(data_url_within_limit(&at_limit, 10));
    assert!(!data_url_within_limit(&one_over, 10));
}

// ---- Image search text ----

#[test]
fn cap_ocr_text_cuts_by_character_not_by_byte() {
    // "café" is 4 chars but 5 bytes in UTF-8: a byte-based cut would
    // split the "é" and produce invalid UTF-8 (or panic).
    assert_eq!(cap_ocr_text("café", 4), "café");
    assert_eq!(cap_ocr_text("café", 3), "caf");
    assert_eq!(cap_ocr_text("hi", 10), "hi");
}

// The data-URL read behind the crop view of an image file: a real picture decodes to pixels,
// anything else (empty, truncated, not an image, over the size ceiling) is refused before the
// engine is reached.
#[test]
fn ocr_data_url_decode_accepts_a_picture_and_refuses_the_rest() {
    let img = ocr_decode_data_url(&real_png_data_url()).expect("png decodes");
    assert_eq!((img.width(), img.height()), (4, 4));
    let unsupported = Err("unsupported image type".to_string());
    assert_eq!(ocr_decode_data_url("").map(|i| i.width()), unsupported);
    assert_eq!(ocr_decode_data_url("data:image/png;base64,AAA").map(|i| i.width()), unsupported);
    assert_eq!(ocr_decode_data_url("data:text/plain;base64,aGVsbG8=").map(|i| i.width()), unsupported);
    // A real picture followed by zero bytes (the PNG decoder stops at its end marker): it
    // decodes fine, so only the size ceiling can refuse it.
    let real = real_png_data_url();
    let mut png = data_url_bytes(&real);
    while !png.len().is_multiple_of(3) {
        png.push(0);
    }
    let oversized = format!("data:image/png;base64,{}{}", base64_encode(&png), "A".repeat(MAX_OCR_IMAGE_BYTES as usize));
    assert!(oversized.len() as u64 > MAX_OCR_IMAGE_BYTES);
    assert_eq!(ocr_decode_data_url(&oversized).map(|i| i.width()), unsupported);
}

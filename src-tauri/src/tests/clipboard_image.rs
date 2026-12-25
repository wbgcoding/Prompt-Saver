// ---- Editor clipboard copy: formats and the CF_DIBV5 layout ----

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

#[test]
fn transient_copy_carries_both_history_flags_and_not_the_monitor_flag() {
    let live = crate::images::editor_clipboard_formats(true);
    assert_eq!(live, ["PNG", "CF_DIBV5", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"]);
    assert!(!live.contains(&"ExcludeClipboardContentFromMonitorProcessing"));
}

#[test]
fn final_copy_carries_no_history_flag() {
    let fin = crate::images::editor_clipboard_formats(false);
    assert_eq!(fin, ["PNG", "CF_DIBV5"]);
    assert!(!fin.iter().any(|f| f.starts_with("CanIncludeInClipboardHistory") || f.starts_with("CanUpload")));
}

#[test]
fn dibv5_header_fields_sit_at_their_offsets() {
    // 2x2: red, green / blue, white (top row first), all opaque except white at half alpha.
    let rgba = [
        255, 0, 0, 255, 0, 255, 0, 255, //
        0, 0, 255, 255, 255, 255, 255, 128,
    ];
    let d = crate::images::dibv5_bytes(2, 2, &rgba);
    assert_eq!(d.len(), 124 + 16);
    assert_eq!(u32_at(&d, 0), 124); // size
    assert_eq!(u32_at(&d, 4), 2); // width
    assert_eq!(u32_at(&d, 8), 2); // height, positive = bottom-up
    assert_eq!(u16::from_le_bytes([d[12], d[13]]), 1); // planes
    assert_eq!(u16::from_le_bytes([d[14], d[15]]), 32); // bit count
    assert_eq!(u32_at(&d, 16), 3); // BI_BITFIELDS
    assert_eq!(u32_at(&d, 20), 16); // image size
    assert_eq!(u32_at(&d, 40), 0x00FF_0000); // red mask
    assert_eq!(u32_at(&d, 44), 0x0000_FF00); // green mask
    assert_eq!(u32_at(&d, 48), 0x0000_00FF); // blue mask
    assert_eq!(u32_at(&d, 52), 0xFF00_0000); // alpha mask
    assert_eq!(u32_at(&d, 56), 0x7352_4742); // LCS_sRGB
    assert_eq!(u32_at(&d, 108), 4); // LCS_GM_IMAGES
}

#[test]
fn dibv5_rows_run_bottom_up_as_bgra() {
    let rgba = [
        255, 0, 0, 255, 0, 255, 0, 255, //
        0, 0, 255, 255, 255, 255, 255, 128,
    ];
    let d = crate::images::dibv5_bytes(2, 2, &rgba);
    // First data pixel is the bottom-left source pixel (blue), written B G R A.
    assert_eq!(&d[124..128], &[255, 0, 0, 255]);
    // Then the bottom-right (white, half alpha), then the top row.
    assert_eq!(&d[128..132], &[255, 255, 255, 128]);
    assert_eq!(&d[132..136], &[0, 0, 255, 255]);
    assert_eq!(&d[136..140], &[0, 255, 0, 255]);
}

// ---- Text recognition from the clipboard reads the picture at its own size ----

#[test]
fn ocr_clipboard_picture_keeps_its_full_resolution() {
    let img = image::RgbaImage::from_pixel(2000, 1200, image::Rgba([10, 20, 30, 255]));
    let url = crate::images::full_size_png_data_url(image::DynamicImage::ImageRgba8(img)).unwrap();
    assert!(url.starts_with("data:image/png;base64,"));
    let decoded = crate::images::decode_image_mem(&crate::snip::data_url_bytes(&url)).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (2000, 1200));
}

#[test]
fn tile_encoder_still_fits_to_1024() {
    // The picture-tile path keeps shrinking; only the recognition read must not.
    let img = image::RgbaImage::from_pixel(2000, 1200, image::Rgba([10, 20, 30, 255]));
    let url = crate::images::scale_and_encode(image::DynamicImage::ImageRgba8(img));
    let decoded = crate::images::decode_image_mem(&crate::snip::data_url_bytes(&url)).unwrap();
    assert_eq!(decoded.width(), 1024);
}

#[test]
fn a_copy_that_a_retry_cannot_fix_says_why() {
    use crate::copy::{deliver_payload, CopyPayload};
    let gone = std::env::temp_dir().join(format!("no-such-attachment-{}.bin", std::process::id())).to_string_lossy().into_owned();
    assert_eq!(deliver_payload(CopyPayload::File(gone), &[], |_| true), Err("file-missing".to_string()));
    assert_eq!(deliver_payload(CopyPayload::Missing, &[], |_| true), Err("file-missing".to_string()));
    let broken = CopyPayload::Image("data:image/png;base64,AAAA".into());
    assert_eq!(deliver_payload(broken, &[], |_| true), Err("could not decode image".to_string()));
    let text = CopyPayload::Text("x".into(), 0);
    assert_eq!(deliver_payload(text, &[], |_| false), Ok(false), "a busy clipboard stays a plain no");
}

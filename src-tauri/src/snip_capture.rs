// Grabbing the desktop and encoding the result.

// Capture a screen rectangle (global physical px) with GDI BitBlt. Immediate (no
// DXGI latency) and includes every visible window: elevated ones too.
#[cfg(windows)]
pub(crate) fn capture_screen_rect(x: i32, y: i32, w: i32, h: i32) -> Option<image::RgbaImage> {
    #[link(name = "user32")]
    extern "system" {
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: isize) -> isize;
        fn CreateCompatibleBitmap(hdc: isize, w: i32, h: i32) -> isize;
        fn SelectObject(hdc: isize, h: isize) -> isize;
        fn BitBlt(dst: isize, x: i32, y: i32, w: i32, h: i32, src: isize, sx: i32, sy: i32, rop: u32) -> i32;
        fn DeleteObject(h: isize) -> i32;
        fn DeleteDC(hdc: isize) -> i32;
        fn GetDIBits(hdc: isize, hbm: isize, start: u32, lines: u32, bits: *mut u8, bmi: *mut BmInfo, usage: u32) -> i32;
    }
    #[repr(C)]
    struct BmHeader {
        size: u32, width: i32, height: i32, planes: u16, bit_count: u16,
        compression: u32, size_image: u32, x_ppm: i32, y_ppm: i32, clr_used: u32, clr_important: u32,
    }
    #[repr(C)]
    struct BmInfo { header: BmHeader, colors: [u32; 3] }
    const SRCCOPY: u32 = 0x00CC_0020;
    // Reject non-positive or absurdly large rects so w*h*4 stays a sane allocation. 300M px is
    // about 1.2 GB RGBA, far above any real desktop.
    if w <= 0 || h <= 0 || (w as u64) * (h as u64) > 300_000_000 {
        return None;
    }
    unsafe {
        let screen = GetDC(0);
        if screen == 0 {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp);
        // SRCCOPY only (no CAPTUREBLT: it forces a slow full recomposite). The
        // DWM-composited desktop already includes every normal/elevated window.
        let blt_ok = BitBlt(mem, 0, 0, w, h, screen, x, y, SRCCOPY) != 0;
        // Deselect the bitmap before GetDIBits (required by the API).
        let _ = SelectObject(mem, old);
        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut bmi = BmInfo {
            header: BmHeader {
                size: std::mem::size_of::<BmHeader>() as u32,
                width: w,
                height: -h, // negative => top-down rows
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: 0,
                x_ppm: 0,
                y_ppm: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [0; 3],
        };
        let got = if blt_ok {
            GetDIBits(mem, bmp, 0, h as u32, buf.as_mut_ptr(), &mut bmi, 0)
        } else {
            0
        };
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(0, screen);
        if got == 0 {
            return None;
        }
        // GDI returns BGRA; convert to RGBA with opaque alpha, in parallel (a multi-monitor capture
        // is tens of millions of pixels).
        bgra_to_opaque_rgba(&mut buf);
        image::RgbaImage::from_raw(w as u32, h as u32, buf)
    }
}

// Swaps the red and blue bytes of every 4-byte pixel and forces the alpha byte opaque.
pub(crate) fn bgra_to_opaque_rgba(buf: &mut [u8]) {
    crate::parallel::par_slabs_mut(buf, 4, |slab| {
        for px in slab.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            px[3] = 255;
        }
    });
}

// Whole virtual desktop via GDI → (image, origin_x, origin_y) global physical px.
#[cfg(windows)]
pub(crate) fn capture_desktop() -> Option<(image::RgbaImage, i32, i32)> {
    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(n: i32) -> i32;
    }
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;
    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let img = capture_screen_rect(vx, vy, vw, vh)?;
    Some((img, vx, vy))
}

// Freeze the whole desktop into one image (global physical px). One GDI grab of the virtual
// desktop; per-monitor grabs stitched together as a fallback.
pub(crate) fn freeze_desktop() -> Result<(image::RgbaImage, i32, i32), String> {
    #[cfg(windows)]
    {
        if let Some(res) = capture_desktop() {
            return Ok(res);
        }
        let caps: Vec<(image::RgbaImage, i32, i32)> = crate::win_windows::monitor_rects()
            .into_iter()
            .filter_map(|(x, y, w, h)| capture_screen_rect(x, y, w, h).map(|img| (img, x, y)))
            .collect();
        if let Some(res) = crate::win_windows::stitch_captures(caps) {
            return Ok(res);
        }
    }
    Err("capture failed".to_string())
}

// A monitor's global physical origin to where its capture starts in the stitched image. The
// virtual desktop origin is negative once a monitor sits left of or above the primary, so
// this shift, not a DPI scale, addresses the right byte. Every frozen coordinate is
// physical.
pub(crate) fn stitch_offset(global: i32, origin: i32) -> i64 {
    (global - origin) as i64
}

// The colour picker shows the frozen desktop as the reference for the colour it copies, so
// its background must keep full chroma: below quality 90 the encoder subsamples chroma and
// the image looks washed out. 92 keeps 4:4:4.
pub(crate) const PICK_Q: u8 = 92;
// The screenshot overlay uses the same full-chroma quality, since coloured text smears under
// subsampled chroma. Fixed, not a setting.
pub(crate) const SNIP_PREVIEW_Q: u8 = PICK_Q;
// Encode RGBA bytes to a JPEG for the overlay preview. jpeg-encoder = SIMD baseline JPEG,
// much faster than the image crate's. Returns the raw JPEG bytes.
pub(crate) fn encode_snip_jpeg(rgba: &[u8], w: u32, h: u32, quality: u8) -> Option<Vec<u8>> {
    // JPEG sides are 16 bit: a larger capture is refused, not wrapped around.
    let (w16, h16) = (u16::try_from(w).ok()?, u16::try_from(h).ok()?);
    let mut buf = Vec::<u8>::new();
    jpeg_encoder::Encoder::new(&mut buf, quality)
        .encode(rgba, w16, h16, jpeg_encoder::ColorType::Rgba)
        .ok()?;
    Some(buf)
}

// File extension and data-URL mime for the screenshot format setting, in one place. Any
// other value (an old or hand-edited setting) falls back to png.
pub(crate) fn screenshot_format_ext(format: &str) -> &'static str {
    match format {
        "jpeg" => "jpg",
        "webp" => "webp",
        "bmp" => "bmp",
        _ => "png",
    }
}
// The screenshot format a file name's extension asks for; None for no or an unknown extension.
pub(crate) fn format_for_extension(path: &std::path::Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("png"),
        "jpg" | "jpeg" => Some("jpeg"),
        "webp" => Some("webp"),
        "bmp" => Some("bmp"),
        _ => None,
    }
}
// The bytes to write under a picked file name: the ones already encoded in the editor's format
// when the name agrees with it (or has no format of its own), else the source image encoded in
// the format the name's extension asks for. A picture ending the app cannot write is refused:
// the file would hold another format than its name says.
pub(crate) fn bytes_for_picked_path(path: &std::path::Path, chosen_ext: &str, chosen: Vec<u8>, source: &[u8], quality: u8) -> Result<Vec<u8>, String> {
    const UNWRITABLE: [&str; 10] = ["gif", "tif", "tiff", "ico", "avif", "heic", "heif", "jxl", "svg", "tga"];
    let ending = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    if ending.is_some_and(|e| UNWRITABLE.contains(&e.as_str())) {
        return Err("unsupported image type".to_string());
    }
    match format_for_extension(path).filter(|f| screenshot_format_ext(f) != chosen_ext) {
        Some(f) => reencode_screenshot_bytes(source, f, quality),
        None => Ok(chosen),
    }
}
pub(crate) fn screenshot_format_mime(format: &str) -> &'static str {
    match format {
        "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => "image/png",
    }
}

// Mime for a format the `image` crate itself sniffed from a file's content
// when opening it for editing: distinct from screenshot_format_mime above,
// which maps the SETTING's chosen output format, not a guessed input one.
pub(crate) fn image_format_mime(fmt: image::ImageFormat) -> &'static str {
    match fmt {
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::WebP => "image/webp",
        image::ImageFormat::Bmp => "image/bmp",
        image::ImageFormat::Tiff => "image/tiff",
        image::ImageFormat::Gif => "image/gif",
        image::ImageFormat::Ico => "image/x-icon",
        _ => "image/png",
    }
}

// Encodes a screenshot in the format the setting names. JPEG keeps the fast SIMD path
// above; the others go through the image crate and are written lossless (its WebP encoder
// writes only lossless VP8L), so quality applies to JPEG only (see
// screenshot_format_needs_quality).
pub(crate) fn encode_screenshot(rgba: &[u8], w: u32, h: u32, format: &str, jpeg_quality: u8) -> Option<Vec<u8>> {
    if screenshot_format_needs_quality(format) {
        return encode_snip_jpeg(rgba, w, h, jpeg_quality);
    }
    let img = image::RgbaImage::from_raw(w, h, rgba.to_vec())?;
    let out_format = match format {
        "webp" => image::ImageFormat::WebP,
        "bmp" => image::ImageFormat::Bmp,
        _ => image::ImageFormat::Png,
    };
    let mut buf = Vec::<u8>::new();
    // BMP has no reliable alpha: it is dropped, not composited, so a window shot's transparent
    // corners come out as the pixels that were captured there (JPEG drops alpha the same way).
    let img = if format == "bmp" { image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(img).into_rgb8()) } else { image::DynamicImage::ImageRgba8(img) };
    img.write_to(&mut std::io::Cursor::new(&mut buf), out_format).ok()?;
    Some(buf)
}

// Whether the quality slider means anything for this format: JPEG only (see
// encode_screenshot).
pub(crate) fn screenshot_format_needs_quality(format: &str) -> bool {
    format == "jpeg"
}

// A screenshot's data URL is PNG or whatever format was set when it was captured. "Save
// as" and a later "save to folder" can ask for a different format, so both decode back to
// pixels and re-encode instead of writing the existing bytes under a wrong extension. Only
// landing on jpeg is lossy, and only once.
pub(crate) fn reencode_screenshot_bytes(bytes: &[u8], format: &str, quality: u8) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let (w, h) = (img.width(), img.height());
    encode_screenshot(&img.into_rgba8().into_raw(), w, h, format, quality).ok_or_else(|| "encode failed".to_string())
}

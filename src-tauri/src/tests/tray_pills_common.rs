use super::*;

pub(super) fn tray_prompt(id: &str, name: &str, favorite: bool) -> Prompt {
    let mut p = sample_prompts().remove(1);
    p.id = id.into();
    p.name = name.into();
    p.favorite = favorite;
    p.hotkey = String::new();
    p
}

pub(super) fn tray_all_on(recent_n: usize, fav_n: usize) -> TrayCfg {
    TrayCfg { recent: true, recent_n, favs: true, fav_n, label_max: TRAY_LABEL_MAX }
}

// The entries of one section of the plan, or an empty list if it is not drawn.
pub(super) fn tray_part(plan: &[(TraySection, Vec<TrayEntry>)], want: TraySection) -> Vec<TrayEntry> {
    plan.iter().find(|(s, _)| *s == want).map(|(_, e)| e.clone()).unwrap_or_default()
}
pub(super) fn tray_names(entries: &[TrayEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.label.as_str()).collect()
}

// A 100 % main screen between two 150 % screens, the far-left one the nearest to the old
// fixed spot at (-32000, -32000): the menu woke there at 150 % and opened on the 100 % screen.
pub(super) fn mixed_dpi_monitors() -> Vec<(Rect, f64)> {
    vec![
        (Rect { x: 2560.0, y: -286.0, w: 3840.0, h: 2160.0 }, 1.5),
        (Rect { x: 0.0, y: 0.0, w: 2560.0, h: 1440.0 }, 1.0),
        (Rect { x: 3563.0, y: -766.0, w: 1920.0, h: 480.0 }, 1.0),
        (Rect { x: -3840.0, y: -286.0, w: 3840.0, h: 2160.0 }, 1.5),
    ]
}

// ---- Pill folders ----

// A pill 200x80 at (x, y). Physical pixels, like every folder computation.
pub(super) fn pill_at(x: f64, y: f64) -> Rect {
    Rect { x, y, w: 200.0, h: 80.0 }
}

pub(super) fn folder_of(id: &str, members: &[&str]) -> FloatFolder {
    FloatFolder {
        id: id.into(),
        name: String::new(),
        pos: Pos { x: 100, y: 100, ..Default::default() },
        scale: 1.0,
        members: members.iter().map(|s| s.to_string()).collect(),
    }
}

pub(super) fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

// A 1920x1080 primary screen with a 40px taskbar at the bottom.
pub(super) fn primary_work() -> Rect {
    Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1040.0 }
}

pub(super) const ICON: f64 = 96.0;

pub(super) fn icon_at(x: f64, y: f64) -> Rect {
    Rect { x, y, w: ICON, h: ICON }
}

// A stitched frozen desktop for a mixed-DPI pair: a 2560x1440 monitor scaled to
// 150% sits LEFT of the 1920x1080 primary, so the virtual origin is negative.
// Physical pixels are what the capture holds: the scale factor never enters the
// mapping, which is exactly why the picker stays exact on either monitor.
pub(super) fn mixed_dpi_desktop() -> (Vec<MonitorCap>, i64, i64) {
    let (left_x, left_w, left_h) = (-2560i32, 2560u32, 1440u32);
    let (right_x, right_w, right_h) = (0i32, 1920u32, 1080u32);
    let origin_x = left_x.min(right_x);
    let origin_y = 0;
    let total_w = left_w + right_w;
    let total_h = left_h.max(right_h);
    let mut canvas = image::RgbaImage::from_pixel(total_w, total_h, image::Rgba([0, 0, 0, 255]));
    let lx = stitch_offset(left_x, origin_x);
    let rx = stitch_offset(right_x, origin_x);
    // One marker pixel per monitor, at the monitor's own top-left corner.
    canvas.put_pixel(lx as u32, 0, image::Rgba([26, 43, 60, 255]));
    canvas.put_pixel(rx as u32, 0, image::Rgba([255, 128, 0, 255]));
    // ...and one in the far bottom-right of the right-hand monitor.
    canvas.put_pixel(rx as u32 + right_w - 1, right_h - 1, image::Rgba([1, 2, 3, 255]));
    (
        vec![MonitorCap { image: Arc::new(canvas), x: origin_x, y: origin_y, width: total_w, height: total_h }],
        lx,
        rx,
    )
}

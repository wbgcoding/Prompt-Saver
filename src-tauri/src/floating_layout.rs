use super::*;

// How close two floating buttons have to be when released before they merge.
pub(crate) const MERGE_RADIUS: f64 = 40.0;
// Columns of an open button folder's grid.
pub(crate) const FOLDER_COLS: u32 = 3;

// A box in PHYSICAL desktop pixels: the one coordinate space every monitor shares,
// whatever its DPI. Sizes are converted per window with its own scale factor, so a
// mixed-DPI setup stays correct.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
}

impl Rect {
    pub(crate) fn right(&self) -> f64 {
        self.x + self.w
    }
    pub(crate) fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub(crate) fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub(crate) fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
}

// Which pill the just-dropped one landed on: the nearest centre within `radius` whose box
// also overlaps. The radius alone would match a pill that merely sits nearby, the overlap
// alone a long text pill whose far end touches; a short nudge matches nothing, so it
// creates no folder. A distance exactly equal to the radius counts as a hit.
pub(crate) fn merge_target(dragged: Rect, others: &[(String, Rect)], radius: f64) -> Option<&str> {
    let (cx, cy) = dragged.center();
    let mut best: Option<(f64, &str)> = None;
    for (id, rect) in others {
        if !dragged.overlaps(rect) {
            continue;
        }
        let (ox, oy) = rect.center();
        let dist = ((cx - ox).powi(2) + (cy - oy).powi(2)).sqrt();
        if dist > radius {
            continue;
        }
        if best.is_none_or(|(b, _)| dist < b) {
            best = Some((dist, id.as_str()));
        }
    }
    best.map(|(_, id)| id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FolderSide {
    Below,
    Above,
    Right,
    Left,
}

impl FolderSide {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            FolderSide::Below => "below",
            FolderSide::Above => "above",
            FolderSide::Right => "right",
            FolderSide::Left => "left",
        }
    }
}

// Where an expanded folder ends up: the window that has to cover both the icon and
// the popover, plus where each of them sits inside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FolderLayout {
    pub(crate) side: FolderSide,
    pub(crate) win: Rect,
    pub(crate) icon: (f64, f64), // icon offset inside the window
    pub(crate) pop: (f64, f64),  // popover offset inside the window
}

// Grow the folder window around its icon. The icon never moves (it is what the user
// clicked): the popover goes on the first side with room (below, above, right, left) and
// slides along its free axis until it lies inside the work area. All values are physical
// pixels of one monitor: pass that monitor's work rect and sizes scaled by its factor.
pub(crate) fn folder_layout(icon: Rect, pop_w: f64, pop_h: f64, gap: f64, work: Rect) -> FolderLayout {
    let side = if icon.bottom() + gap + pop_h <= work.bottom() {
        FolderSide::Below
    } else if icon.y - gap - pop_h >= work.y {
        FolderSide::Above
    } else if icon.right() + gap + pop_w <= work.right() {
        FolderSide::Right
    } else if icon.x - gap - pop_w >= work.x {
        FolderSide::Left
    } else if icon.y - work.y > work.bottom() - icon.bottom() {
        // Nothing fits (a grid taller than the screen): keep the roomier half, so the
        // first rows stay reachable instead of the popover hanging off the edge.
        FolderSide::Above
    } else {
        FolderSide::Below
    };
    // A popover larger than the work area can only start at its edge.
    let fit = |v: f64, lo: f64, hi: f64| if hi < lo { lo } else { v.max(lo).min(hi) };
    // The popover is aligned with the icon's leading edge, never centred: a centred one is
    // wider than the icon on both sides, so the window origin would move left and the icon
    // jump right one frame later. Aligned, the origin stays put whenever the popover fits
    // below/right.
    let pop = match side {
        FolderSide::Below | FolderSide::Above => {
            let x = fit(icon.x, work.x, work.right() - pop_w);
            let y = if side == FolderSide::Below {
                icon.bottom() + gap
            } else {
                icon.y - gap - pop_h
            };
            Rect { x, y: fit(y, work.y, work.bottom() - pop_h), w: pop_w, h: pop_h }
        }
        FolderSide::Right | FolderSide::Left => {
            let y = fit(icon.y, work.y, work.bottom() - pop_h);
            let x = if side == FolderSide::Right {
                icon.right() + gap
            } else {
                icon.x - gap - pop_w
            };
            Rect { x: fit(x, work.x, work.right() - pop_w), y, w: pop_w, h: pop_h }
        }
    };
    let x = icon.x.min(pop.x);
    let y = icon.y.min(pop.y);
    let win = Rect {
        x,
        y,
        w: icon.right().max(pop.right()) - x,
        h: icon.bottom().max(pop.bottom()) - y,
    };
    FolderLayout {
        side,
        win,
        icon: (icon.x - x, icon.y - y),
        pop: (pop.x - x, pop.y - y),
    }
}

// Keep a dropped pill fully inside the work area it was dropped on. A window larger
// than the screen is pinned to the top-left corner instead of being pushed off it.
pub(crate) fn clamp_to_work(work: Rect, w: f64, h: f64, x: f64, y: f64) -> (f64, f64) {
    let fit = |v: f64, lo: f64, hi: f64| if hi < lo { lo } else { v.max(lo).min(hi) };
    (
        fit(x, work.x, work.right() - w),
        fit(y, work.y, work.bottom() - h),
    )
}

// The work area a window is on: the one holding its centre, else one it still touches.
pub(crate) fn home_work(works: &[Rect], cur: Rect) -> Option<Rect> {
    let (cx, cy) = cur.center();
    works
        .iter()
        .find(|w| cx >= w.x && cx < w.right() && cy >= w.y && cy < w.bottom())
        .or_else(|| works.iter().find(|w| w.overlaps(&cur)))
        .copied()
}

// Where an arrow-key step puts a window that sits at `cur` and asks for the corner `to`. It
// stays inside the work area under its centre; a step that runs past an edge goes over to the
// work area lying that way beside it, when there is one, and stops at the edge otherwise.
pub(crate) fn nudge_spot(works: &[Rect], cur: Rect, to: (f64, f64)) -> (f64, f64) {
    let Some(home) = home_work(works, cur) else { return to };
    let moved = Rect { x: to.0, y: to.1, ..cur };
    // Rounding between logical and physical pixels must not read as a step on the other axis.
    let (dx, dy) = (moved.x - cur.x, moved.y - cur.y);
    let beside = |w: &&Rect| moved.y < w.bottom() && w.y < moved.bottom();
    let stacked = |w: &&Rect| moved.x < w.right() && w.x < moved.right();
    let next = if dx > 0.5 && moved.right() > home.right() {
        works.iter().filter(|w| w.x >= home.right()).filter(beside).min_by(|a, b| a.x.total_cmp(&b.x))
    } else if dx < -0.5 && moved.x < home.x {
        works.iter().filter(|w| w.right() <= home.x).filter(beside).max_by(|a, b| a.x.total_cmp(&b.x))
    } else if dy > 0.5 && moved.bottom() > home.bottom() {
        works.iter().filter(|w| w.y >= home.bottom()).filter(stacked).min_by(|a, b| a.y.total_cmp(&b.y))
    } else if dy < -0.5 && moved.y < home.y {
        works.iter().filter(|w| w.bottom() <= home.y).filter(stacked).max_by(|a, b| a.y.total_cmp(&b.y))
    } else {
        None
    };
    clamp_to_work(next.copied().unwrap_or(home), cur.w, cur.h, to.0, to.1)
}

// Fan a set of pills apart so none ends up hidden under another. Each pill's old position
// is a wish; pills dropped onto each other formed the folder, so a dissolved folder's
// wishes coincide. A taken box pushes the next one outward on a growing ring (step a bit
// over half a pill) until it lands free, then it is clamped to the work area. Pure and
// deterministic.
pub(crate) fn spread_free_positions(wishes: &[Rect], taken: &[Rect], work: Rect) -> Vec<(f64, f64)> {
    const RINGS: i32 = 10;
    let mut placed: Vec<Rect> = taken.to_vec();
    let mut out = Vec::with_capacity(wishes.len());
    for wish in wishes {
        let step = (wish.w.max(wish.h) * 0.55).max(24.0);
        let at = |dx: i32, dy: i32| {
            let (x, y) = clamp_to_work(
                work,
                wish.w,
                wish.h,
                wish.x + dx as f64 * step,
                wish.y + dy as f64 * step,
            );
            Rect { x, y, w: wish.w, h: wish.h }
        };
        let mut spot = at(0, 0);
        'rings: for ring in 0..=RINGS {
            for dy in -ring..=ring {
                for dx in -ring..=ring {
                    // Only the outer edge of each ring is new.
                    if ring > 0 && dx.abs() != ring && dy.abs() != ring {
                        continue;
                    }
                    let cand = at(dx, dy);
                    if !placed.iter().any(|p| p.overlaps(&cand)) {
                        spot = cand;
                        break 'rings;
                    }
                }
            }
        }
        placed.push(spot);
        out.push((spot.x, spot.y));
    }
    out
}

// A screen's identity: name, resolution and virtual-desktop offset, hashed to a short
// string that is saved with every pill position. Do not change the hash: a different value
// would park every saved pill once. A test pins the current output. The name is part of the hash so a different physical monitor landing at
// an old one's position never compares equal.
pub(crate) fn screen_identity(name: &str, x: i32, y: i32, w: i32, h: i32) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    name.hash(&mut hasher);
    (x, y, w, h).hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

// One monitor as the pure functions below need it: identity plus bounds. tauri::Monitor
// cannot be built outside a real window, so live callers reduce their monitor list to this
// shape, which also lets resolve_float_spot be tested with a mocked list.
pub(crate) type ScreenRect = (String, i32, i32, i32, i32); // (identity, x, y, width, height)

pub(super) fn monitor_rect(m: &tauri::Monitor) -> ScreenRect {
    let p = m.position();
    let s = m.size();
    let name = m.name().cloned().unwrap_or_default();
    (screen_identity(&name, p.x, p.y, s.width as i32, s.height as i32), p.x, p.y, s.width as i32, s.height as i32)
}

// The monitor list with the primary one first. The OS enumeration order carries no such
// promise, yet the park and recall code treats the first entry as the main screen. An
// unknown primary leaves the order as it was.
pub(crate) fn primary_first(mut screens: Vec<ScreenRect>, primary_id: &str) -> Vec<ScreenRect> {
    if let Some(i) = screens.iter().position(|(id, ..)| id == primary_id) {
        let primary = screens.remove(i);
        screens.insert(0, primary);
    }
    screens
}

pub(crate) fn screen_snapshot(app: &AppHandle) -> Vec<ScreenRect> {
    let Some(win) = app.get_webview_window("main") else {
        return Vec::new();
    };
    let list: Vec<ScreenRect> = win.available_monitors().unwrap_or_default().iter().map(monitor_rect).collect();
    let primary = win.primary_monitor().ok().flatten().map(|m| monitor_rect(&m).0).unwrap_or_default();
    primary_first(list, &primary)
}

// The identity of the screen containing (x, y), or empty if none does (a probe failure
// must never panic).
pub(crate) fn screen_id_at(app: &AppHandle, x: i32, y: i32) -> String {
    screen_snapshot(app)
        .into_iter()
        .find(|(_, sx, sy, sw, sh)| x >= *sx && x < sx + sw && y >= *sy && y < sy + sh)
        .map(|(id, ..)| id)
        .unwrap_or_default()
}

// Where a saved floating position ends up today: unchanged if its screen is still there,
// else parked on the main screen (the first entry of `screens`, which screen_snapshot makes
// the primary monitor). Never mutates `pos`: the caller keeps the stored position and screen id and
// only places the window at the returned point, so a screen that comes back finds its pill
// where it was. `taken` is every other window's box, so several pills parked in one pass
// fan out instead of stacking.
//
// A `pos.screen` of "" (saved before the field existed) falls back to plain coordinate
// containment, so an upgrade never parks an unmoved button. Once a screen id is recorded,
// only that exact screen counts as home; a different monitor covering the same point parks.
//
// `park_work` is the main screen's work area (the screen minus the task bar), the rectangle a
// parked box is placed in; without one the whole main screen is used.
pub(crate) fn resolve_float_spot(pos: &Pos, w: f64, h: f64, screens: &[ScreenRect], park_work: Option<Rect>, taken: &[Rect]) -> (f64, f64, bool) {
    if screens.is_empty() {
        // A failed monitor probe must never look like "every screen is gone".
        return (pos.x as f64, pos.y as f64, false);
    }
    let still_home = screens.iter().any(|(id, sx, sy, sw, sh)| {
        let on_this_one = pos.x >= *sx && pos.x < sx + sw && pos.y >= *sy && pos.y < sy + sh;
        on_this_one && (pos.screen.is_empty() || *id == pos.screen)
    });
    if still_home {
        return (pos.x as f64, pos.y as f64, false);
    }
    let (mx, my, mw, mh) = (screens[0].1, screens[0].2, screens[0].3, screens[0].4);
    let work = park_work.unwrap_or(Rect { x: mx as f64, y: my as f64, w: mw as f64, h: mh as f64 });
    let wish = Rect { x: work.x, y: work.y, w, h };
    let (x, y) = spread_free_positions(std::slice::from_ref(&wish), taken, work)
        .into_iter()
        .next()
        .unwrap_or((work.x, work.y));
    (x, y, true)
}

// Restore the folder list's invariants: only real prompt ids, no prompt in two folders
// (the first wins), a sane scale, and no folder with fewer than two members (it dissolves
// and its pill reappears at the free position it kept). Runs on load and after every
// mutation; idempotent.
pub(crate) fn normalize_float_folders(folders: &mut Vec<FloatFolder>, prompt_ids: &[String]) {
    normalize_float_folders_min(folders, prompt_ids, 2);
}

// The shared body; `min_members` is 2 everywhere except after a sync batch (see md_sync).
pub(crate) fn normalize_float_folders_min(folders: &mut Vec<FloatFolder>, prompt_ids: &[String], min_members: usize) {
    let mut taken: Vec<String> = Vec::new();
    for folder in folders.iter_mut() {
        folder.scale = if folder.scale.is_finite() {
            folder.scale.clamp(0.5, 3.0)
        } else {
            1.0
        };
        folder.members.retain(|id| {
            let ok = prompt_ids.iter().any(|p| p == id) && !taken.contains(id);
            if ok {
                taken.push(id.clone());
            }
            ok
        });
    }
    folders.retain(|f| f.members.len() >= min_members.max(1));
    folders.truncate(MAX_FLOAT_FOLDERS);
}

// Which pill windows and which folder windows should be open right now. While the
// feature is off no folder exists on screen and every member is a plain pill again,
// which is exactly how switching it off restores the free positions.
pub(crate) fn float_window_plan(settings: &Settings, prompt_ids: &[String]) -> (Vec<String>, Vec<String>) {
    let on = folders_on(settings);
    let mut inside: Vec<&str> = Vec::new();
    if on {
        for folder in &settings.float_folders {
            for member in &folder.members {
                inside.push(member.as_str());
            }
        }
    }
    let pills = prompt_ids
        .iter()
        .filter(|id| settings.floating.contains_key(*id) && !inside.contains(&id.as_str()))
        .cloned()
        .collect();
    let folders = if on {
        settings.float_folders.iter().map(|f| f.id.clone()).collect()
    } else {
        Vec::new()
    };
    (pills, folders)
}

pub(crate) fn folder_name_of(name: &str) -> Result<String, String> {
    let name: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string();
    if name.chars().count() > MAX_FOLDER_NAME {
        return Err(format!("folder name longer than {} characters", MAX_FOLDER_NAME));
    }
    Ok(name)
}

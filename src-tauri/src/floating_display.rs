use super::*;

// A screen that comes or goes while the app runs: the open pills and folders are placed again by
// the same rule that places them when they are built.

// Where an open window belongs now: its box `at` and whether it was parked, against the stored
// spot and today's screens. A parked one that already lies on the main screen stays put.
pub(crate) fn screen_change_spot(pos: &Pos, at: Rect, was_parked: bool, screens: &[ScreenRect], park_work: Option<Rect>, taken: &[Rect]) -> (f64, f64, bool) {
    if screens.is_empty() {
        return (at.x, at.y, was_parked);
    }
    let (x, y, parked) = resolve_float_spot(pos, at.w, at.h, screens, park_work, taken);
    let stays = parked
        && was_parked
        && park_work.is_some_and(|w| at.x >= w.x && at.y >= w.y && at.right() <= w.right() && at.bottom() <= w.bottom());
    if stays {
        (at.x, at.y, true)
    } else {
        (x, y, parked)
    }
}

// Windows announces a dock or undock several times in a row, and its own window moves follow.
const SCREEN_SETTLE: std::time::Duration = std::time::Duration::from_millis(1500);
static SCREEN_CHANGE: AtomicU64 = AtomicU64::new(0);

// Called from the window thread: only the last message of a burst does the work, off that thread.
pub(crate) fn screens_changed(app: &AppHandle) {
    let turn = SCREEN_CHANGE.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SCREEN_SETTLE);
        if SCREEN_CHANGE.load(Ordering::SeqCst) == turn {
            place_floats_again(&app);
        }
    });
}

fn place_floats_again(app: &AppHandle) {
    // Window queries stay outside the store lock.
    let spots: Vec<(String, String, Pos)> = {
        let Some(state) = app.try_state::<Db>() else { return };
        let mut store = lock(&state);
        merge_pending_float_pos(&mut store.settings);
        let pills = store.settings.floating.iter().map(|(id, pos)| (id.clone(), flabel(id), pos.clone()));
        let folders = store.settings.float_folders.iter().map(|f| (f.id.clone(), folder_label(&f.id), f.pos.clone()));
        pills.chain(folders).collect()
    };
    let screens = screen_snapshot(app);
    let park_work = park_work_rect(app, &screens);
    let mut taken: Vec<Rect> = Vec::new();
    for (id, label, pos) in spots {
        let Some(win) = app.get_webview_window(&label) else { continue };
        let Some(window) = window_rect(&win) else { continue };
        // An open folder is larger than its icon, and the icon is what was stored.
        let at = folder_icon_rect(app, &id, window);
        let (x, y, parked) = screen_change_spot(&pos, at, float_parked(app, &id), &screens, park_work, &taken);
        taken.push(Rect { x, y, w: at.w, h: at.h });
        mark_parked(app, &id, parked);
        note_spot_screen(&id, &pos.screen);
        if (x.round(), y.round()) == (at.x.round(), at.y.round()) {
            continue;
        }
        let to = ((window.x + x - at.x).round() as i32, (window.y + y - at.y).round() as i32);
        note_app_placement(&label, Some(to));
        let _ = win.set_position(PhysicalPosition::new(to.0, to.1));
    }
}

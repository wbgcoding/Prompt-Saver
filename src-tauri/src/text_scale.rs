use super::*;
use tauri::Listener;
use std::collections::BTreeMap;
use std::time::Instant;

// The Windows "Text size" setting (Settings > Accessibility > Text size) as a factor, 1.0 being
// 100 %. The UI turns it into the root font size (`--text-scale` on the page root, see the
// stylesheets), so text set in rem follows it while icons and tiles keep their pixel sizes. The
// window zoom of the interface-size setting (`set_ui_zoom`) multiplies on top of that.

// Windows offers 100 % to 225 %.
pub(crate) const TEXT_SCALE_MAX: f64 = 2.25;

// How much of the extra text size the window minimum grows by: the text grows with the factor
// but the icons do not, so the header and composer need part of the growth, not all of it.
const MIN_SIZE_TEXT_SHARE: f64 = 0.6;

// The current factor, kept as bits so the change handler (a thread-pool thread) and the page
// loads read it without a lock.
static TEXT_SCALE_BITS: AtomicU64 = AtomicU64::new(0x3FF0_0000_0000_0000); // 1.0

// A raw factor made usable: anything not finite or below 100 % reads as 100 %, anything past what
// Windows offers is held at the limit.
pub(crate) fn clamp_text_scale(raw: f64) -> f64 {
    if !raw.is_finite() || raw < 1.0 {
        return 1.0;
    }
    raw.min(TEXT_SCALE_MAX)
}

pub(crate) fn current_text_scale() -> f64 {
    f64::from_bits(TEXT_SCALE_BITS.load(Ordering::Relaxed))
}

// Some WebView2 runtimes zoom a page by the Windows text size on their own, which would come on
// top of the root font size set here: the icons and the window sizes would grow along with the
// text, and the windows, sized for the text alone, would cut their content. Every window therefore
// reports the zoom it really runs at, and the webview zoom is corrected until that equals the zoom
// the app asked for (the interface size, 100 % for the small windows).
const WEBVIEW_ZOOM_MIN: f64 = 0.25;
const WEBVIEW_ZOOM_MAX: f64 = 5.0;
const ZOOM_PROBE_EVENT: &str = "text-zoom-probe";

// Per window label: the zoom the app wants, and the webview zoom set to get it.
static WINDOW_ZOOMS: Mutex<BTreeMap<String, (f64, f64)>> = Mutex::new(BTreeMap::new());
// When each window was last set to a zoom, and how long a measurement after that is not trusted.
static ZOOM_SET_AT: Mutex<BTreeMap<String, Instant>> = Mutex::new(BTreeMap::new());
const ZOOM_SETTLE: Duration = Duration::from_millis(1000);
// What the engine multiplies onto the webview zoom (1.0 when it adds nothing), as bits.
static ENGINE_ZOOM_BITS: AtomicU64 = AtomicU64::new(0x3FF0_0000_0000_0000);

// The webview zoom that makes a page run at `wanted`, given the zoom it measured at `applied`.
pub(crate) fn corrected_webview_zoom(applied: f64, measured: f64, wanted: f64) -> f64 {
    if !(applied > 0.0 && measured > 0.0 && wanted > 0.0) || !(applied.is_finite() && measured.is_finite() && wanted.is_finite()) {
        return wanted.clamp(WEBVIEW_ZOOM_MIN, WEBVIEW_ZOOM_MAX);
    }
    (applied * wanted / measured).clamp(WEBVIEW_ZOOM_MIN, WEBVIEW_ZOOM_MAX)
}

fn engine_zoom() -> f64 {
    f64::from_bits(ENGINE_ZOOM_BITS.load(Ordering::Relaxed))
}

// Ask a window for the zoom it runs at: the page answers with `devicePixelRatio`.
pub(crate) fn zoom_probe_script() -> &'static str {
    "(()=>{const go=()=>{try{const m=window.__TAURI_INTERNALS__&&window.__TAURI_INTERNALS__.metadata;\
     const l=(m&&m.currentWindow&&m.currentWindow.label)||'';\
     window.__TAURI__.event.emit('text-zoom-probe',{label:l,dpr:window.devicePixelRatio});}catch(e){}};\
     if(document.readyState==='complete')go();else window.addEventListener('load',go,{once:true});})();"
}

// Set the zoom a window should run at; the engine's own share is taken off so the page ends up
// at exactly `wanted`.
pub(crate) fn set_wanted_zoom<R: tauri::Runtime>(win: &tauri::WebviewWindow<R>, wanted: f64) -> Result<(), String> {
    let applied = (wanted / engine_zoom()).clamp(WEBVIEW_ZOOM_MIN, WEBVIEW_ZOOM_MAX);
    win.set_zoom(applied).map_err(|e| e.to_string())?;
    note_zoom_set(win.label(), wanted, applied);
    Ok(())
}

// Remember what a window was set to and when: the page's own zoom follows a moment later, so a
// report that was already on its way (or measured before the change took hold) must not be
// mistaken for the result.
pub(crate) fn note_zoom_set(label: &str, wanted: f64, applied: f64) {
    if let Ok(mut zooms) = WINDOW_ZOOMS.lock() {
        zooms.insert(label.to_string(), (wanted, applied));
    }
    if let Ok(mut at) = ZOOM_SET_AT.lock() {
        at.insert(label.to_string(), Instant::now());
    }
}

// True while the last zoom change of a window is too recent for a measurement to count.
pub(crate) fn zoom_still_settling(label: &str) -> bool {
    ZOOM_SET_AT.lock().ok().and_then(|at| at.get(label).map(|t| t.elapsed() < ZOOM_SETTLE)).unwrap_or(false)
}

// A window reported its measured zoom: correct the webview zoom when it is off the wanted one.
fn handle_zoom_probe(app: &AppHandle, label: &str, dpr: f64) {
    let Some(win) = app.get_webview_window(label) else { return };
    let scale = win.scale_factor().unwrap_or(1.0);
    if !(scale > 0.0 && dpr.is_finite() && dpr > 0.0) {
        return;
    }
    if zoom_still_settling(label) {
        // Measure again once it has settled instead of acting on this one.
        let again = win.clone();
        std::thread::spawn(move || {
            std::thread::sleep(ZOOM_SETTLE + Duration::from_millis(300));
            let _ = again.eval(zoom_probe_script());
        });
        return;
    }
    let measured = dpr / scale;
    let (wanted, applied) = WINDOW_ZOOMS.lock().ok().and_then(|z| z.get(label).copied()).unwrap_or((1.0, 1.0));
    if (measured - wanted).abs() < 0.02 {
        return;
    }
    ENGINE_ZOOM_BITS.store((measured / applied).to_bits(), Ordering::Relaxed);
    let fixed = corrected_webview_zoom(applied, measured, wanted);
    if win.set_zoom(fixed).is_ok() {
        note_zoom_set(label, wanted, fixed);
        // Check the result once the change has taken hold.
        let check = win.clone();
        std::thread::spawn(move || {
            std::thread::sleep(ZOOM_SETTLE + Duration::from_millis(300));
            let _ = check.eval(zoom_probe_script());
        });
    }
}

// Ask every window for its zoom now and once more shortly after: the engine may follow a changed
// Windows text size a moment later than the notification.
fn probe_all_windows(app: &AppHandle) {
    for (_, win) in app.webview_windows() {
        let _ = win.eval(zoom_probe_script());
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        for (_, win) in handle.webview_windows() {
            let _ = win.eval(zoom_probe_script());
        }
    });
}

// The one factor a window is sized by: the interface-size zoom, grown by its share of the text
// size. Equal to the zoom alone at 100 % text size.
pub(crate) fn composed_zoom(ui_zoom: f64, text_scale: f64) -> f64 {
    ui_zoom * (1.0 + (clamp_text_scale(text_scale) - 1.0) * MIN_SIZE_TEXT_SHARE)
}

// The script that hands a factor to a page: a custom property on the root element, which the
// stylesheets turn into the root font size. Waits for the root element when the page has none yet.
pub(crate) fn text_scale_script(factor: f64) -> String {
    format!(
        "(()=>{{const set=()=>document.documentElement.style.setProperty('--text-scale','{:.4}');\
         if(document.documentElement)set();else document.addEventListener('DOMContentLoaded',set,{{once:true}});}})();",
        clamp_text_scale(factor)
    )
}

// Every page gets the factor when it loads (windows created later start at the right size too).
pub(crate) fn on_page_load<R: tauri::Runtime>(webview: &tauri::Webview<R>, _payload: &tauri::webview::PageLoadPayload<'_>) {
    let factor = current_text_scale();
    if factor > 1.0 {
        let _ = webview.eval(text_scale_script(factor));
        // A window that opens once the engine's share is known starts at the right zoom.
        if (engine_zoom() - 1.0).abs() > 0.01 {
            if let Some(win) = webview.app_handle().get_webview_window(webview.label()) {
                let wanted = WINDOW_ZOOMS.lock().ok().and_then(|z| z.get(webview.label()).map(|w| w.0)).unwrap_or(1.0);
                let _ = set_wanted_zoom(&win, wanted);
            }
        }
        let _ = webview.eval(zoom_probe_script());
    }
}

// Take a new factor from Windows: store it and push it into every open window. Returns whether it
// changed.
pub(crate) fn apply_text_scale(app: &AppHandle, raw: f64) -> bool {
    let factor = clamp_text_scale(raw);
    let old = current_text_scale();
    if (old - factor).abs() < 1e-6 {
        return false;
    }
    TEXT_SCALE_BITS.store(factor.to_bits(), Ordering::Relaxed);
    let script = text_scale_script(factor);
    for (_, win) in app.webview_windows() {
        let _ = win.eval(&script);
    }
    main_window::refit_main_window(app);
    crate::media_manager::refit_media_windows(app);
    probe_all_windows(app);
    true
}

#[cfg(windows)]
fn read_system_text_scale() -> Option<f64> {
    crate::ocr::keep_winrt_loaded();
    windows::UI::ViewManagement::UISettings::new().ok()?.TextScaleFactor().ok()
}

#[cfg(not(windows))]
fn read_system_text_scale() -> Option<f64> {
    None
}

// Read the factor once at start and follow later changes of the Windows setting.
pub(crate) fn start_text_scale_watch(app: &AppHandle) {
    if let Some(raw) = read_system_text_scale() {
        TEXT_SCALE_BITS.store(clamp_text_scale(raw).to_bits(), Ordering::Relaxed);
    }
    let probe_handle = app.clone();
    app.listen(ZOOM_PROBE_EVENT, move |event| {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(event.payload()) {
            let label = v.get("label").and_then(|l| l.as_str()).unwrap_or("");
            if let Some(dpr) = v.get("dpr").and_then(|d| d.as_f64()) {
                handle_zoom_probe(&probe_handle, label, dpr);
            }
        }
    });
    // The change notification does not reach every setup (a value written by a tool, a session
    // that never raises it), so the setting is also read now and then; an unchanged factor is a no-op.
    let poll_handle = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(2));
        if let Some(raw) = read_system_text_scale() {
            apply_text_scale(&poll_handle, raw);
        }
    });
    #[cfg(windows)]
    {
        use windows::Foundation::TypedEventHandler;
        use windows::UI::ViewManagement::UISettings;
        let Ok(settings) = UISettings::new() else { return };
        let handle = app.clone();
        let handler = TypedEventHandler::<UISettings, windows::core::IInspectable>::new(move |sender, _| {
            if let Some(Ok(raw)) = sender.as_ref().map(|s| s.TextScaleFactor()) {
                apply_text_scale(&handle, raw);
            }
            Ok(())
        });
        if settings.TextScaleFactorChanged(&handler).is_ok() {
            // The registration lives as long as the settings object: keep it for the whole run.
            std::mem::forget(settings);
        }
    }
    #[cfg(not(windows))]
    let _ = app;
}

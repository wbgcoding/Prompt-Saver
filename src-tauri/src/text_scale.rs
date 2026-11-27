use super::*;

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
    true
}

#[cfg(windows)]
fn read_system_text_scale() -> Option<f64> {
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

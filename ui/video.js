// Video editor window. One recording at a time: preview on top, a two-track
// timeline (filmstrip + waveform per audio track) below it, and a side panel
// holding the edit controls, the overlay list and the export settings.
//
// Nothing is ever applied to the file while editing. Every change is an entry in
// an ordered operation list (VE.ops), exactly like the screenshot editor's own
// list, and the export compiles that list into ONE ffmpeg filter graph. That is
// what makes undo/redo cheap, the preview honest and the export a single pass.

import { $, applyTheme, assignSettings, assignTextsReady, invoke, loadTexts, settings, t, textsReady, VE } from "./videoCore.js";
import "./videoTexts.js";
import "./videoOps.js";
import "./videoTimeline.js";
import { tick } from "./videoPlayback.js";
import { renderScalePresets, renderSpeedSteps } from "./videoEditPanel.js";
import "./videoPanels.js";
import "./videoKeyboard.js";
import { applySettings } from "./videoEvents.js";
import { loadRecording } from "./videoLoad.js";

// ---------------------------------------------------------------- boot

(async () => {
  // The four startup calls are independent: they run together instead of one after the other.
  // The recording is pulled, not pushed (a push would race the webview's first frame, as for the
  // placeholder window). The "video-editor-load" event covers a second recording opened into a
  // window that is already up. No source command yet, or none set: wait for the event instead of
  // showing an error for what is a normal startup order.
  const [themeName, themeVars, loadedSettings, source] = await Promise.all([
    invoke("current_theme").catch(() => null),
    invoke("theme_vars").catch(() => null),
    invoke("get_settings").catch(() => null),
    invoke("video_editor_source").catch(() => null),
  ]);
  try {
    if (!VE.themePushed && themeName != null && themeVars != null) applyTheme(themeName, themeVars);
  } catch (_) {}
  try {
    if (loadedSettings != null) {
      assignSettings(loadedSettings);
      applySettings(settings);
    }
  } catch (_) {}
  assignTextsReady(loadTexts(settings).catch(() => {}));
  renderSpeedSteps();
  renderScalePresets();
  const path = source?.path || "";
  const originDir = source?.origin_dir || "";
  const overlayPath = source?.overlay_path || "";
  // A recording already set here arrived through the load event while the calls above ran: it
  // is the newer wish.
  if (path && !VE.src) await loadRecording(path, originDir, overlayPath);
  else if (!VE.src) {
    // Wait for the texts (t() answers the raw key before they land) and point the label's
    // translation hook at the new message, or the next language pass would paint "Loading"
    // back over it.
    await textsReady;
    if (!VE.src) {
      const msg = $("ve-stage-msg");
      msg.dataset.i18n = "veNoRecording";
      msg.textContent = t("veNoRecording");
    }
  }
  requestAnimationFrame(tick);
})();

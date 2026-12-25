// Video editor: applying the loaded texts to the window.
import { updateExportNote } from "./videoExport.js";
import { renderClipList, renderOverlayList, renderOverlayEditor } from "./videoOverlays.js";
import { LANG, TXT_READY, onTextsApplied, renderHelp, syncWinButtons, t, withShortcut } from "./videoCore.js";
import { renderOps } from "./videoOps.js";
import { renderPlayhead, renderRegions, syncSelectionButtons } from "./videoTimeline.js";
import { updatePlayButton } from "./videoPlayback.js";
import { renderScalePresets, renderSpeedSteps, updateCutCount } from "./videoEditPanel.js";
import { updateAudioLabels, updateVolumeValueText } from "./videoPanels.js";


function applyI18n() {
  if (!TXT_READY) return;
  document.documentElement.lang = LANG;
  document.querySelectorAll("[data-i18n]").forEach((el) => { el.textContent = t(el.dataset.i18n); });
  document.querySelectorAll("[data-i18n-ph]").forEach((el) => { el.placeholder = t(el.dataset.i18nPh); });
  document.querySelectorAll("[data-i18n-title]").forEach((el) => {
    if (el.dataset.shortcut) withShortcut(el, el.dataset.shortcut);
    else el.title = t(el.dataset.i18nTitle);
  });
  document.querySelectorAll("[data-i18n-aria]").forEach((el) => { el.setAttribute("aria-label", t(el.dataset.i18nAria)); });
  renderOps();
  renderOverlayList();
  renderOverlayEditor();
  renderClipList();
  renderRegions();
  renderSpeedSteps();
  renderScalePresets();
  updateCutCount();
  updateExportNote();
  updatePlayButton();
  updateAudioLabels();
  updateVolumeValueText("ve-vol-sys");
  updateVolumeValueText("ve-vol-mic");
  renderPlayhead();
  if (syncWinButtons) syncWinButtons();
  syncSelectionButtons();
  renderHelp();
}
onTextsApplied(applyI18n);

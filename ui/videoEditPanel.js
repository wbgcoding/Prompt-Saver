// Video editor: the edit panel.
import { fmtSizeCompact } from "./floatShared.js";
import { effectiveSize, exportFormat } from "./videoGraph.js";
import { updateExportNote, videoKbps } from "./videoExport.js";
import { $, LANG, MIN_CLIP_MS, SILENT_FORMATS, SPEED_STEPS, VE, clamp, even, fmtTime, t } from "./videoCore.js";
import { audioChanged, isUncommitted, opOf, opsOf, pushReplacing, removeOps, untouched } from "./videoOps.js";
import { totalOutMs } from "./videoTimeline.js";
import { persistExportSettings, setScaleOp } from "./videoPanels.js";

// ---------------------------------------------------------------- edit panel

// Moves one trim edge by `step` and stops it a minimum clip away from the other one, so the
// opposite handle never gets pushed along.
export function nudgeTrim(trim, edge, step) {
  if (edge === "a") return [clamp(trim.startMs + step, 0, trim.endMs - MIN_CLIP_MS), trim.endMs];
  return [trim.startMs, clamp(trim.endMs + step, trim.startMs + MIN_CLIP_MS, VE.dur)];
}

export function setTrim(startMs, endMs) {
  const a = clamp(Math.min(startMs, endMs), 0, VE.dur);
  const b = clamp(Math.max(startMs, endMs), a + MIN_CLIP_MS, VE.dur);
  if (a <= 0 && b >= VE.dur) { removeOps((o) => o.tool === "trim"); return; }
  pushReplacing((o) => o.tool === "trim", { tool: "trim", startMs: a, endMs: b });
}

export function renderEditFields() {
  const trim = opOf("trim");
  const a = trim ? trim.startMs : 0;
  const b = trim ? trim.endMs : VE.dur;
  if (!isUncommitted($("ve-trim-start-val"))) $("ve-trim-start-val").value = fmtTime(a);
  if (!isUncommitted($("ve-trim-end-val"))) $("ve-trim-end-val").value = fmtTime(b);

  const crop = opOf("crop");
  $("ve-crop-on").checked = !!crop;
  $("ve-crop-fields").classList.toggle("ve-off", !crop);
  for (const input of $("ve-crop-fields").querySelectorAll("input, button")) input.disabled = !crop;
  const rect = crop ? crop.rect : { x: 0, y: 0, w: VE.w, h: VE.h };
  if (!isUncommitted($("ve-crop-fields"))) {
    $("ve-crop-x").value = rect.x;
    $("ve-crop-y").value = rect.y;
    $("ve-crop-w").value = rect.w;
    $("ve-crop-h").value = rect.h;
    for (const id of ["ve-crop-x", "ve-crop-y", "ve-crop-w", "ve-crop-h"]) $(id).numFieldRefresh?.();
  }

  const speed = opOf("speed");
  const rate = speed ? speed.rate : 1;
  for (const btn of $("ve-speed-steps").querySelectorAll("button")) {
    btn.classList.toggle("sel", Math.abs(Number(btn.dataset.rate) - rate) < 0.001);
  }
  if (!isUncommitted($("ve-speed-custom"))) {
    $("ve-speed-custom").value = rate;
    $("ve-speed-custom").numFieldRefresh?.();
  }
  $("ve-speed-pitch").checked = speed ? speed.pitch !== false : VE.keepPitch;

  const fade = opOf("fade");
  $("ve-fade-on").checked = !!fade;
  $("ve-fade-fields").classList.toggle("ve-off", !fade);
  for (const input of $("ve-fade-fields").querySelectorAll("input, button")) input.disabled = !fade;
  if (fade) {
    if (!isUncommitted($("ve-fade-in"))) $("ve-fade-in").value = fade.inMs;
    if (!isUncommitted($("ve-fade-out"))) $("ve-fade-out").value = fade.outMs;
    $("ve-fade-in").numFieldRefresh?.();
    $("ve-fade-out").numFieldRefresh?.();
  }
}

export function renderSpeedSteps() {
  const wrap = $("ve-speed-steps");
  wrap.innerHTML = "";
  for (const rate of SPEED_STEPS) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "ghost-btn ve-step";
    btn.dataset.rate = String(rate);
    btn.textContent = `${rate}×`;
    btn.title = `${t("veSpeedGroup")} ${rate}×`;
    btn.addEventListener("click", () => setSpeed(rate));
    wrap.appendChild(btn);
  }
  renderEditFields();
}

export function setSpeed(rate) {
  const value = clamp(Number(rate) || 1, 0.1, 10);
  const pitch = $("ve-speed-pitch").checked;
  if (Math.abs(value - 1) < 0.001) { removeOps((o) => o.tool === "speed"); return; }
  pushReplacing((o) => o.tool === "speed", { tool: "speed", rate: Number(value.toFixed(3)), pitch });
}

export function updateCutCount() {
  const cuts = opsOf("cut");
  $("ve-cut-count").textContent = cuts.length
    ? t("veCutCount").replace("{n}", String(cuts.length)).replace("{d}", fmtTime(totalOutMs()))
    : t("veCutNone").replace("{d}", fmtTime(totalOutMs()));
  // The button sits under the clip start/end fields and resets those too, so a trimmed clip
  // with no cut is something to remove as well.
  $("ve-cut-clear").disabled = !cuts.length && !opsOf("trim").length;
}

const SCALE_HEIGHT_PRESETS = [2160, 1440, 1080, 720, 480, 360];
const SCALE_PERCENT_PRESETS = [50, 25];
const AUDIO_KBPS_ESTIMATE = 128;

export function renderScalePresets() {
  const wrap = $("ve-scale-presets");
  wrap.innerHTML = "";
  const addBtn = (key, label) => {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "ghost-btn ve-step";
    btn.dataset.key = key;
    btn.textContent = label;
    btn.addEventListener("click", () => {
      applyScalePresetKey(key);
      persistExportSettings();
      updateExportNote();
    });
    wrap.appendChild(btn);
  };
  addBtn("", t("veScaleOff"));
  for (const h of SCALE_HEIGHT_PRESETS) addBtn(String(h), t(`optVeScale${h}`));
  for (const pct of SCALE_PERCENT_PRESETS) addBtn(String(pct), t(`optVeScale${pct}pct`));
  updateScaleCurrent();
}

// The one place a scale op becomes literal pixels: a fixed-height preset gives its own size,
// smaller or larger than the source (a region recording is often below 720 px, and refusing to
// enlarge would make every preset "keep original"). Only a preset equal to the source height
// needs no op. A percent value applies as typed.
function scaleForHeightPreset(h) {
  const eff = effectiveSize();
  if (!eff.w || !eff.h || h === eff.h) return null;
  return { w: even(Math.round((eff.w * h) / eff.h)), h: even(h) };
}
export function scaleForPercent(pct) {
  const eff = effectiveSize();
  if (!eff.w || !eff.h) return null;
  return { w: even(Math.round((eff.w * pct) / 100)), h: even(Math.round((eff.h * pct) / 100)) };
}

// Returns the preset key matching the current scale op exactly ("" for no
// op, a height/percent key), or null when it is a custom/free-typed value --
// used both to persist the last choice and to highlight the preset buttons.
export function currentScalePresetKey() {
  const scale = opOf("scale");
  if (!scale) return "";
  const pressed = Number(scale.preset);
  const meant = SCALE_HEIGHT_PRESETS.includes(pressed) ? scaleForHeightPreset(pressed)
    : SCALE_PERCENT_PRESETS.includes(pressed) ? scaleForPercent(pressed) : null;
  if (meant && meant.w === scale.w && meant.h === scale.h) return scale.preset;
  for (const h of SCALE_HEIGHT_PRESETS) {
    const target = scaleForHeightPreset(h);
    if (target && target.w === scale.w && target.h === scale.h) return String(h);
  }
  for (const pct of SCALE_PERCENT_PRESETS) {
    const target = scaleForPercent(pct);
    if (target && target.w === scale.w && target.h === scale.h) return String(pct);
  }
  return null;
}

// The saved default scale is the starting state of a freshly loaded source, not an edit: it is
// locked below the undo floor and leaves the editor clean, so opening and closing a recording
// untouched asks nothing, stores no edit state and one Undo cannot silently drop it.
export function applyDefaultScale(key) {
  const pristine = untouched();
  applyScalePresetKey(key);
  if (!pristine) return;
  VE.baseOps = [...VE.ops];
  VE.floor = VE.ops.length;
  VE.redo = [];
  VE.dirty = audioChanged();
  $("ve-undo").disabled = true;
  $("ve-redo").disabled = true;
}

export function applyScalePresetKey(key) {
  if (!key) { setScaleOp(null, null); return; }
  const keyNum = Number(key);
  if (SCALE_HEIGHT_PRESETS.includes(keyNum)) {
    const target = scaleForHeightPreset(keyNum);
    if (target) setScaleOp(target.w, target.h, key);
    else setScaleOp(null, null);
    return;
  }
  const pct = SCALE_PERCENT_PRESETS.includes(keyNum) ? scaleForPercent(keyNum) : null;
  if (pct) setScaleOp(pct.w, pct.h, key);
}

export function updateScaleCurrent() {
  const scale = opOf("scale");
  const eff = effectiveSize();
  if (!isUncommitted($("ve-scale-w"))) { $("ve-scale-w").value = scale ? scale.w : eff.w || ""; $("ve-scale-w").numFieldRefresh?.(); }
  if (!isUncommitted($("ve-scale-h"))) { $("ve-scale-h").value = scale ? scale.h : eff.h || ""; $("ve-scale-h").numFieldRefresh?.(); }
  if (!isUncommitted($("ve-scale-pct"))) {
    const pct = scale && eff.w ? Math.round((scale.w / eff.w) * 100) : 100;
    $("ve-scale-pct").value = pct;
    $("ve-scale-pct").numFieldRefresh?.();
  }

  const line = $("ve-scale-current");
  if (!eff.w || !eff.h) {
    line.textContent = "";
  } else if (!scale) {
    line.textContent = t("veScaleCurrentOriginal").replace("{sw}", () => eff.w).replace("{sh}", () => eff.h);
  } else {
    const kbps = videoKbps();
    const durS = totalOutMs() / 1000;
    // A silent format has no bitrate to go by; the export tab shows its own estimate.
    let text = kbps != null && durS > 0 && !SILENT_FORMATS.has(exportFormat())
      ? t("veScaleCurrent").replace("{size}", fmtSizeCompact(Math.round(((kbps + AUDIO_KBPS_ESTIMATE) * 1000 / 8) * durS), LANG))
      : t("veScaleCurrentNoSize");
    text = text.replace("{sw}", () => eff.w).replace("{sh}", () => eff.h).replace("{tw}", () => scale.w).replace("{th}", () => scale.h);
    if (scale.w > eff.w || scale.h > eff.h) text += " " + t("veScaleUpscaleNote");
    line.textContent = text;
  }

  const key = currentScalePresetKey();
  // Only a selected height preset that is taller than the source gets the hint.
  $("ve-scale-uphint").classList.toggle("hidden", !(scale && key !== null && SCALE_HEIGHT_PRESETS.includes(Number(key)) && scale.h > eff.h));
  for (const btn of $("ve-scale-presets").querySelectorAll("button")) {
    btn.classList.toggle("sel", key !== null && btn.dataset.key === key);
  }
  // The size the file will have: the chosen target, or the (cropped) source size when unchanged.
  const outSize = scale || eff;
  $("ve-export-scale-summary").textContent = t("veExportScaleSummary").replace("{w}", () => outSize.w).replace("{h}", () => outSize.h);
}

// Single source of truth for the copy-behaviour defaults the expert menu,
// the floating pill window and the folder window all need before settings load.
// Fixed timings and limits: no expert row, so every window reads the same number.
// Re-copying the same prompt inside this window does nothing.
export const COOLDOWN_MS = 2000;
// How long the "Copied!" bubble on a tile or pill lives.
export const BUBBLE_MS = 950;
// How long the pointer rests on an element before its tooltip appears.
export const TOOLTIP_DELAY_MS = 500;
// How long the Undo button on a destructive-action toast stays clickable.
export const UNDO_TOAST_MS = 8000;
// How often the open editor writes its autosave draft.
export const EDITOR_DRAFT_SECS = 5;
// Cap on how many variants one rotating prompt may hold.
export const ROTATE_MAX_ENTRIES = 20;
// Relative luminance (percent) above which text on a coloured area turns black.
export const INK_THRESHOLD_PCT = 25;
export const AUTO_PASTE_DELAY_MS_DEFAULT = 80;
// The double-click time is the system's (Settings > Mouse): asked once per window through
// loadDblClickMs(), until then (or when the ask fails) the stock 400 ms stands.
export const DBL_CLICK_MS_DEFAULT = 400;
let dblClickNow = DBL_CLICK_MS_DEFAULT;
let dblClickLoad = null;
export function dblClickMs() {
  return dblClickNow;
}
export function loadDblClickMs(invoke) {
  if (!dblClickLoad) {
    dblClickLoad = (async () => {
      const ms = Number(await invoke("double_click_time"));
      if (Number.isFinite(ms) && ms > 0) dblClickNow = ms;
    })().catch(() => {});
  }
  return dblClickLoad;
}
// Drag-vs-click distance (px) before a pointer-down becomes a drag.
export const DRAG_THRESHOLD_DEFAULT = 5;
// 0-100, only used while copySound is on (itself default off).
export const COPY_SOUND_VOLUME_DEFAULT = 30;

// Editor fields: colour swatches, the unsaved-change snapshot and the placeholder helper.
import { $, COLORS, flag, modal, modalState, openColorPop, prompts, t } from "./core.js";
import { DYN_VARS, dynToken } from "./promptVars.js";
import { closeColorDotPop, paintColorDot } from "./colorDot.js";
import { modalInitial, colorsExpanded, assignModalInitial, assignColorsExpanded } from "./editorKernel.js";
import { rebaseSaveBase } from "./editorSave.js";

// ---- Modal ----
// Reusable palette: "no color" + free picker + presets, into any container.
// onPick(hex) for none/preset; onCustom(anchor, current) opens the free picker.
// opts.compact (editor only) shortens the row to none, the colours in use (opts.used,
// already ordered), the custom swatch only while a custom colour is selected, and a
// More colors button that shows the full set incl. the free picker.
// opts.noNone omits the "no color" swatch for callers that always need a real colour.
export function buildSwatches(container, selected, onPick, onCustom, opts = {}) {
  const compact = !!opts.compact;
  // The rebuild removes the focused swatch: the keyboard place goes to its successor.
  const held = container.contains(document.activeElement) ? document.activeElement : null;
  const names = held && [...container.children].map((sw) => sw.getAttribute("aria-label"));
  container.innerHTML = "";
  container.classList.toggle("swatches-compact", compact);
  const isCustom = !!selected && !COLORS.includes(selected);

  const mkSwatch = (cls, bg) => {
    const sw = document.createElement("button");
    sw.type = "button";
    sw.className = `swatch ${cls}`.trim();
    if (bg) sw.style.background = bg;
    container.appendChild(sw);
    return sw;
  };

  if (!opts.noNone) {
    const none = mkSwatch("none" + (selected === "" ? " sel" : ""));
    none.title = t("colorNone");
    none.setAttribute("aria-label", t("colorNone"));
    none.addEventListener("click", () => onPick(""));
  }

  if (!compact || isCustom) {
    const custom = mkSwatch("custom" + (isCustom ? " sel" : ""), isCustom ? selected : "");
    custom.title = t("colorCustom");
    custom.setAttribute("aria-label", t("colorCustom"));
    custom.addEventListener("click", () => onCustom(custom, isCustom ? selected : ""));
  }

  let hues = COLORS.slice(1);
  if (compact) {
    hues = (opts.used || []).filter((c) => hues.includes(c));
    // The current choice stays visible even when no other prompt uses it.
    if (selected && COLORS.includes(selected) && !hues.includes(selected)) hues.push(selected);
  }
  for (const c of hues) {
    const sw = mkSwatch(c === selected ? "sel" : "", c);
    sw.title = c;
    sw.setAttribute("aria-label", c);
    sw.addEventListener("click", () => onPick(c));
  }
  if (compact) {
    const more = mkSwatch("more");
    more.textContent = "…";
    more.title = t("colorMore");
    more.setAttribute("aria-label", t("colorMore"));
    more.addEventListener("click", () => {
      if (opts.onMore) opts.onMore();
      else buildSwatches(container, selected, onPick, onCustom);
    });
  }

  if (!held) return;
  // After "More" the first swatch it added, otherwise the same one again.
  const next = held.classList.contains("custom") ? container.querySelector(".swatch.custom")
    : [...container.children].find((sw) => (held.classList.contains("more")
      ? !names.includes(sw.getAttribute("aria-label"))
      : sw.getAttribute("aria-label") === held.getAttribute("aria-label")));
  next?.focus();
}

// Up to eight palette colours in use, most used first, ties in palette order; with
// none in use the first eight of the palette.
function colorsInUse() {
  const hues = COLORS.slice(1);
  const count = new Map();
  for (const p of prompts) if (hues.includes(p.color)) count.set(p.color, (count.get(p.color) || 0) + 1);
  const ranked = hues.filter((c) => count.has(c)).sort((a, b) => count.get(b) - count.get(a) || hues.indexOf(a) - hues.indexOf(b));
  return (ranked.length ? ranked : hues).slice(0, 8);
}

export function renderSwatches(selected) {
  paintColorDot(modal.colorDot, selected);
  buildSwatches(
    $("color-row"),
    selected,
    (hex) => { modalState.color = hex; renderSwatches(hex); closeColorDotPop(true); },
    (anchor, cur) => openColorPop(anchor, cur, (hex) => {
      if (!modalState) return;
      modalState.color = hex;
      renderSwatches(hex);
    }),
    {
      compact: !colorsExpanded,
      used: colorsInUse(),
      onMore: () => { assignColorsExpanded(true); renderSwatches(selected); },
    }
  );
}

// Live caption overlay on the modal media preview: mirrors the on-tile render
// (0 = default size, 1 = auto-scale, else fixed px) so the user sees it as-is.
export function updateCaptionPreview() {
  const el = modal.captionPreview;
  if (!el) return;
  const text = modal.caption.value.trim();
  const size = Number(modal.captionSize.value) || 0;
  el.textContent = text;
  el.classList.toggle("hidden", !text);
  el.classList.toggle("auto", size === 1);
  el.style.fontSize = size > 1 ? `${size}px` : "";
}

// Positions in the modalSnapshot() array that a version restore rewrites.
export const SNAP_RESTORED = { name: 0, text: 1, entries: 16, rotateMode: 17 };
// Serialized content of the open modal: compared on dismiss to detect edits. Keep SNAP_RESTORED
// in step when a field is inserted before one of its positions.
export function modalSnapshot() {
  if (!modalState) return "";
  return JSON.stringify([
    modal.name.value, modal.text.value, modal.caption.value, modal.captionSize.value,
    modal.fontSel.value, modal.sizeSel.value, modalState.color || "", modalState.image || "",
    !!modalState.showImage, modalState.filePath || "", modalState.iconPath || "", modal.fav.classList.contains("active"),
    modalState.tags || [], modal.notesText.value, modalState.hotkey || "", modalState.hotkeyPaste || "",
    // The entry list + mode are edited entirely in memory until Save.
    modalState.rotateEntries || [], modalState.rotateMode || "", !!modalState.rotateAuto,
    modalState.pdfPage || 0,
  ]);
}

// Make the stored prompt the unsaved-change baseline of the open editor: the fields it shows
// then count as edited wherever they differ from it (a recovered crash draft opens that way, so
// closing it asks before the recovered edits are dropped).
export function rebaseModalOnStored(p) {
  try {
    const base = JSON.parse(modalInitial);
    base[SNAP_RESTORED.name] = p.name;
    base[SNAP_RESTORED.text] = p.text;
    base[SNAP_RESTORED.entries] = (p.variants || []).length ? [p.text, ...p.variants] : [];
    assignModalInitial(JSON.stringify(base));
  } catch { assignModalInitial(""); }
  rebaseSaveBase(p);
}

// ---- Editor variable helper ----
// One-line explanation per reserved name, shown as the chip's tooltip.
export const DYN_TIPS = {
  date: "dynDate", time: "dynTime", datetime: "dynDatetime",
  weekday: "dynWeekday", yesterday: "dynYesterday", tomorrow: "dynTomorrow",
  week: "dynWeek", month: "dynMonth", year: "dynYear",
  timestamp: "dynTimestamp", epoch: "dynEpoch",
  clipboard: "dynClipboard", username: "dynUsername",
  uuid: "dynUuid", random: "dynRandom", counter: "dynCounter",
};
// A name or option must not carry the fence characters, or the token breaks.
export const cleanVarPart = (s) => s.replace(/[|{}\n]/g, "").trim();

// Write a placeholder at the caret of the prompt textarea.
export function insertVarToken(body) {
  const ta = modal.text;
  const start = ta.selectionStart ?? ta.value.length;
  const end = ta.selectionEnd ?? start;
  const token = `{?${body}}`;
  ta.focus();
  ta.setSelectionRange(start, end);
  // The editing command keeps Ctrl+Z working and fires the input event itself; it needs a
  // focused field, which a text shown as rendered Markdown is not.
  if (document.activeElement === ta && document.execCommand("insertText", false, token)) return;
  ta.value = ta.value.slice(0, start) + token + ta.value.slice(end);
  ta.setSelectionRange(start + token.length, start + token.length);
  ta.dispatchEvent(new Event("input", { bubbles: true })); // length counter + clear-X
}

// Rebuild the helper for the current feature flags (chips only with promptVars,
// the options field only with choiceVars). `refresh` false (typing in the text) keeps chips that
// already match the flag instead of rebuilding the whole row per keystroke.
export function renderVarHelper(refresh = true) {
  const chips = $("modal-vars-chips");
  const dyn = flag("dynVars");
  chips.classList.toggle("hidden", !dyn);
  $("modal-vars-dyn-hint").classList.toggle("hidden", !dyn);
  const upToDate = !refresh && chips.childElementCount === (dyn ? DYN_VARS.length : 0);
  if (!upToDate) chips.innerHTML = "";
  if (dyn && !upToDate) {
    for (const name of DYN_VARS) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "vars-chip";
      b.textContent = dynToken(name);
      b.title = t(DYN_TIPS[name]); // hover engine themes any [title]
      b.addEventListener("click", () => insertVarToken(dynToken(name)));
      chips.appendChild(b);
    }
  }
  const choice = flag("choiceVars");
  $("modal-var-opts").classList.toggle("hidden", !choice);
  $("modal-vars-choice-hint").classList.toggle("hidden", !choice);
}

export function insertHelperVar() {
  const nameEl = $("modal-var-name");
  const optsEl = $("modal-var-opts");
  const name = cleanVarPart(nameEl.value);
  if (!name) { nameEl.focus(); return; }
  const opts = flag("choiceVars")
    ? optsEl.value.split(",").map(cleanVarPart).filter(Boolean)
    : [];
  insertVarToken(opts.length ? `${name}|${opts.join(",")}` : name);
  nameEl.value = "";
  optsEl.value = "";
}

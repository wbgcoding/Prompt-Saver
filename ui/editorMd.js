// Editor text: length counter, Markdown preview, placeholder bar and field sizing.
import { $, flag, LANG, modal, t, txt } from "./core.js";
import { extractVars } from "./promptVars.js";
import { renderMarkdown } from "./markdown.js";
import { mdEditing, mdLastText, varsRevealed, assignMdEditing, assignMdLastText, assignVarsRevealed } from "./editorKernel.js";
import { renderVarHelper } from "./editorFields.js";
import { rotationUiOn } from "./editorRotate.js";

// ---- live length counter (characters / words) in the editor ----
export let lenRaf = 0;
export function updateLenCounter() {
  const el = $("modal-length");
  if (!el) return;
  // Still a text prompt while the Markdown preview stands in for the textarea; never
  // while rotation replaced the textarea with the variants list instead.
  const on = flag("lengthCounter") && !rotationUiOn() &&
    !(modal.text.classList.contains("hidden") && modal.mdWrap.classList.contains("hidden"));
  el.classList.toggle("hidden", !on);
  if (!on) return;
  const s = modal.text.value;
  const chars = [...s].length; // code points, so emoji count as one
  const words = (s.trim().match(/\S+/g) || []).length;
  const nf = (n) => n.toLocaleString(LANG);
  const units = txt("counterUnits"); // anything but chars/words (an old "tokens" included) shows both
  const parts = [];
  if (units !== "words") parts.push(`${nf(chars)} ${t("lenChars")}`);
  if (units !== "chars") parts.push(`${nf(words)} ${t("lenWords")}`);
  el.textContent = parts.join(" · ");
}
export function scheduleLenCounter() {
  if (lenRaf) return;
  lenRaf = requestAnimationFrame(() => { lenRaf = 0; updateLenCounter(); });
}

export let mdTimer = 0;

export function renderMdPreview(force) {
  const box = modal.mdPreview;
  if (!box) return;
  const s = modal.text.value;
  if (!force && s === mdLastText) return;
  assignMdLastText(s);
  // The only innerHTML in this feature, and it is fed a string assembled purely from
  // escaped slices plus literal tags: see renderMarkdown.
  box.innerHTML = renderMarkdown(s);
  scheduleFitText();
}
export function scheduleMdPreview() {
  // Nothing to draw into while the pane is hidden (its wrapper is what gets hidden, e.g.
  // while the textarea has the focus): but mark it stale, so the next time it is shown it is
  // rebuilt from the current text instead of a stale render.
  if (modal.mdWrap.classList.contains("hidden")) { assignMdLastText(null); return; }
  clearTimeout(mdTimer);
  // A plain timer, deliberately not requestAnimationFrame: a window that paints no
  // frames (occluded, minimised to the tray, restored from it) never runs a rAF
  // callback, and the pane would then sit there empty.
  mdTimer = setTimeout(() => renderMdPreview(), 60);
}

// Bring toolbar, textarea and preview in line with the flags and the picked layout. When
// `rotating`, the variants list is the editing surface, so neither the textarea nor the
// rendered pane may stay in flow (the clear-X wrapper would remain as an empty 120px box above
// the colour row, and the preview would render entry 1 as a stray field).
export function syncMdUi(textVisible, rotating = false) {
  const on = textVisible && !rotating && flag("mdPreview");
  if (!on) assignMdEditing(false);
  // One field: the rendered pane stands in for the textarea and hands it back on a click.
  modal.mdWrap.classList.toggle("hidden", !on || mdEditing);
  // Hide the wrapper, not just the textarea: the clear-X wrapper would stay in flow as an empty
  // box and push the rendered pane down, making the field jump 19px on every handover.
  const field = modal.text.closest(".clear-wrap-ta") || modal.text;
  if (textVisible) {
    const hide = rotating || (on && !mdEditing);
    field.classList.toggle("hidden", hide);
    modal.text.classList.toggle("hidden", hide);
    // Tied to `rotating` alone, not the full `hide`: the mic still dictates into modal.text's
    // value while the rendered preview is on screen, and a stable row visibility across that swap
    // keeps the field from jumping vertically.
    modal.voiceRow.classList.toggle("hidden", rotating);
  }
  // Fill the pane whenever the feature is on, visible or not, so the first paint never depends
  // on the pane already being on screen (else switching to it shows a blank box until the next
  // keystroke).
  clearTimeout(mdTimer);
  if (on) renderMdPreview(true);
}

export function syncVarsUi(textVisible, rotating, fromTyping = false) {
  const varsUi = textVisible && !rotating && flag("promptVars");
  const hasVars = extractVars(modal.text.value).length > 0;
  const showBar = varsUi && (hasVars || varsRevealed);
  if (showBar) assignVarsRevealed(true);
  modal.textBar.classList.toggle("hidden", !showBar);
  modal.varsHint.classList.toggle("hidden", !showBar);
  $("modal-vars-link").classList.toggle("hidden", !varsUi || showBar);
  if (showBar) renderVarHelper(!fromTyping); // chips + insert row follow their flags
}

// The private note is one "+ Note" button until it holds text or the button is pressed; the
// freed height goes to the prompt field.
export function setNotesOpen(open) {
  modal.notesRow.classList.toggle("collapsed", !open);
  scheduleFitText();
}

// The prompt field grows with its content up to the visible dialog height; past
// that it scrolls. The history panel keeps its own cap (history-open).
export function fitEditorTextHeight() {
  const box = modal.root.querySelector(".modal");
  if (!modal.root.classList.contains("tall") || modal.root.classList.contains("history-open")) {
    box.style.removeProperty("--ta-fit");
    return;
  }
  const field = modal.text.classList.contains("hidden") || (flag("mdPreview") && !mdEditing && !modal.mdWrap.classList.contains("hidden"))
    ? modal.mdPreview : modal.text;
  const keep = box.scrollTop;
  box.style.setProperty("--ta-fit", "120px"); // measure the content, not the old height
  const content = field.scrollHeight + 2;
  const fixed = modal.root.querySelector(".modal-name-row").offsetHeight + modal.root.querySelector(".modal-actions").offsetHeight;
  const cap = box.clientHeight - fixed - 48;
  box.style.setProperty("--ta-fit", Math.max(120, Math.min(content, cap)) + "px");
  box.scrollTop = keep;
}
// A plain timer, not requestAnimationFrame: a window that paints no frames (occluded,
// minimised to the tray) never runs a frame callback, and a pending one would block
// every later request (see scheduleMdPreview).
let fitTimer = 0;
export function scheduleFitText() {
  if (fitTimer) return;
  fitTimer = setTimeout(() => { fitTimer = 0; fitEditorTextHeight(); }, 16);
}

// Focus the prompt text field. With the Markdown preview standing in for it, the
// field is hidden until handed over, so a plain focus() would land nowhere.
export function focusModalText() {
  if (flag("mdPreview") && !mdEditing && !modal.mdWrap.classList.contains("hidden")) {
    assignMdEditing(true);
    syncMdUi(true);
  }
  modal.text.focus();
}

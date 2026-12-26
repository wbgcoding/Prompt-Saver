// Editor rotation: the list of entries of a rotating prompt.
import { autoGrow, flag, ICON_DOWN, ICON_TRASH, ICON_UP, invoke, modal, modalState, putIcon, t } from "./core.js";
import { ROTATE_MAX_ENTRIES } from "./copyDefaults.js";
import { extractVars } from "./promptVars.js";

// ---- Rotating prompts (editor) ----
// While active, modalState.rotateEntries holds EVERY entry (index 0 = what would
// otherwise be modal.text's own value): kept separate from modal.text so the two
// never fight over which one is "the" source of truth while the switch is on.
export const rotationActive = () => (modalState?.rotateEntries || []).length > 0;
// rotationActive() answers "does this prompt have stored entries" (confirmModal uses it to
// decide what to preserve on save); this answers "is the rotate list actually shown", false
// while the feature is off even with entries stored. Display decisions must use this one, or a
// prompt edited while the feature is off shows its rotate list with no way back to the
// textarea (its toggle row is hidden too).
export const rotationUiOn = () => rotationActive() && flag("rotatingPrompts");

export function renderRotateUi() {
  if (!modalState) return;
  // UI-gated like syncModalImageUi: the list stays hidden in favour of the plain textarea while
  // the feature is off, even with entries still stored.
  const active = rotationUiOn();
  modal.rotateBadge.classList.toggle("hidden", !active);
  modal.rotateSwitch.checked = active;
  modal.rotateList.classList.toggle("hidden", !active);
  if (!active) return;
  renderRotateEntries();
  modal.rotateMode.value = modalState.rotateMode === "random" ? "random" : "order";
  refreshRotateNext();
  renderRotateAutoBtn();
}

// Mirrors the backend's auto_eligible minus the two feature gates:
// rotatingPrompts already gates this whole row (rotationUiOn), and rotateAuto
// (the feature switch) is checked here so the button disables live if it
// gets flipped off with the editor open.
export function rotateAutoEligibleHere() {
  const filled = (modalState.rotateEntries || []).filter((e) => (e || "").trim()).length;
  return flag("rotateAuto") && !modalState.image && !modalState.filePath && filled >= 2;
}

export function renderRotateAutoBtn() {
  const eligible = rotateAutoEligibleHere();
  modal.rotateAuto.disabled = !eligible;
  const on = eligible && !!modalState.rotateAuto;
  modal.rotateAuto.classList.toggle("active", on);
  modal.rotateAuto.setAttribute("aria-pressed", String(on));
  const hasVars = (modalState.rotateEntries || []).some((entry) => extractVars(entry).length);
  modal.rotateAuto.title = !eligible ? t("rotateAutoUnavailable") : hasVars ? t("rotateAutoVarsHint") : t("rotateAutoTip");
}

// The rebuilt list lost the clicked button: focus goes to the same button of the row the entry
// moved to (or of the one that took a deleted entry's place), or to that row's text when the
// button is unavailable there.
function rerenderRotateFrom(cls, i) {
  renderRotateEntries();
  renderRotateAutoBtn();
  const rows = modal.rotateEntries.children;
  const row = rows[Math.min(i, rows.length - 1)];
  const btn = row?.querySelector(cls);
  (btn && !btn.disabled ? btn : row?.querySelector(".rotate-entry-input"))?.focus();
}

export function renderRotateEntries() {
  const list = modalState.rotateEntries || [];
  const max = ROTATE_MAX_ENTRIES;
  modal.rotateEntries.innerHTML = "";
  list.forEach((entry, i) => {
    const row = document.createElement("div");
    row.className = "rotate-entry-row";
    const num = document.createElement("span");
    num.className = "rotate-entry-num";
    num.textContent = String(i + 1);
    const ta = document.createElement("textarea");
    ta.className = "modal-input rotate-entry-input";
    ta.rows = 1;
    ta.setAttribute("aria-label", t("rotateEntryN").replace("{n}", () => String(i + 1)));
    ta.value = entry;
    // Typing can flip an entry between blank/filled (eligibility) or add/remove
    // a placeholder (the button's hint tooltip): both must stay live, not just on open.
    ta.addEventListener("input", () => { list[i] = ta.value; autoGrow(ta); renderRotateAutoBtn(); });
    const btns = document.createElement("div");
    btns.className = "rotate-entry-btns row-acts";
    const up = document.createElement("button");
    up.type = "button";
    up.className = "icon-btn rotate-entry-move rotate-entry-up";
    up.title = t("rotateMoveUp");
    up.setAttribute("aria-label", t("rotateMoveUp"));
    putIcon(up, ICON_UP);
    up.disabled = i === 0;
    up.addEventListener("click", () => { [list[i - 1], list[i]] = [list[i], list[i - 1]]; rerenderRotateFrom(".rotate-entry-up", i - 1); });
    const down = document.createElement("button");
    down.type = "button";
    down.className = "icon-btn rotate-entry-move rotate-entry-down";
    down.title = t("rotateMoveDown");
    down.setAttribute("aria-label", t("rotateMoveDown"));
    putIcon(down, ICON_DOWN);
    down.disabled = i === list.length - 1;
    down.addEventListener("click", () => { [list[i + 1], list[i]] = [list[i], list[i + 1]]; rerenderRotateFrom(".rotate-entry-down", i + 1); });
    const del = document.createElement("button");
    del.type = "button";
    del.className = "icon-btn rotate-entry-del";
    del.title = t("delete");
    del.setAttribute("aria-label", t("delete"));
    putIcon(del, ICON_TRASH);
    del.disabled = list.length <= 1;
    del.addEventListener("click", () => { list.splice(i, 1); rerenderRotateFrom(".rotate-entry-del", i); });
    btns.append(up, down, del);
    row.append(num, ta, btns);
    modal.rotateEntries.appendChild(row);
    requestAnimationFrame(() => autoGrow(ta));
  });
  modal.rotateAdd.disabled = list.length >= max;
}

// "Next: n/total" + "From the start" only mean anything for an ALREADY SAVED
// rotating prompt: a brand-new or not-yet-multi-entry one has no backend pointer
// to read yet.
export async function refreshRotateNext() {
  if (!modalState) return; // the editor closed while the caller was still waiting
  const list = modalState.rotateEntries || [];
  const showPeek = modalState.mode === "edit" && !!modalState.id && list.length > 1;
  modal.rotateNext.classList.toggle("hidden", !showPeek);
  modal.rotateReset.classList.toggle("hidden", !showPeek);
  if (!showPeek) return;
  const id = modalState.id; // snapshot before the await, re-check after
  try {
    const peek = await invoke("rotation_peek", { id });
    if (peek && modalState.id === id) {
      modal.rotateNext.textContent = t("rotateNextLabel")
        .replace("{n}", String(peek.pos)).replace("{total}", String(peek.total));
    }
  } catch (_) { /* the peek is a convenience readout, never worth surfacing an error for */ }
}

// Editor history: word diff and the version history panel.
import { $, errToast, HISTORY_PREVIEW_LEN, invoke, LANG, libraryEl, modal, modalState, prompts, t, toast } from "./core.js";
import { unroll, unrollBox } from "./motion.js";
import { openMiniMenu, renderGrid } from "./views.js";
import { focusTile } from "./copyFlow.js";
import { rotateState } from "./tiles.js";
import { invalidateLibrarySearch, refreshLastEdited, renderLibrary } from "./library.js";
import { isHistoryTabOpen, renderJournal } from "./journal.js";
import { modalInitial, assignModalInitial, assignMdLastText } from "./editorKernel.js";
import { SNAP_RESTORED, modalSnapshot } from "./editorFields.js";
import { closeModal, confirmDiscardIfDirty } from "./editorSession.js";
import { editorLocked } from "./editorLock.js";
import { updateLenCounter } from "./editorMd.js";
import { syncModalImageUi } from "./editorFile.js";
import { rotationActive, rotationUiOn } from "./editorRotate.js";
import { rebaseSaveBase } from "./editorSave.js";

// Word-level diff between two texts via a classic LCS backtrack, no dependency. O(n*m) on word
// count, so a pathologically huge text falls back to plain text (DIFF_WORD_CAP) instead of
// freezing the editor when the history panel opens.
export const DIFF_WORD_CAP = 2000;
export function diffWords(oldText, newText) {
  const tokenize = (s) => (s || "").split(/(\s+)/).filter((t) => t !== "");
  const a = tokenize(oldText);
  const b = tokenize(newText);
  const n = a.length, m = b.length;
  // Cap on the PRODUCT n*m (the actual DP cost), not each side independently --
  // a long old text diffed against a short new one (or vice versa) is cheap either way.
  if (n * m > DIFF_WORD_CAP * DIFF_WORD_CAP) return null;
  const dp = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
    }
  }
  const out = [];
  let i = 0, j = 0;
  while (i < n && j < m) {
    if (a[i] === b[j]) { out.push({ type: "same", text: a[i] }); i++; j++; }
    else if (dp[i + 1][j] >= dp[i][j + 1]) { out.push({ type: "del", text: a[i] }); i++; }
    else { out.push({ type: "add", text: b[j] }); j++; }
  }
  while (i < n) out.push({ type: "del", text: a[i++] });
  while (j < m) out.push({ type: "add", text: b[j++] });
  return out;
}
// One word-diff computed once, split into each side's highlighted tokens: the left keeps
// "same"/"del", the right "same"/"add". The duplicate finder's columns and the "compare two
// entries" view both call this instead of running their own comparison.
export function splitDiffSides(leftText, rightText) {
  const tokens = diffWords(leftText, rightText);
  if (!tokens) return null; // DIFF_WORD_CAP fallback -- caller shows plain text
  return {
    left: tokens.filter((tk) => tk.type !== "add"),
    right: tokens.filter((tk) => tk.type !== "del"),
  };
}
// Text nodes only: never innerHTML on prompt content, same rule the Markdown
// preview follows (a prompt's own text is fully user-controlled).
export function renderDiffInto(el, tokens) {
  el.textContent = "";
  for (const t of tokens) {
    if (t.type === "same") {
      el.appendChild(document.createTextNode(t.text));
      continue;
    }
    const span = document.createElement("span");
    span.className = t.type === "add" ? "diff-add" : "diff-del";
    span.textContent = t.text;
    el.appendChild(span);
  }
}

// A snapshot's full entry list: index 0 is the base text, 1..n are rotation variants.
export const versionEntries = (v) => (v.variants?.length ? [v.text || "", ...v.variants] : [v.text || ""]);
// The editor's current, unsaved state: the "newer" side of the newest row's diff.
// Built the way a save builds it: with rotation switched off, the visible field is entry 1.
export const liveEntries = () => {
  if (rotationUiOn()) return [...modalState.rotateEntries];
  return [modal.text.value || "", ...(rotationActive() ? modalState.rotateEntries.slice(1) : [])];
};
// Whether the open editor holds unsaved changes in a field a restore writes.
function restoreWouldOverwrite() {
  if (!modalState || !modalInitial) return false;
  try {
    const now = JSON.parse(modalSnapshot()), base = JSON.parse(modalInitial);
    return Object.values(SNAP_RESTORED).some((i) => JSON.stringify(now[i]) !== JSON.stringify(base[i]));
  } catch { return modalSnapshot() !== modalInitial; }
}
// The library can stay open under the editor, its rows built from the prompts as they were.
async function refreshOpenLibraryViews() {
  if (libraryEl.classList.contains("hidden")) return;
  await refreshLastEdited();
  renderLibrary({ keepPlace: true });
  if (isHistoryTabOpen()) renderJournal();
}
let historySeq = 0;
// Drops the listed versions, and a load still under way.
export function clearHistory() {
  historySeq++;
  $("modal-history-body")?.replaceChildren();
}
// Versions listed before the "show more" button.
const HISTORY_VISIBLE = 3;
export async function loadHistory(id) {
  const body = $("modal-history-body");
  if (!body || !id) return;
  body.innerHTML = "";
  body.classList.remove("hist-all");
  const seq = ++historySeq;
  let list = [];
  let failed = null;
  try { list = await invoke("list_versions", { promptId: id }); } catch (err) { failed = { err }; }
  // A slower response for a since-abandoned prompt must not land in the editor
  // after it has already moved on to a different one, and of two overlapping loads
  // for the same prompt only the newest draws its rows.
  if (modalState?.id !== id || seq !== historySeq) return;
  // Say why instead of claiming there are none (a confidential prompt whose vault locked meanwhile).
  if (failed) { errToast(failed.err); return; }
  if (!list.length) {
    const e = document.createElement("div");
    e.className = "hint";
    e.textContent = t("historyEmpty");
    body.appendChild(e);
    return;
  }
  // The newest few show at once; the rest wait behind one button and then scroll inside the
  // section instead of stretching the dialog.
  const extra = list.length - HISTORY_VISIBLE;
  let moreBtn = null;
  if (extra > 0) {
    moreBtn = document.createElement("button");
    moreBtn.type = "button";
    moreBtn.className = "ghost-btn hist-more";
    moreBtn.setAttribute("aria-expanded", "false");
    const moreLabel = () => (extra === 1 ? t("historyShowMoreOne") : t("historyShowMore").replace("{n}", String(extra)));
    moreBtn.textContent = moreLabel();
    moreBtn.addEventListener("click", () => {
      const showing = !body.classList.contains("hist-all");
      unrollBox(body, () => {
        body.classList.toggle("hist-all", showing);
        if (!showing) body.scrollTop = 0;
      });
      moreBtn.setAttribute("aria-expanded", String(showing));
      moreBtn.textContent = showing ? t("historyShowLess") : moreLabel();
    });
  }
  list.forEach((v, idx) => {
    // Diff against whatever came right after this snapshot: the live editor
    // state for the newest row, the next-newer snapshot for every other one. Each
    // side is the FULL entry list (rotation variants included), not just entry 1.
    const olderEntries = versionEntries(v);
    const row = document.createElement("div");
    row.className = "hist-row";
    const head = document.createElement("div");
    head.className = "hist-head";
    const time = document.createElement("span");
    time.className = "hist-time";
    time.textContent = new Date(v.ts * 1000).toLocaleString(LANG);
    const prev = document.createElement("span");
    prev.className = "hist-preview";
    prev.textContent = (v.name ? v.name + ": " : "") + olderEntries[0].slice(0, HISTORY_PREVIEW_LEN);
    head.append(time, prev);
    if (olderEntries.length > 1) {
      const chip = document.createElement("span");
      chip.className = "hist-entries";
      chip.textContent = t("historyEntriesN").replace("{n}", String(olderEntries.length));
      head.appendChild(chip);
    }
    // Explicit expand chevron (collapsed by default) → reveals the COMPLETE text.
    const expand = document.createElement("button");
    expand.type = "button";
    expand.className = "hist-expand";
    expand.title = t("historyExpandToggle");
    expand.setAttribute("aria-label", t("historyExpandToggle"));
    expand.setAttribute("aria-expanded", "false");
    expand.innerHTML = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M6 9l6 6 6-6"/></svg>';
    const restore = document.createElement("button");
    restore.type = "button";
    restore.className = "ghost-btn hist-restore row-acts";
    restore.textContent = t("historyRestore");
    restore.addEventListener("click", async () => {
      try {
        // Unsaved typing is in no version yet, so a restore over it could not be taken back.
        if (restoreWouldOverwrite() && !(await confirmDiscardIfDirty())) return;
        const p = await invoke("restore_version", { versionId: v.id });
        if (!p) return;
        // The restore is stored either way, so the grid and the search always pick it up.
        const pIdx = prompts.findIndex((x) => x.id === p.id);
        if (pIdx >= 0) prompts[pIdx] = p;
        rotateState.delete(p.id); // the restored version can hold another number of entries
        invalidateLibrarySearch();
        // The editor may have moved on to a different (or no) prompt while this
        // invoke was in flight: never write a stale restore into the wrong modal.
        // Nor into the fields a lock has emptied meanwhile.
        if (modalState?.id !== id || editorLocked()) {
          toast(t("historyRestored"));
          await renderGrid(true);
          await refreshOpenLibraryViews();
          return;
        }
        modal.name.value = p.name;
        modal.text.value = p.text;
        // The open editor must pick up the restored rotation entries too, or the
        // next save writes the still-open (stale) entries back over them.
        modalState.rotateEntries = (p.variants || []).length ? [p.text, ...p.variants] : [];
        modalState.rotateMode = p.rotate_mode || "";
        // Everything derived from the text is rebuilt from the restored values: the rendered Markdown
        // pane, the placeholder bar and the entry list.
        assignMdLastText(null);
        syncModalImageUi(modalState.mode);
        updateLenCounter();
        // The restore is already stored: the fields it wrote are no unsaved change
        // (other edits made in the open editor still are).
        try {
          const now = JSON.parse(modalSnapshot()), base = JSON.parse(modalInitial);
          for (const i of Object.values(SNAP_RESTORED)) base[i] = now[i];
          assignModalInitial(JSON.stringify(base));
        } catch { assignModalInitial(modalSnapshot()); }
        rebaseSaveBase(p);
        toast(t("historyRestored"));
        await renderGrid(true);
        await refreshOpenLibraryViews();
        await loadHistory(id); // the restore itself added a fresh snapshot
        // The clicked button went with the old list: the keyboard stays in the history.
        if (modalState?.id === id && document.activeElement === document.body) body.querySelector(".hist-restore")?.focus();
      } catch (err) {
        errToast(err);
      }
    });
    // Keeps the current entry untouched and adds the snapshot as a separate one
    // instead, for comparing them side by side rather than losing whichever
    // version restore_version would have overwritten.
    const saveAsNew = async () => {
      try {
        // The editor closes for the copy, so unsaved typing is asked about first.
        if (modalState?.id === id && !(await confirmDiscardIfDirty())) return;
        const suffix = t("historyRestoreAsNewSuffix").replace("{date}", () => new Date(v.ts * 1000).toLocaleString(LANG));
        const created = await invoke("restore_version_as_new", { versionId: v.id, suffix });
        if (created) {
          // Same staleness guard as the restore button above: the editor may have
          // moved on while this invoke was in flight, so only an editor still on
          // this prompt is closed. The copy shows in the grid either way.
          if (modalState?.id === id) closeModal();
          await renderGrid();
          await refreshOpenLibraryViews();
          focusTile(created.id); // "gets selected after creation" -- see what happened
          toast(t("historyRestoredAsNew"));
        }
      } catch (err) {
        errToast(err);
      }
    };
    row.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      openMiniMenu([{ label: t("historyRestoreAsNew"), run: saveAsNew }], e.clientX, e.clientY);
    });
    row.title = t("historyRowTip");
    head.append(expand, restore);
    const full = document.createElement("div");
    full.className = "hist-full hidden";
    // Building this (word-diffing every entry) is expensive at long prompts /
    // many rotation entries; each row starts collapsed, so defer it to first expand
    // and cache the result: most rows are never opened at all. The newest row compares with
    // the editor, which can change between two expands, so it is built anew each time.
    let fullBuilt = false;
    const buildFull = () => {
      if (fullBuilt) return;
      fullBuilt = idx > 0;
      full.innerHTML = "";
      const newerEntries = idx === 0 ? liveEntries() : versionEntries(list[idx - 1]);
      const newerName = idx === 0 ? modal.name.value : list[idx - 1].name;
      if (v.name !== newerName) {
        const nameRow = document.createElement("div");
        nameRow.className = "hist-name-change";
        const label = document.createElement("span");
        label.className = "hist-name-label";
        label.textContent = t("historyNameChanged") + ": ";
        const oldSpan = document.createElement("span");
        oldSpan.className = "diff-del";
        oldSpan.textContent = v.name || "";
        const newSpan = document.createElement("span");
        newSpan.className = "diff-add";
        newSpan.textContent = newerName || "";
        nameRow.append(label, oldSpan, document.createTextNode(" → "), newSpan);
        full.appendChild(nameRow);
      }
      if (olderEntries.every((e) => !e) && newerEntries.every((e) => !e)) {
        const hint = document.createElement("div");
        hint.className = "hint";
        hint.textContent = t("historyNoText");
        full.appendChild(hint);
      } else {
        const maxLen = Math.max(olderEntries.length, newerEntries.length);
        for (let i = 0; i < maxLen; i++) {
          const hasOlder = i < olderEntries.length;
          const hasNewer = i < newerEntries.length;
          const block = document.createElement("div");
          if (maxLen > 1) {
            block.className = "hist-entry-block";
            const num = document.createElement("div");
            num.className = "hist-entry-num";
            num.textContent = String(i + 1);
            block.appendChild(num);
          }
          const content = document.createElement("div");
          content.className = "hist-entry-content";
          if (!hasNewer) {
            const span = document.createElement("span");
            span.className = "diff-del";
            span.textContent = olderEntries[i];
            content.appendChild(span);
          } else if (!hasOlder) {
            const span = document.createElement("span");
            span.className = "diff-add";
            span.textContent = newerEntries[i];
            content.appendChild(span);
          } else {
            const tokens = diffWords(olderEntries[i], newerEntries[i]);
            if (tokens) renderDiffInto(content, tokens);
            else content.textContent = olderEntries[i]; // DIFF_WORD_CAP fallback: plain text
          }
          block.appendChild(content);
          full.appendChild(block);
        }
      }
    };
    const toggle = () => {
      const open = full.classList.contains("hidden");
      if (open) buildFull();
      unroll(full, open);
      expand.setAttribute("aria-expanded", String(open));
      row.classList.toggle("open", open);
    };
    expand.addEventListener("click", toggle);
    prev.addEventListener("click", toggle); // clicking the preview also expands
    row.append(head, full);
    if (idx >= HISTORY_VISIBLE) row.classList.add("hist-older");
    body.appendChild(row);
  });
  if (moreBtn) body.appendChild(moreBtn);
}

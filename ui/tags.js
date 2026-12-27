// Tags: editor chips, the type-ahead list, the library filter row and the tag manager.
import { $, assignSettings, errToast, flag, hideRestoringFocus, ICON_EDIT, ICON_MERGE, ICON_TRASH, invoke, LANG, modalState, prompts, putIcon, rememberOpener, failToast, t, txt, undoToast } from "./core.js";
import { placePopover } from "./popover.js";
import { invalidateLibrarySearch, libDeadTags, libTags, renderLibrary } from "./library.js";
import { retagPins } from "./recentSearches.js";
import { renderGrid, writeState } from "./views.js";
import { confirmDialog } from "./dialog.js";
import { flipRows } from "./motion.js";

// ---- Tags: chips in the editor, filter row + manager in the library ----
// Names are compared case-insensitively; the backend keeps one canonical casing.
export const tagsOn = () => flag("tags");
export const tagKey = (name) => String(name ?? "").trim().toLowerCase();
export const TAG_MAX_LEN = 60; // keep in sync with MAX_TAG_LEN in views.rs

// Every tag in the library, first-seen casing, sorted alphabetically for a stable filter row.
export function allTags() {
  const seen = new Map();
  for (const p of prompts) {
    for (const name of p.tags || []) {
      const key = tagKey(name);
      if (key && !seen.has(key)) seen.set(key, name);
    }
  }
  return [...seen.values()].sort((a, b) => a.localeCompare(b, LANG));
}

export function tagUsage() {
  const counts = new Map();
  for (const p of prompts) {
    for (const key of new Set((p.tags || []).map(tagKey))) {
      counts.set(key, (counts.get(key) || 0) + 1);
    }
  }
  return counts;
}

// One chip. `as` picks the element so filter chips stay real buttons.
export function tagChipEl(name, as = "span") {
  const chip = document.createElement(as);
  chip.className = "tag-chip";
  if (as === "button") chip.type = "button";
  const label = document.createElement("span");
  label.className = "tag-chip-label";
  label.textContent = name;
  chip.append(label);
  return chip;
}

// Shared floating layer: the type-ahead list.
export const tagSuggest = document.createElement("div");

export const placePop = (el, anchor) => placePopover(el, anchor.getBoundingClientRect());
let tagSuggestActive = -1;
const suggestItems = () => [...tagSuggest.querySelectorAll(".tag-suggest-item")];
// The field keeps real focus while the list is walked, so the highlighted row is
// announced through aria-activedescendant instead of moving focus.
function setTagSuggestActive(i) {
  const items = suggestItems();
  tagSuggestActive = items.length ? Math.max(-1, Math.min(i, items.length - 1)) : -1;
  const input = $("modal-tag-input");
  items.forEach((el, n) => {
    const on = n === tagSuggestActive;
    el.classList.toggle("active", on);
    el.setAttribute("aria-selected", on ? "true" : "false");
    if (on) el.scrollIntoView?.({ block: "nearest" });
  });
  if (!input) return;
  if (tagSuggestActive >= 0) input.setAttribute("aria-activedescendant", items[tagSuggestActive].id);
  else input.removeAttribute("aria-activedescendant");
}
export const closeTagSuggest = () => {
  tagSuggest.classList.add("hidden");
  setTagSuggestActive(-1);
};
// Turns the text of the tag field into chips. Also run before a save and before the check for
// unsaved changes, so a tag not yet confirmed with Enter or a comma is not lost.
export function commitTagInput() {
  const input = $("modal-tag-input");
  if (!input || !modalState) return;
  // A pasted "a, b, c" splits into chips rather than being rejected as one name.
  const parts = input.value.split(",");
  const rest = parts.filter((p) => p.trim() && !addTagToModal(p));
  input.value = rest.join(",").trim();
  if (input.value) failToast(t("tagInvalid"));
  closeTagSuggest();
}

// ---- Editor: assigned chips + type-ahead input ----
export function renderTagChips() {
  const box = $("modal-tag-chips");
  if (!box || !modalState) return;
  box.innerHTML = "";
  for (const name of modalState.tags || []) {
    const chip = tagChipEl(name);
    const del = document.createElement("button");
    del.type = "button";
    del.className = "tag-x";
    del.setAttribute("aria-label", `${t("tagRemove")}: ${name}`);
    del.textContent = "×";
    del.addEventListener("click", () => {
      modalState.tags = modalState.tags.filter((n) => tagKey(n) !== tagKey(name));
      renderTagChips();
    });
    chip.append(del);
    box.appendChild(chip);
  }
  renderTagQuickAdd();
}

// Every tag not yet on this prompt, most used first (ties by name): click to add
// without typing. The first 12 show; a "+N more" chip reveals the rest for the
// current editor session.
const QUICK_ADD_SHOWN = 12;
let quickAddExpanded = false;
export function resetTagQuickAdd() { quickAddExpanded = false; }
export function renderTagQuickAdd() {
  const box = $("modal-tag-quickadd");
  if (!box || !modalState) return;
  box.innerHTML = "";
  if (!tagsOn()) { box.classList.add("hidden"); return; }
  const counts = tagUsage();
  const assigned = new Set((modalState.tags || []).map(tagKey));
  const open = allTags()
    .filter((n) => !assigned.has(tagKey(n)))
    .sort((a, b) => (counts.get(tagKey(b)) || 0) - (counts.get(tagKey(a)) || 0) || a.localeCompare(b, LANG));
  box.classList.toggle("hidden", !open.length);
  box.classList.toggle("expanded", quickAddExpanded);
  if (!open.length) return;
  const label = document.createElement("span");
  label.className = "tag-quickadd-label";
  label.textContent = t("tagQuickAddLabel");
  box.appendChild(label);
  const shown = quickAddExpanded ? open : open.slice(0, QUICK_ADD_SHOWN);
  for (const name of shown) {
    const chip = tagChipEl(name, "button");
    chip.addEventListener("click", () => { addTagToModal(name); renderTagChips(); });
    box.appendChild(chip);
  }
  if (shown.length < open.length) {
    const more = document.createElement("button");
    more.type = "button";
    more.className = "tag-chip tag-quickadd-more";
    more.textContent = t("tagQuickAddMore").replace("{n}", String(open.length - shown.length));
    more.addEventListener("click", () => { quickAddExpanded = true; renderTagQuickAdd(); });
    box.appendChild(more);
  }
}

// Add a typed name to the open editor. Returns false when it is unusable, so the
// input can keep the text instead of silently swallowing it.
export function addTagToModal(raw) {
  if (!modalState) return false;
  const name = String(raw || "").trim();
  if (!name || [...name].length > TAG_MAX_LEN || name.includes(",")) return false;
  const key = tagKey(name);
  if ((modalState.tags || []).some((n) => tagKey(n) === key)) return true; // already on
  // Join the casing the library already uses instead of forking a near-duplicate.
  const known = allTags().find((n) => tagKey(n) === key);
  modalState.tags = [...(modalState.tags || []), known || name];
  renderTagChips();
  return true;
}

// `all` ignores what is typed: that is what the chevron next to the field opens,
// so an existing tag can be picked without knowing its first letters.
export function renderTagSuggest(all = false) {
  const input = $("modal-tag-input");
  if (!input || !modalState) return;
  const q = all ? "" : input.value.trim().toLowerCase();
  const taken = new Set((modalState.tags || []).map(tagKey));
  const hits = allTags()
    .filter((n) => !taken.has(tagKey(n)) && (!q || tagKey(n).includes(q)))
    .slice(0, all ? 40 : 8);
  // Typing with no match just closes: a dropdown that keeps saying "nothing" while
  // the user is still typing a NEW tag is in the way.
  if (!hits.length && !all) { closeTagSuggest(); return; }
  tagSuggest.innerHTML = "";
  if (!hits.length) {
    // Opened by the handle with nothing to offer. The message belongs IN the dropdown: a
    // toast for "there is nothing here yet" reads like an error and is gone before it is
    // understood.
    const empty = document.createElement("div");
    empty.className = "tag-suggest-empty";
    empty.textContent = t(allTags().length ? "tagAllTaken" : "tagNone");
    tagSuggest.appendChild(empty);
  }
  tagSuggestActive = -1;
  input.removeAttribute("aria-activedescendant");
  hits.forEach((name, n) => {
    const item = document.createElement("button");
    item.type = "button";
    item.id = `tag-suggest-item-${n}`;
    item.tabIndex = -1;
    item.setAttribute("role", "option");
    item.setAttribute("aria-selected", "false");
    item.className = "tag-suggest-item";
    item.append(tagChipEl(name));
    item.addEventListener("click", () => {
      addTagToModal(name);
      input.value = "";
      closeTagSuggest();
      input.focus();
    });
    tagSuggest.appendChild(item);
  });
  tagSuggest.setAttribute("role", "listbox");
  // A dropdown belongs to its field, so it takes the field's width.
  tagSuggest.style.minWidth = `${Math.round(input.getBoundingClientRect().width)}px`;
  placePop(tagSuggest, input);
}

export function wireTagInput() {
  const input = $("modal-tag-input");
  if (!input) return;
  input.addEventListener("keydown", (e) => {
    // Keys that pick or confirm an IME candidate (Japanese, Chinese input) belong to the IME.
    if (e.isComposing) return;
    const open = !tagSuggest.classList.contains("hidden");
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (!open) { renderTagSuggest(true); setTagSuggestActive(e.key === "ArrowDown" ? 0 : suggestItems().length - 1); return; }
      const n = suggestItems().length;
      if (!n) return;
      const down = e.key === "ArrowDown";
      // Nothing highlighted yet (a re-render resets it): enter the list at the end the key points to.
      const next = tagSuggestActive < 0 ? (down ? 0 : n - 1) : tagSuggestActive + (down ? 1 : -1);
      setTagSuggestActive((next + n) % n);
      return;
    }
    if (e.key === "Enter") {
      e.preventDefault();
      if (open && tagSuggestActive >= 0) { suggestItems()[tagSuggestActive]?.click(); return; }
      commitTagInput();
      return;
    }
    if (e.key === "Escape" && !tagSuggest.classList.contains("hidden")) {
      e.stopPropagation(); // keep Escape from closing the whole editor
      closeTagSuggest();
      return;
    }
    if (e.key === "Backspace" && !input.value && modalState?.tags?.length) {
      modalState.tags = modalState.tags.slice(0, -1);
      renderTagChips();
    }
  });
  input.addEventListener("input", () => {
    if (input.value.includes(",")) { commitTagInput(); return; }
    renderTagSuggest();
  });
  input.addEventListener("focus", () => renderTagSuggest());
  input.addEventListener("blur", () => setTimeout(closeTagSuggest, 150)); // let a click land first
  const pick = $("modal-tag-pick");
  pick?.addEventListener("mousedown", (e) => e.preventDefault()); // keep the field focused
  pick?.addEventListener("click", () => {
    if (!tagSuggest.classList.contains("hidden")) { closeTagSuggest(); return; }
    input.value = "";
    input.focus(); // first: the focus draws the short list, which the full one then replaces
    renderTagSuggest(true);
  });
}

// ---- Library: filter chips + manager ----
// The bar (and every chip's click listener) doesn't change while the user is
// just typing a search query: skip rebuilding it unless the tag set or the active
// filter actually changed since the last render.
export let _lastTagFilterSig = null;
export function renderTagFilter() {
  const bar = $("library-tagbar");
  if (!bar) return;
  const rerender = () => flipRows($("library-list"), () => renderLibrary());
  if (!tagsOn()) {
    _lastTagFilterSig = null;
    // Only a gone tag from a pinned search stays selected, with a chip that switches it off.
    for (const key of [...libTags]) if (!libDeadTags.has(key)) libTags.delete(key);
    if (libTags.size) renderTagBar(bar, libTags, rerender, []);
    else bar.innerHTML = "";
    // The tag feature went off under an open dialog: just hide it, nothing to hand focus back to.
    $("tag-modal")?.classList.add("hidden");
    return;
  }
  const names = allTags();
  // A tag renamed or deleted elsewhere must not keep filtering the list.
  const live = new Set(names.map(tagKey));
  // A pinned search may ask for a gone tag: that one stays until it is switched off.
  for (const key of [...libDeadTags]) if (live.has(key) || !libTags.has(key)) libDeadTags.delete(key);
  for (const key of [...libTags]) if (!live.has(key) && !libDeadTags.has(key)) libTags.delete(key);
  const sig = LANG + "|" + names.join("") + "" + [...libTags].sort().join("");
  if (sig === _lastTagFilterSig) return;
  _lastTagFilterSig = sig;
  renderTagBar(bar, libTags, rerender);
}

// Shared markup for the library's tag filter bar (#library-tagbar): label, chips, clear and
// manage. With no tag in the library the bar stays empty.
export function renderTagBar(bar, activeSet, rerender, names = allTags()) {
  bar.innerHTML = "";
  const gone = [...activeSet].filter((key) => !names.some((n) => tagKey(n) === key));
  if (names.length || gone.length) {
    // A bare row of chips reads as decoration; the label is what makes it a filter.
    const label = document.createElement("span");
    label.className = "lib-tagbar-label";
    label.textContent = t("tagFilterLabel");
    bar.appendChild(label);
    for (const name of [...names, ...gone]) {
      const chip = tagChipEl(name, "button");
      chip.classList.add("tag-filter");
      const on = activeSet.has(tagKey(name));
      chip.classList.toggle("active", on);
      chip.setAttribute("aria-pressed", String(on));
      chip.addEventListener("click", () => {
        const key = tagKey(name);
        if (activeSet.has(key)) activeSet.delete(key); else activeSet.add(key);
        rerender();
      });
      bar.appendChild(chip);
    }
    if (activeSet.size) {
      const clear = document.createElement("button");
      clear.type = "button";
      clear.className = "tag-action";
      clear.textContent = t("tagClearFilter");
      clear.addEventListener("click", () => { activeSet.clear(); rerender(); });
      bar.appendChild(clear);
    }
    if (names.length) {
      const manage = document.createElement("button");
      manage.type = "button";
      manage.className = "tag-action";
      manage.textContent = t("tagManager");
      manage.addEventListener("click", openTagManager);
      bar.appendChild(manage);
    }
  }
}

// Merging is rename_tag onto a tag that already exists: rename_tag_in dedupes per prompt.
// Used by the Merge button and by a rename that collides with an existing tag. It runs at
// once; the snapshot taken here is what the undo toast puts back.
export async function mergeTagWithUndo(from, into, refresh) {
  const fromKey = tagKey(from);
  const intoKey = tagKey(into);
  const hasTag = (p, key) => (p.tags || []).some((x) => tagKey(x) === key);
  const fromIds = prompts.filter((p) => hasTag(p, fromKey)).map((p) => p.id);
  const intoIds = prompts.filter((p) => hasTag(p, intoKey)).map((p) => p.id);
  // Merging the archive tag hands its role to the target; the undo has to take that back.
  const archive = tagKey(txt("archiveTag")) === fromKey ? txt("archiveTag") : "";
  try { assignSettings(await writeState(() => invoke("rename_tag", { old: from, new: into }))); }
  catch (err) { errToast(err); return; }
  const undoPins = retagPins(from, into);
  await refresh();
  undoToast(
    t("tagMergeDone").replace("{from}", () => from).replace("{into}", () => into),
    () => { undoPins(); return undoTagMerge(from, into, fromIds, intoIds, refresh, archive); },
  );
}

// Undo for a merge: the source tag goes back onto its prompts and the target leaves the
// prompts that only got it through the merge. `archive` is the archive tag's name when the
// source was that tag.
export async function undoTagMerge(from, into, fromIds, intoIds, refresh, archive = "") {
  try {
    if (archive) await invoke("set_ui_text", { key: "archiveTag", value: archive });
    if (fromIds.length) {
      assignSettings(await writeState(() => invoke("batch_prompts", { ids: fromIds, action: "tag-add", tag: from, color: null, favorite: null, viewId: null })));
      const intoSet = new Set(intoIds);
      const onlyMerged = fromIds.filter((id) => !intoSet.has(id));
      if (onlyMerged.length) {
        assignSettings(await writeState(() => invoke("batch_prompts", { ids: onlyMerged, action: "tag-remove", tag: into, color: null, favorite: null, viewId: null })));
      }
    }
  } catch (err) { errToast(err); }
  await refresh();
}

export function openTagManager() {
  const box = $("tag-modal");
  rememberOpener(box);
  box.classList.remove("hidden");
  renderTagManager();
  $("tag-modal-close")?.focus();
}
// Escape, the close button and a click outside hand focus back to the button that opened it.
export function closeTagManager() {
  hideRestoringFocus($("tag-modal"));
}

// Undo for a deleted tag: re-adds the tag text to every prompt that had it, through the
// batch command (rewrite through the store, not prompt by prompt, as in the tag manager's
// refresh()).
export async function restoreDeletedTag(name, ids) {
  const idset = new Set(ids);
  if (ids.length) {
    try {
      assignSettings(await writeState(() => invoke("batch_prompts", { ids, action: "tag-add", tag: name, color: null, favorite: null, viewId: null })));
    } catch (err) { errToast(err); return; }
    const key = tagKey(name);
    for (const p of prompts) {
      if (idset.has(p.id) && !(p.tags || []).some((x) => tagKey(x) === key)) p.tags = [...(p.tags || []), name];
    }
    invalidateLibrarySearch();
  }
  await renderGrid();
  renderTagManager();
  renderLibrary();
}

export function renderTagManager() {
  const list = $("tag-modal-list");
  if (!list) return;
  list.innerHTML = "";
  const counts = tagUsage();
  const names = allTags();
  // The hint explains the row actions, so it goes away with the last row.
  const hint = $("tag-modal-hint");
  if (hint) hint.hidden = !names.length;
  if (!names.length) {
    const empty = document.createElement("p");
    empty.className = "modal-hint tag-manage-empty";
    empty.textContent = t("tagNone");
    list.appendChild(empty);
    return;
  }
  // One backend pass per action, then a full state refetch: a tag on hundreds of
  // prompts is rewritten in the store, never prompt by prompt from here.
  const refresh = async () => {
    await renderGrid();
    renderTagManager();
    renderLibrary();
  };
  // One always-visible icon button per action, labelled by its tooltip and aria-label.
  const actBtn = (act, icon, label, name, danger) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "icon-btn tag-manage-act" + (danger ? " danger" : "");
    b.dataset.act = act;
    b.title = label;
    b.setAttribute("aria-label", label + ": " + name);
    putIcon(b, icon);
    return b;
  };
  for (const name of names) {
    const n = counts.get(tagKey(name)) || 0;
    const row = document.createElement("div");
    row.className = "clip-row tag-manage-row";
    const main = document.createElement("div");
    main.className = "tag-manage-main";
    const label = document.createElement("span");
    label.className = "tag-chip tag-manage-name";
    label.textContent = name;
    label.title = name;
    const count = document.createElement("span");
    count.className = "tag-manage-count";
    count.textContent = n === 1 ? t("tagUsedOne") : t("tagUsedMany").replace("{n}", String(n));
    count.title = t("tagUsageCount");
    main.append(label, count);
    const acts = document.createElement("div");
    acts.className = "tag-manage-acts";
    const rename = actBtn("rename", ICON_EDIT, t("tagRename"), name);
    rename.addEventListener("click", async () => {
      const next = await confirmDialog({
        title: t("tagRenameTitle"),
        message: name,
        confirmLabel: t("save"),
        danger: false,
        input: { type: "text", value: name, placeholder: t("tagsPh") },
      });
      if (next == null || !next.trim()) return;
      const nextTrimmed = next.trim();
      if (nextTrimmed === name) return; // unchanged (a casing change is a rename)
      // Renaming onto an existing tag is really a merge. The name was typed on
      // purpose, so it runs at once and the undo toast covers a slip.
      const existing = tagKey(nextTrimmed) === tagKey(name) ? null : allTags().find((n2) => tagKey(n2) === tagKey(nextTrimmed));
      if (existing) { await mergeTagWithUndo(name, existing, refresh); return; }
      try { assignSettings(await writeState(() => invoke("rename_tag", { old: name, new: nextTrimmed }))); }
      catch (err) { errToast(err); return; }
      retagPins(name, nextTrimmed);
      await refresh();
    });
    const merge = actBtn("merge", ICON_MERGE, t("tagMerge"), name);
    // Merging needs a second tag to merge into.
    merge.disabled = names.length < 2;
    merge.addEventListener("click", async () => {
      const others = allTags().filter((n2) => tagKey(n2) !== tagKey(name));
      const target = await confirmDialog({
        title: t("tagMergeTargetTitle"),
        message: t("tagMergeTargetMsg").replace("{name}", () => name).replace("{n}", String(counts.get(tagKey(name)) || 0)),
        confirmLabel: t("tagMerge"),
        danger: false,
        input: { type: "text", placeholder: t("tagsPh"), datalist: others },
      });
      const trimmed = (target || "").trim();
      if (!trimmed || tagKey(trimmed) === tagKey(name)) return;
      const existing = others.find((n2) => tagKey(n2) === tagKey(trimmed)) || trimmed;
      await mergeTagWithUndo(name, existing, refresh);
    });
    const del = actBtn("delete", ICON_TRASH, t("delete"), name, true);
    del.addEventListener("click", async () => {
      const ok = await confirmDialog({
        title: t("tagDeleteTitle"),
        message: t("tagDeleteMsg").replace("{name}", () => name),
        confirmLabel: t("delete"),
      });
      if (!ok) return;
      const key = tagKey(name);
      const hadIds = prompts.filter((p) => (p.tags || []).some((x) => tagKey(x) === key)).map((p) => p.id);
      try { assignSettings(await writeState(() => invoke("delete_tag", { name }))); }
      catch (err) { errToast(err); return; }
      libTags.delete(key);
      for (const p of prompts) p.tags = (p.tags || []).filter((x) => tagKey(x) !== key);
      invalidateLibrarySearch();
      await refresh();
      undoToast(t("tagDeletedToast").replace("{name}", () => name), () => restoreDeletedTag(name, hadIds));
    });
    acts.append(rename, merge, del);
    row.append(main, acts);
    list.appendChild(row);
  }
}

export function wireTags() {
  tagSuggest.className = "tag-suggest hidden";
  document.body.appendChild(tagSuggest);
  // Keeps the field focused: its blur would hide the list before a slow click lands.
  tagSuggest.addEventListener("mousedown", (e) => e.preventDefault());
  document.addEventListener("pointerdown", (e) => {
    if (!tagSuggest.classList.contains("hidden") &&
        !tagSuggest.contains(e.target) && e.target !== $("modal-tag-input") &&
        !e.target.closest?.(".tag-pick")) closeTagSuggest();
  });
  wireTagInput();
  $("tag-modal-close")?.addEventListener("click", closeTagManager);
  $("tag-modal")?.addEventListener("pointerdown", (e) => {
    if (e.target === $("tag-modal")) closeTagManager();
  });
}

// Additive type filters, shared by the library and the copy history.
import { $, invoke, settings, t } from "./core.js";
import { libTypes } from "./libraryKernel.js";
import { promptType } from "./libraryThumbs.js";

// ---- Additive type filters, shared by the library and the copy history ----
// Nothing picked = every type. "All" clears the set, every other chip toggles itself, so PDF
// and File can be shown together. The pick is stored per window.
export const typeFilterOf = (key) => new Set((settings.ui_texts?.[key] || "").split(",").filter(Boolean));

export function paintTypeChips(box, set) {
  for (const btn of box.querySelectorAll(".lib-type[data-type]")) {
    const type = btn.dataset.type;
    btn.classList.toggle("active", type === "all" ? set.size === 0 : set.has(type));
  }
}

export function storeTypeFilter(set, key) {
  const value = [...set].join(",");
  settings.ui_texts = { ...(settings.ui_texts || {}), [key]: value };
  invoke("set_ui_text", { key, value }).catch(() => {});
}

export function toggleTypeFilter(set, type, box, key) {
  if (type === "all") set.clear();
  else if (!set.delete(type)) set.add(type);
  paintTypeChips(box, set);
  storeTypeFilter(set, key);
}

// The library picks one type from a dropdown; the set keeps holding it so the filter and the
// per-type view mode read it the same way as before.
const LIB_TYPE_OPTIONS = [["all", "filterAll"], ["text", "statTypeText"], ["image", "filterImage"], ["video", "filterVideo"], ["pdf", "filterPdf"], ["file", "filterFile"]];
export function fillLibraryType() {
  const sel = $("library-type");
  if (!sel) return;
  sel.innerHTML = "";
  for (const [v, k] of LIB_TYPE_OPTIONS) {
    const o = document.createElement("option");
    o.value = v; o.textContent = t(k);
    sel.appendChild(o);
  }
  sel.value = libTypes.size ? [...libTypes][0] : "all";
}

// A prompt passes when no type is picked, or when its own type is among them.
export const typeAllowed = (set, p) => set.size === 0 || set.has(promptType(p));

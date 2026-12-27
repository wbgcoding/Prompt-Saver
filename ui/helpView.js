// The help view: search, tabs, collapsed sections and deep links.
import { HELP_CONTENT } from "./help.js";
import { $, debounced, hideRestoringFocus, LANG, rememberOpener, t, txt } from "./core.js";
import { glide, holdPlace, unrollBox } from "./motion.js";
import { pushContent } from "./scenes.js";
import { HELP_SKETCHES } from "./helpSketches.js";

// In-app documentation. EN + DE only (ui/help.js): every other language
// falls back to English rather than showing untranslated placeholder text.
export let helpQuery = "";
export function assignHelpQuery(v) { helpQuery = v; }
export let helpTab = 0;
const helpGlide = {};
export let helpCollapsed = new Set(); // in-memory only; resets each time the dialog opens
export function assignHelpCollapsed(v) { helpCollapsed = v; }

export function helpCategories() {
  return HELP_CONTENT[LANG] || HELP_CONTENT.en;
}

// Section ids are stable keys (see ui/help.js), never translated text. The areas
// after the basics reuse the expert menu and settings names, so a setting and its
// help sit under the same word in all UI languages even though the article content
// itself stays EN/DE-only.
export const HELP_SECTIONS = ["basics", "features", "capture", "tiles", "appearance", "library", "system", "data"];
const HELP_SECTION_LABELS = { basics: "helpSecBasics", features: "expTabFeatures", capture: "expTabCapture", tiles: "expTabTiles", appearance: "expTabAppearance", library: "expTabLibrary", system: "expGroupSystem", data: "settingsSecData" };
export function helpSectionLabel(id) {
  return t(HELP_SECTION_LABELS[id] || "helpSecBasics");
}

// Strips case and diacritics so "ordner"/"Übersicht" match "Ordner"/"ubersicht" alike, and the
// {icon:key} placeholders, which are on screen as pictures.
export const helpNorm = (s) => (s || "").replace(/\{icon:\w+\}/g, " ").toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "");

// Appends text nodes + <mark> spans around every term match, without clearing
// the element first (appendHelpText below calls this between icon swaps). Never
// innerHTML: the search query is user input and must not be parsed as markup.
export function appendTermMarks(el, text, terms) {
  if (!text) return;
  const norm = helpNorm(text);
  const ranges = [];
  for (const term of terms) {
    if (!term) continue;
    let from = 0;
    for (let idx; (idx = norm.indexOf(term, from)) !== -1; from = idx + term.length) {
      ranges.push([idx, idx + term.length]);
    }
  }
  if (!ranges.length) { el.appendChild(document.createTextNode(text)); return; }
  ranges.sort((a, b) => a[0] - b[0]);
  const merged = [ranges[0]];
  for (const r of ranges.slice(1)) {
    const last = merged[merged.length - 1];
    if (r[0] <= last[1]) last[1] = Math.max(last[1], r[1]);
    else merged.push(r);
  }
  let pos = 0;
  for (const [start, end] of merged) {
    if (start > pos) el.appendChild(document.createTextNode(text.slice(pos, start)));
    const mark = document.createElement("mark");
    mark.className = "help-mark";
    mark.textContent = text.slice(start, end);
    el.appendChild(mark);
    pos = end;
  }
  if (pos < text.length) el.appendChild(document.createTextNode(text.slice(pos)));
}

// Where each `{icon:key}` placeholder in ui/help.js gets its picture: the real button's
// own SVG element, read live, never a copy of its path data, so a help sentence naming a
// button always shows it as it looks today.
export const HELP_ICON_SOURCES = {
  screenshot: () => $("snip-btn")?.querySelector("svg")?.outerHTML,
  record: () => $("record-btn")?.querySelector("svg")?.outerHTML,
  ocr: () => $("ocr-btn")?.querySelector("svg")?.outerHTML,
  mic: () => $("voice-btn")?.querySelector("svg")?.outerHTML,
  library: () => $("library-btn")?.querySelector("svg")?.outerHTML,
};

// Builds the inline icon span for one `{icon:key}` placeholder, or null when the
// key is unknown or its button is missing, so the caller then just drops the
// placeholder rather than showing broken markup.
export function helpIconSpan(key) {
  const getSvg = HELP_ICON_SOURCES[key];
  const svg = getSvg && getSvg();
  if (!svg) return null;
  const span = document.createElement("span");
  span.className = "help-icon";
  span.innerHTML = svg;
  const inner = span.firstElementChild;
  if (inner) inner.setAttribute("aria-hidden", "true");
  return span;
}

// Splits text on `{icon:key}` placeholders, swapping each for the real button's
// icon, and marks search terms in the text around them via appendTermMarks.
export function appendHelpText(el, text, terms) {
  const re = /\{icon:([a-zA-Z][a-zA-Z0-9]*)\}/g;
  let last = 0;
  let m;
  while ((m = re.exec(text))) {
    appendTermMarks(el, text.slice(last, m.index), terms);
    const icon = helpIconSpan(m[1]);
    if (icon) el.appendChild(icon);
    last = re.lastIndex;
  }
  appendTermMarks(el, text.slice(last), terms);
}

// The one place help text (title, overview, steps, outcome, settings, tip) is written
// into the DOM: clears the element, then renders icons plus, only when asked, the
// search-term highlight.
export function setHelpText(el, text, terms, highlight) {
  el.textContent = "";
  appendHelpText(el, text, highlight ? terms : []);
}

export function renderHelp() {
  const box = $("help-body");
  const tabBar = $("help-tabs-bar");
  box.innerHTML = "";
  tabBar.innerHTML = "";
  helpGlide.release?.();
  const terms = helpNorm(helpQuery).trim().split(/\s+/).filter(Boolean);
  const searching = terms.length > 0;
  const cats = helpCategories();
  const sections = HELP_SECTIONS.filter((id) => cats.some((c) => c.section === id));
  if (helpTab >= sections.length) helpTab = 0;
  // Tab bar lives in the fixed header (visible while the rows scroll); hidden while
  // searching across every section.
  if (!searching && sections.length > 1) {
    const bar = document.createElement("div");
    bar.className = "expert-tabs";
    sections.forEach((id, i) => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "expert-tab" + (i === helpTab ? " active" : "");
      if (i === helpTab) b.setAttribute("aria-current", "true");
      b.textContent = helpSectionLabel(id);
      b.addEventListener("click", () => {
        const dir = Math.sign(i - helpTab);
        pushContent(box, dir, () => { helpTab = i; box.scrollTop = 0; renderHelp(); }, { inside: true });
      });
      bar.appendChild(b);
    });
    tabBar.appendChild(bar);
    glide(bar, helpGlide);
  }
  const activeSection = searching ? null : sections[helpTab];
  // Fields carry a search weight (title matters far more than a settings line); a
  // term must appear in SOME field for the article to count as a hit at all.
  let list;
  if (searching) {
    const wholeQuery = helpNorm(helpQuery).trim();
    const scored = [];
    for (const cat of cats) {
      const fields = [
        [cat.title, 10],
        [cat.whatItIs, 4],
        [(cat.goals || []).map((g) => g[0]).join(" "), 3],
        [(cat.howTo || []).join(" "), 3],
        [cat.whatHappens || "", 2],
        [cat.settings.join(" "), 2],
        [cat.tip || "", 1],
      ];
      let score = 0;
      let allTermsHit = true;
      for (const term of terms) {
        let termHit = false;
        for (const [text, weight] of fields) {
          if (helpNorm(text).includes(term)) { score += weight; termHit = true; }
        }
        if (!termHit) { allTermsHit = false; break; }
      }
      if (!allTermsHit) continue;
      if (helpNorm(cat.title).includes(wholeQuery)) score += 20;
      scored.push({ cat, score });
    }
    scored.sort((a, b) => b.score - a.score);
    list = scored.map((s) => s.cat);
  } else {
    list = cats.filter((cat) => cat.section === activeSection);
  }
  const shown = list.length;
  if (searching) {
    const hits = document.createElement("div");
    hits.className = "hint help-hits";
    hits.textContent = t("helpHits").replace("{n}", String(shown));
    box.appendChild(hits);
  }
  for (const cat of list) {
    // Reuses the expert menu's group/collapse styling (arrow, spacing, hover); no new CSS
    // for the mechanic.
    // A search with several hits folds each article, except one whose match sits below the
    // title and overview (steps, outcome, settings, tip): it opens so the marked word shows.
    const headNorm = helpNorm(cat.title + " " + cat.whatItIs);
    const hitBelowOverview = searching && terms.some((term) => !headNorm.includes(term));
    const collapsedNow = searching ? shown > 1 && !hitBelowOverview : helpCollapsed.has(cat.title);
    const sec = document.createElement("div");
    sec.className = "expert-group help-group" + (collapsedNow ? " collapsed" : "");
    if (cat.id) sec.dataset.helpId = cat.id;
    const head = document.createElement("div");
    head.className = "expert-group-title collapsible";
    // A real button so the keyboard can open and fold the article; its click bubbles to the
    // header, which owns the one toggle listener.
    const titleSpan = document.createElement("button");
    titleSpan.type = "button";
    titleSpan.className = "expert-group-title-btn help-group-title-text";
    titleSpan.setAttribute("aria-expanded", String(!collapsedNow));
    setHelpText(titleSpan, cat.title, terms, searching);
    head.appendChild(titleSpan);
    if (searching) {
      const badge = document.createElement("span");
      badge.className = "help-sec-badge";
      badge.textContent = helpSectionLabel(cat.section);
      head.appendChild(badge);
    }
    head.addEventListener("click", () => {
      // While searching, folding follows the hits; the browse state stays as the user left it.
      if (!searching) {
        if (helpCollapsed.has(cat.title)) helpCollapsed.delete(cat.title);
        else helpCollapsed.add(cat.title);
      }
      holdPlace(sec);
      unrollBox(sec, () => sec.classList.toggle("collapsed"));
      titleSpan.setAttribute("aria-expanded", String(!sec.classList.contains("collapsed")));
    });
    sec.appendChild(head);
    const body = document.createElement("div");
    body.className = "help-group-body";
    // Four parts per entry: what it is, how to do it, what happens, and the settings that
    // tune it. howTo/whatHappens are optional so a short standalone entry (e.g. the quick
    // launcher) needs no step list.
    const ov = document.createElement("p");
    ov.className = "help-overview";
    setHelpText(ov, cat.whatItIs, terms, searching);
    body.appendChild(ov);
    if (cat.goals && cat.goals.length) {
      // The goal index: each line jumps to the article with that id.
      const ul = document.createElement("ul");
      ul.className = "help-goals";
      for (const [text, id] of cat.goals) {
        const li = document.createElement("li");
        const b = document.createElement("button");
        b.type = "button";
        b.className = "help-goal";
        setHelpText(b, text, terms, searching);
        b.addEventListener("click", () => helpGoto(id));
        li.appendChild(b);
        ul.appendChild(li);
      }
      body.appendChild(ul);
    }
    if (cat.howTo && cat.howTo.length) {
      const ol = document.createElement("ol");
      ol.className = "help-steps";
      for (const step of cat.howTo) {
        const li = document.createElement("li");
        setHelpText(li, step, terms, searching);
        ol.appendChild(li);
      }
      body.appendChild(ol);
    }
    if (cat.sketches && cat.sketches.length) {
      // Sketches only ship English/German labels, matching help.js's own EN/DE
      // scope: every other language falls back to the English drawing.
      const sketchLang = LANG === "de" ? "de" : "en";
      for (const id of cat.sketches) {
        const draw = HELP_SKETCHES[id];
        if (!draw) continue;
        const fig = document.createElement("div");
        fig.className = "help-sketch";
        fig.innerHTML = draw(sketchLang);
        body.appendChild(fig);
      }
    }
    if (cat.whatHappens) {
      const wh = document.createElement("p");
      wh.className = "help-happens";
      setHelpText(wh, cat.whatHappens, terms, searching);
      body.appendChild(wh);
    }
    if (cat.settings.length) {
      const ul = document.createElement("ul");
      ul.className = "help-settings";
      for (const s of cat.settings) {
        const li = document.createElement("li");
        setHelpText(li, s, terms, searching);
        ul.appendChild(li);
      }
      body.appendChild(ul);
    }
    if (cat.tip) {
      const tip = document.createElement("p");
      tip.className = "help-tip";
      const ico = document.createElement("span");
      ico.className = "help-tip-ico";
      ico.setAttribute("aria-hidden", "true");
      ico.innerHTML = '<svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor"><path d="M8 1a5 5 0 0 0-3 9v1.5a1 1 0 0 0 1 1h4a1 1 0 0 0 1-1V10a5 5 0 0 0-3-9zm-1.5 13h3a.5.5 0 0 1 0 1h-3a.5.5 0 0 1 0-1z"/></svg>';
      const txt = document.createElement("span");
      setHelpText(txt, cat.tip, terms, searching);
      tip.appendChild(ico);
      tip.appendChild(txt);
      body.appendChild(tip);
    }
    sec.appendChild(body);
    box.appendChild(sec);
  }
  if (searching && !shown) {
    const empty = document.createElement("div");
    empty.className = "hint";
    empty.textContent = t("helpNoResults");
    box.appendChild(empty);
  }
}

// Shows the article with this id: clears the search, switches to its area, unfolds it and
// scrolls it into view. An unknown id does nothing.
export function helpGoto(id) {
  const cats = helpCategories();
  const cat = cats.find((c) => c.id === id);
  if (!cat) return;
  helpQuery = "";
  $("help-search").value = "";
  const sections = HELP_SECTIONS.filter((s) => cats.some((c) => c.section === s));
  helpTab = Math.max(0, sections.indexOf(cat.section));
  helpCollapsed.delete(cat.title);
  renderHelp();
  const el = document.querySelector(`#help-body [data-help-id="${id}"]`);
  if (!el) return;
  el.scrollIntoView({ block: "start" });
  el.querySelector(".help-group-title-text")?.focus();
}

export function openHelp() {
  rememberOpener($("help"));
  helpQuery = "";
  $("help-search").value = "";
  helpCollapsed = new Set();
  renderHelp();
  $("help").classList.remove("hidden");
}

export function bindHelpView() {
  const helpEl = $("help");
  $("help-open").addEventListener("click", openHelp);
  $("help-close").addEventListener("click", () => hideRestoringFocus(helpEl));
  helpEl.addEventListener("pointerdown", (e) => {
    if (e.target === helpEl) hideRestoringFocus(helpEl);
  });
  // The best hits come first, so a new query starts at the top.
  const renderHelpDebounced = debounced(() => { renderHelp(); $("help-body").scrollTop = 0; });
  $("help-search").addEventListener("input", (e) => { helpQuery = e.target.value; renderHelpDebounced(); });
  return { helpEl };
}

// Motion that stylesheets cannot express. Everything here is interruptible, instant with reduced
// motion or the animation switch off, and runs nothing while the window is hidden.

export function motionOn() {
  if (typeof document === "undefined" || document.hidden) return false;
  if (document.body?.classList.contains("noflag-animations")) return false;
  return !globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
}

// "150ms" or "0.2s" as milliseconds; anything else counts as no motion.
export function durationMs(text) {
  const m = /^\s*(\d*\.?\d+)(ms|s)\s*$/.exec(text || "");
  return m ? Number(m[1]) * (m[2] === "s" ? 1000 : 1) : 0;
}

export function between(a, b, p) {
  const at = (k) => a[k] + (b[k] - a[k]) * p;
  return { x: at("x"), y: at("y"), w: at("w"), h: at("h") };
}

const runs = new WeakMap();
const DONE = Promise.resolve();
const SHUT = {
  height: "0px", paddingTop: "0px", paddingBottom: "0px", marginTop: "0px", marginBottom: "0px",
  borderTopWidth: "0px", borderBottomWidth: "0px",
};

// The element's box as it looks right now, a running animation included.
function boxOf(el) {
  const css = getComputedStyle(el);
  const box = {};
  for (const k of Object.keys(SHUT)) box[k] = k === "height" ? `${el.offsetHeight}px` : css[k];
  return box;
}

// Nothing of the element left, including the gap a flex column puts beside it.
function shutBox(el) {
  const css = el.parentElement && getComputedStyle(el.parentElement);
  const column = css && css.display.includes("flex") && css.flexDirection.startsWith("column");
  const gap = column ? parseFloat(css.rowGap) || 0 : 0;
  return { ...SHUT, marginTop: gap ? `${-gap}px` : "0px" };
}

// Inline overrides for the length of a run; the returned function puts the old ones back.
function holdStyle(el, rules) {
  const before = Object.keys(rules).map((k) => [k, el.style.getPropertyValue(k), el.style.getPropertyPriority(k)]);
  for (const [k, v] of Object.entries(rules)) el.style.setProperty(k, v, "important");
  return () => {
    for (const [k, v, priority] of before) {
      if (v) el.style.setProperty(k, v, priority);
      else el.style.removeProperty(k);
    }
  };
}

// Ends a run and hands the element back to its stylesheet.
function endRun(el) {
  const run = runs.get(el);
  if (!run) return;
  runs.delete(el);
  run.watch?.disconnect();
  run.anim.cancel();
  run.release();
}

// Resolves when the element has arrived; a run that was interrupted never resolves.
function animateBox(el, from, to, release) {
  const css = getComputedStyle(el);
  const duration = durationMs(css.getPropertyValue("--motion-panel"));
  if (!duration || Object.keys(from).every((k) => from[k] === to[k])) {
    release();
    return DONE;
  }
  const grows = parseFloat(to.height) >= parseFloat(from.height);
  const content = el.scrollHeight;
  // "clip" keeps focus() from scrolling a half open panel; a scroller keeps its position.
  const unclip = holdStyle(el, {
    overflow: css.overflowY === "visible" ? "clip" : "hidden",
    "min-height": "0px",
    "flex-shrink": "0",
  });
  const easing = css.getPropertyValue(grows ? "--ease-out" : "--ease-in").trim() || "ease";
  const anim = el.animate([from, to], { duration, easing });
  const run = { anim, release: () => { unclip(); release(); } };
  runs.set(el, run);
  return new Promise((resolve) => {
    anim.onfinish = () => { endRun(el); resolve(); };
    if (!grows || typeof MutationObserver !== "function") return;
    // Content that arrives while the panel opens moves the goal: carry on from here.
    run.watch = new MutationObserver(() => {
      if (el.scrollHeight !== content) unrollBox(el, () => {}).then(resolve);
    });
    run.watch.observe(el, { childList: true, subtree: true, characterData: true });
  });
}

// Opens or closes an element by unrolling its height. The class "hidden" stays the truth: it is
// set at once, and a closing element is only kept painted, out of reach, until it has rolled up.
export function unroll(el, open) {
  const display = getComputedStyle(el).display;
  const seen = display !== "none";
  const from = seen ? boxOf(el) : shutBox(el);
  endRun(el);
  el.classList.toggle("hidden", !open);
  // Inside something hidden there is nothing to see, and it must not surface half way later.
  if (!motionOn() || el.parentElement?.closest?.(".hidden")) return DONE;
  if (open) return animateBox(el, from, boxOf(el), () => {});
  if (!seen) return DONE;
  const show = holdStyle(el, { display });
  const wasInert = el.inert;
  el.inert = true;
  return animateBox(el, from, shutBox(el), () => { show(); el.inert = wasInert; });
}

// For a change that makes a box taller or shorter (a collapsed group, "show more"): the height
// unrolls from where it stands to where the change leaves it. While it shrinks the box carries
// "unrolling", so the stylesheet can keep the leaving content painted.
export function unrollBox(el, change) {
  const from = boxOf(el);
  endRun(el);
  change();
  if (!motionOn()) return DONE;
  const to = boxOf(el);
  if (parseFloat(to.height) < parseFloat(from.height)) el.classList.add("unrolling");
  return animateBox(el, from, to, () => el.classList.remove("unrolling"));
}

// Content that folds near the end of a scrolled list would shorten it past the scroll position
// and pull the clicked heading away. A mark at the lower edge of the view keeps the room this
// position needs; it moves up with the reader, and a redraw of the list drops it.
export function holdPlace(el) {
  let box = el.parentElement;
  while (box && !/auto|scroll/.test(getComputedStyle(box).overflowY)) box = box.parentElement;
  if (!box) return;
  let mark = box.querySelector(":scope > .scroll-hold");
  const place = () => { mark.style.top = `${box.scrollTop + box.clientHeight - 1}px`; };
  if (!mark) {
    mark = document.createElement("div");
    mark.className = "scroll-hold";
    mark.setAttribute("aria-hidden", "true");
    box.appendChild(mark);
    const follow = () => {
      if (mark.isConnected) place();
      else box.removeEventListener("scroll", follow);
    };
    box.addEventListener("scroll", follow, { passive: true });
  }
  place();
}

// Another page in the same scroller must not inherit the room.
export function dropPlace(box) {
  box?.querySelector(":scope > .scroll-hold")?.remove();
}

// A dialog whose list gets shorter (a filter, a search) keeps the height it had, so its controls
// stay under the pointer. It may still grow; a closed dialog and a new width forget.
export function keepHeight(dialog, limit) {
  if (typeof ResizeObserver !== "function") return;
  let tallest = 0;
  let width = 0;
  new ResizeObserver(() => {
    if (dialog.offsetWidth !== width) {
      width = dialog.offsetWidth;
      tallest = 0;
      dialog.style.minHeight = "";
    }
    const now = dialog.offsetHeight;
    if (now && now <= tallest) return;
    tallest = now;
    dialog.style.minHeight = now ? `min(${now}px, ${limit})` : "";
  }).observe(dialog);
}

// Fades an element that a redraw may replace: "since" is when the change happened, so the
// replacement carries on where the old one stood. The element has to be in the page.
export function fadeSince(el, since, from, to) {
  if (!el || !motionOn()) return;
  const css = getComputedStyle(el);
  const duration = durationMs(css.getPropertyValue("--motion-panel"));
  const done = performance.now() - since;
  if (!(done < duration)) return;
  const anim = el.animate([from, to], { duration, easing: css.getPropertyValue("--ease-out").trim() || "ease" });
  anim.currentTime = done;
}

// What appears in place of something else (another tab's panel, another tool's or item's fields)
// slides down a little while it fades in. Its space is its own from the first frame.
export function enter(el) {
  fadeSince(el, performance.now(), { opacity: 0, translate: "0 -8px" }, { opacity: 1, translate: "0 0" });
}

// One short run of an element with the duration and curve the stylesheet names.
function play(el, frames, length, curve, options = {}) {
  if (!el || !motionOn()) return null;
  const css = getComputedStyle(el);
  const duration = durationMs(css.getPropertyValue(length));
  if (!duration) return null;
  return el.animate(frames, { duration, easing: css.getPropertyValue(curve).trim() || "ease", ...options });
}

const shakes = new WeakMap();

// A "no" for an entry that was not accepted. What is wrong stays readable beside the field.
export function shake(el) {
  if (shakes.get(el)?.playState === "running") return;
  const run = play(el, ["0", "-4px", "4px", "-2px", "0"].map((x) => ({ translate: x })), "--motion-panel", "--ease-move");
  if (run) shakes.set(el, run);
}

// The sign of a button that switches between two states (play and pause) arrives with a small pop.
export function popIcon(el) {
  play(el, [{ opacity: 0, scale: 0.6 }, { opacity: 1, scale: 1 }], "--motion-fast", "--ease-out");
}

// The width of a progress bar as a shift of its full-width fill, so nothing is laid out again.
export function setFill(el, pct) {
  el.style.transform = `translateX(${pct - 100}%)`;
}

const DRAW_SPREAD = 250;

// Charts draw themselves from left to right: columns rise one after the other, bars run out.
export function drawChart(columns, bars) {
  columns.forEach((el, i) => play(el, [{ clipPath: "inset(100% 0 0 0)" }, { clipPath: "inset(0)" }],
    "--motion-panel", "--ease-out", { delay: (i / columns.length) * DRAW_SPREAD, fill: "backwards" }));
  bars.forEach((el) => play(el, [{ transform: "translateX(-100%)" }, { transform: "none" }], "--motion-panel", "--ease-out"));
}

const sweeps = new WeakMap();

// Shows or hides what password fields hold. The change is made at once; a copy of the field in
// its old look lies on top and is cut away by an edge that runs over the field: to the right when
// the text is shown, back to the left when it is hidden. Readable text is always left of the
// edge, so a second press turns around where the edge stands.
export function revealPassword(fields, show) {
  for (const field of fields) {
    const old = sweeps.get(field);
    const at = old?.run.effect.getComputedTiming().progress;
    const from = at == null ? (show ? 0 : 1) : old.from + (old.to - old.from) * at;
    old?.end();
    const css = field.value && field.offsetWidth && motionOn() ? getComputedStyle(field) : null;
    const cover = css && field.cloneNode(false);
    if (cover) {
      cover.type = show ? "password" : "text";
      cover.value = field.value;
      cover.removeAttribute("id");
      cover.setAttribute("aria-hidden", "true");
      cover.tabIndex = -1;
      cover.inert = true;
      Object.assign(cover.style, {
        position: "absolute", left: `${field.offsetLeft}px`, top: `${field.offsetTop}px`,
        width: `${field.offsetWidth}px`, height: `${field.offsetHeight}px`, margin: "0",
        borderColor: css.borderColor, pointerEvents: "none",
      });
    }
    field.type = show ? "text" : "password";
    if (!cover) continue;
    const to = show ? 1 : 0;
    const cut = (edge) => ({
      clipPath: show ? `inset(0 0 0 ${edge * 100}%)` : `inset(0 ${(1 - edge) * 100}% 0 0)`,
    });
    field.after(cover);
    cover.scrollLeft = field.scrollLeft;
    // Linear, so the turning point above is where the edge is seen.
    const run = play(cover, [cut(from), cut(to)], "--motion-panel", "", { easing: "linear", fill: "both" });
    if (!run) { cover.remove(); continue; }
    // A timer and not the end of the run: that would wait while the window is hidden.
    const timer = setTimeout(() => end(), durationMs(css.getPropertyValue("--motion-panel")));
    const end = () => { clearTimeout(timer); sweeps.delete(field); run.cancel(); cover.remove(); };
    sweeps.set(field, { run, from, to, end });
  }
}

const MARKS = {
  check: '<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M9 16.2 4.8 12l-1.9 1.9L9 20 21.1 7.9 19.2 6Z"/></svg>',
};
const covers = new WeakMap();

// Marks what was just copied. In a text bubble the mark leads the words and goes when they do.
// With "hold" it stands in for an icon for that many milliseconds; the icon keeps its box, so
// nothing around it moves.
export function swapIcon(el, name, hold = 0) {
  if (!el || !MARKS[name]) return;
  const mark = document.createElement("span");
  mark.className = hold ? `swap-${name} over` : `swap-${name}`;
  mark.setAttribute("aria-hidden", "true");
  mark.innerHTML = MARKS[name];
  if (!hold) {
    el.insertBefore(mark, el.firstChild);
    return;
  }
  covers.get(el)?.();
  const host = el.parentElement;
  if (!host || !el.offsetWidth) return;
  host.classList.add("swap-host"); // before measuring: it makes the host the offset parent
  mark.style.left = `${el.offsetLeft + el.offsetWidth / 2}px`;
  mark.style.top = `${el.offsetTop + el.offsetHeight / 2}px`;
  host.appendChild(mark);
  el.classList.add("swapped");
  const end = () => {
    clearTimeout(timer);
    covers.delete(el);
    mark.remove();
    el.classList.remove("swapped");
    host.classList.remove("swap-host");
  };
  const timer = setTimeout(end, hold);
  covers.set(el, end);
}

const FLIP_MAX = 60;
const flights = new WeakMap();
let typing = false;

// Typing lasts until the next press or a key outside a search field.
for (const type of ["input", "keydown", "pointerdown"]) {
  globalThis.document?.addEventListener?.(type, (e) => {
    typing = type !== "pointerdown" && !!e.target?.matches?.('input[id$="-q"], input[id$="-search"]');
  }, true);
}

// The keyed rows that are on screen, by key, with the place they are painted at.
function rowsInView(container) {
  const frame = container.getBoundingClientRect();
  const top = Math.max(frame.top, 0);
  const left = Math.max(frame.left, 0);
  const bottom = Math.min(frame.bottom, globalThis.innerHeight);
  const right = Math.min(frame.right, globalThis.innerWidth);
  const seen = new Map();
  for (const el of container.querySelectorAll("[data-flip]")) {
    const r = el.getBoundingClientRect();
    if (r.width && r.height && r.bottom > top && r.top < bottom && r.right > left && r.left < right) {
      seen.set(el.dataset.flip, { el, x: r.left, y: r.top });
    }
  }
  return seen;
}

// Sends every row that moved from its old place to its new one. "still" names a row that has to
// land at once.
function glideRows(container, before, still) {
  if (typing || !motionOn()) return;
  const css = getComputedStyle(container);
  const duration = durationMs(css.getPropertyValue("--motion-panel"));
  if (!duration) return;
  // A row still on its way is measured where it will end up.
  for (const el of container.querySelectorAll("[data-flip]")) flights.get(el)?.cancel();
  const moved = [];
  for (const [key, now] of rowsInView(container)) {
    const was = before.get(key);
    if (!was || key === still) continue;
    const x = was.x - now.x;
    const y = was.y - now.y;
    if (Math.abs(x) >= 1 || Math.abs(y) >= 1) moved.push({ el: now.el, x, y });
  }
  if (moved.length > FLIP_MAX) return;
  const easing = css.getPropertyValue("--ease-move").trim() || "ease";
  for (const { el, x, y } of moved) {
    // "add" keeps whatever offset the stylesheet gives the row.
    flights.set(el, el.animate(
      [{ translate: `${x}px ${y}px` }, { translate: "0px 0px" }],
      { duration, easing, composite: "add" },
    ));
  }
}

// Runs a change that reorders, adds or removes the rows of a list (elements with data-flip) and
// lets those on screen glide to their new place. The change runs at once and its result is
// handed back, a promise included.
export function flipRows(container, change, still) {
  if (!container || typing || !motionOn()) return change();
  const before = rowsInView(container);
  const result = change();
  if (typeof result?.then !== "function") {
    glideRows(container, before, still);
    return result;
  }
  return result.then((value) => {
    glideRows(container, before, still);
    return value;
  });
}

const sameBox = (a, b) => !!a && !!b && a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h;

// One marker slides between the .active children of a strip of tabs or segments. It follows
// re-renders and size changes by itself. A strip that is rebuilt on every render passes the same
// memory object each time, so the marker starts where the old one stood, and calls
// memory.release() before it drops the old strip. Without a measurable active tab the strip
// keeps its own active look. "onResize" runs before the marker is placed after a size change.
export function glide(container, memory = {}, onResize) {
  if (!container) return () => {};
  memory.release?.();
  const watched = new WeakSet();
  const mo = typeof MutationObserver === "function" ? new MutationObserver(() => place()) : null;
  const ro = typeof ResizeObserver === "function" ? new ResizeObserver(() => { onResize?.(); place(); }) : null;

  function watch(el) {
    if (!ro || watched.has(el)) return;
    watched.add(el);
    ro.observe(el);
  }

  function shownBox() {
    const run = memory.anim?.playState === "running" ? memory.anim : null;
    const p = run?.effect.getComputedTiming().progress;
    return p == null ? memory.box : between(memory.from, memory.box, p);
  }

  function move(marker, item, box) {
    const fresh = !marker;
    if (fresh) {
      marker = document.createElement("span");
      marker.className = "glide-marker";
      marker.setAttribute("aria-hidden", "true");
      container.appendChild(marker);
    }
    const fill = item.style.getPropertyValue("--view-color");
    if (fill) marker.style.setProperty("--glide-fill", fill);
    else marker.style.removeProperty("--glide-fill");
    const key = [...container.children].filter((c) => c !== marker).indexOf(item);
    if (!fresh && key === memory.key && sameBox(box, memory.box)) return;
    // Only a change of tab glides; a new size or language puts the marker straight there.
    const travels = memory.box && (key !== memory.key || memory.anim?.playState === "running");
    const from = travels ? shownBox() : null;
    memory.anim?.cancel();
    Object.assign(memory, { anim: null, key, box, from });
    marker.style.width = `${box.w}px`;
    marker.style.height = `${box.h}px`;
    marker.style.transform = `translate(${box.x}px, ${box.y}px)`;
    if (!from || sameBox(from, box) || !motionOn()) return;
    const css = getComputedStyle(container);
    const duration = durationMs(css.getPropertyValue("--motion-fast"));
    if (!duration) return;
    memory.anim = marker.animate(
      [
        { transform: `translate(${from.x}px, ${from.y}px) scale(${from.w / box.w}, ${from.h / box.h})` },
        { transform: `translate(${box.x}px, ${box.y}px) scale(1, 1)` },
      ],
      { duration, easing: css.getPropertyValue("--ease-move").trim() || "ease" },
    );
  }

  function place() {
    if (!container.isConnected) {
      memory.release();
      return;
    }
    // The class makes the strip the offset parent, so it goes on before measuring.
    if (!container.classList.contains("glide-on")) container.classList.add("glide-on");
    const marker = container.querySelector(":scope > .glide-marker");
    const item = container.querySelector(":scope > .active");
    const forced = globalThis.matchMedia?.("(forced-colors: active)").matches;
    const box = item && !forced
      ? { x: item.offsetLeft, y: item.offsetTop, w: item.offsetWidth, h: item.offsetHeight }
      : null;
    if (box?.w && box.h) {
      move(marker, item, box);
    } else {
      marker?.remove();
      container.classList.remove("glide-on");
      memory.anim?.cancel();
      Object.assign(memory, { anim: null, box: null });
    }
    watch(container);
    for (const child of container.children) {
      if (!child.classList.contains("glide-marker")) watch(child);
    }
    mo?.takeRecords(); // our own writes must not call us again
  }

  memory.release = () => {
    mo?.disconnect();
    ro?.disconnect();
  };
  place();
  mo?.observe(container, {
    childList: true, subtree: true, characterData: true,
    attributes: true, attributeFilter: ["class", "style"],
  });
  return place;
}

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
  if (!motionOn()) return DONE;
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

const sameBox = (a, b) => !!a && !!b && a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h;

// One marker slides between the .active children of a strip of tabs or segments. It follows
// re-renders and size changes by itself. A strip that is rebuilt on every render passes the same
// memory object each time, so the marker starts where the old one stood. Without a measurable
// active tab the strip keeps its own active look.
export function glide(container, memory = {}) {
  if (!container) return () => {};
  const watched = new WeakSet();
  const mo = typeof MutationObserver === "function" ? new MutationObserver(() => place()) : null;
  const ro = typeof ResizeObserver === "function" ? new ResizeObserver(() => place()) : null;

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
      mo?.disconnect();
      ro?.disconnect();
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

  place();
  mo?.observe(container, {
    childList: true, subtree: true, characterData: true,
    attributes: true, attributeFilter: ["class", "style"],
  });
  return place;
}

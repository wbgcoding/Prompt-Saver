// The large movements of the main window: a page pushing the last one out, a tile growing into the
// editor and going back, the colours of a new theme fading in, and the tiles rising once at start.
// Same rules as motion.js: the action itself never waits, every run can be interrupted, and
// without motion the result is simply there.
import { durationMs, motionOn } from "./motion.js";

const cssToken = (el, name) => getComputedStyle(el).getPropertyValue(name).trim();
const toPx = (n) => `${n}px`;

// Inline overrides for the length of a run; the returned function puts the old ones back.
function holdStyles(el, rules) {
  const before = Object.keys(rules).map((k) => [k, el.style.getPropertyValue(k), el.style.getPropertyPriority(k)]);
  for (const [k, v] of Object.entries(rules)) el.style.setProperty(k, v, "important");
  return () => {
    for (const [k, v, priority] of before) {
      if (v) el.style.setProperty(k, v, priority);
      else el.style.removeProperty(k);
    }
  };
}

// ---- One page pushes the other out ----

const pushes = new WeakMap(); // frame -> the run on it

export function endPush(frame) {
  pushes.get(frame)?.end();
}

// How far the current page still is from its place.
function offsetNow(frame) {
  const run = pushes.get(frame);
  const p = run?.anims[0]?.effect.getComputedTiming().progress;
  return p == null ? 0 : run.from * (1 - p);
}

// "leaving" already lies where the old page stood; "fresh" are the new page's elements. Both move
// by the width of the frame, so the two pages stay edge to edge all the way.
function push(frame, leaving, fresh, back, start, release) {
  const width = frame.clientWidth * (back ? -1 : 1);
  const duration = durationMs(cssToken(frame, "--motion-page"));
  if (!width || !duration) { release(); return; }
  const timing = { duration, easing: cssToken(frame, "--ease-move") || "ease" };
  const from = start + width;
  const anims = fresh.map((el) => el.animate([{ translate: toPx(from) }, { translate: "0px" }], timing));
  anims.push(leaving.animate([{ translate: toPx(start) }, { translate: toPx(-width) }], timing));
  let over = false;
  const end = () => {
    if (over) return;
    over = true;
    clearTimeout(timer);
    pushes.delete(frame);
    for (const a of anims) a.cancel();
    release();
  };
  // A timer and not the end of the animation: that would wait while the window is hidden.
  const timer = setTimeout(end, duration);
  pushes.set(frame, { anims, from, end });
}

// For a page whose content is rebuilt in place. "change" swaps the content of "page"; the nodes it
// dropped are kept for the length of the run in a copy of the bare page element, out of reach.
// "dir" is 1 for a page further on, -1 for one further back, 0 for the same page.
// With "inside" the page is its own frame (a scroller), else the frame is its parent.
export async function pushContent(page, dir, change, { inside = false, also = [] } = {}) {
  const frame = inside ? page : page.parentElement;
  if (!dir || !motionOn()) {
    if (frame) endPush(frame);
    return change();
  }
  const start = offsetNow(frame);
  endPush(frame);
  const old = [...page.childNodes];
  const shown = also.filter((el) => el.offsetWidth).map((el) => el.cloneNode(true));
  for (const el of shown) for (const x of [el, ...el.querySelectorAll("[id]")]) x.removeAttribute("id");
  const css = getComputedStyle(page);
  const top = page.scrollTop;
  const box = {
    position: "absolute", margin: "0px", "z-index": "0", overflow: "hidden", "pointer-events": "none",
    top: toPx(inside ? 0 : page.offsetTop), left: toPx(inside ? 0 : page.offsetLeft),
    width: toPx(page.offsetWidth), height: toPx(page.offsetHeight),
  };
  const ghost = page.cloneNode(false);
  ghost.removeAttribute("id");
  ghost.classList.add("page-leaving");
  ghost.setAttribute("aria-hidden", "true");
  ghost.inert = true;
  if (inside) {
    ghost.className = "page-leaving";
    Object.assign(box, { width: toPx(page.clientWidth), height: toPx(page.clientHeight), padding: css.padding,
      display: css.display, "flex-direction": css.flexDirection, gap: css.gap });
  } else if (css.boxShadow !== "none") {
    box["box-shadow"] = css.boxShadow;
  }
  const result = await change();
  const gone = old.filter((n) => !n.isConnected);
  if (!gone.length || !motionOn()) return result;
  holdStyles(ghost, box);
  ghost.append(...gone, ...shown);
  if (inside) ghost.firstElementChild?.style.setProperty("margin-top", toPx(-top));
  const fresh = inside ? [...page.children] : [page, ...also.filter((el) => el.offsetWidth)];
  const release = inside && css.position === "static" ? holdStyles(page, { position: "relative" }) : () => {};
  frame.append(ghost);
  push(frame, ghost, fresh, dir < 0, start, () => { ghost.remove(); release(); });
  return result;
}

// For pages that are elements of their own and are shown by turns. "change" hides one and shows
// the other; the hidden one stays painted, out of reach, until it has left.
export function pushPages(frame, leaving, entering, dir, change) {
  if (!dir || !motionOn() || !leaving.offsetWidth) {
    endPush(frame);
    change();
    return;
  }
  const start = offsetNow(frame);
  endPush(frame);
  const css = getComputedStyle(leaving);
  const room = leaving.getBoundingClientRect().top - frame.getBoundingClientRect().top - frame.clientTop;
  const box = {
    display: css.display, position: "absolute", margin: "0px", "z-index": "0",
    width: toPx(leaving.offsetWidth), height: toPx(leaving.offsetHeight),
  };
  const own = css.overflowY !== "visible";
  const height = leaving.offsetHeight;
  const show = holdStyles(leaving, box);
  const settle = holdStyles(frame, { position: "relative", "overflow-y": "hidden" });
  const wasInert = leaving.inert;
  leaving.inert = true;
  const release = () => { show(); settle(); leaving.inert = wasInert; };
  try {
    change();
  } catch (e) {
    release();
    throw e;
  }
  // Never past the lower edge of the dialog, which would give it something to scroll to.
  const cut = holdStyles(leaving, {
    top: toPx(frame.scrollTop + room), left: toPx(entering.offsetLeft),
    height: toPx(Math.max(0, Math.min(height, frame.clientHeight - room))),
    ...(own ? {} : { overflow: "clip" }),
  });
  push(frame, leaving, [entering], dir < 0, start, () => {
    cut();
    release();
  });
}

// ---- A tile grows into the editor ----

let growth = null;

const boxStyle = (r) => ({ left: toPx(r.left), top: toPx(r.top), width: toPx(r.width), height: toPx(r.height) });

// The transform that lays a box of the size "to" over the place "from".
export function overlay(from, to) {
  return `translate(${from.left - to.left}px, ${from.top - to.top}px) scale(${from.width / to.width}, ${from.height / to.height})`;
}

// A copied video would start to play by itself, and with sound: its picture of this moment is enough.
function stillVideos(tile, copy) {
  const from = [...tile.querySelectorAll("video")];
  copy.querySelectorAll("video").forEach((v, i) => {
    v.removeAttribute("autoplay");
    v.removeAttribute("src");
    const film = from[i];
    if (!film?.videoWidth || film.readyState < 2) return;
    const still = document.createElement("canvas");
    still.width = film.videoWidth;
    still.height = film.videoHeight;
    still.className = v.className;
    const css = getComputedStyle(film);
    for (const k of ["position", "inset", "width", "height", "objectFit", "objectPosition", "borderRadius", "zIndex"]) still.style[k] = css[k];
    still.getContext("2d").drawImage(film, 0, 0);
    v.replaceWith(still);
  });
}

// The tile's colour as one sheet that travels between the tile and the dialog, with the tile's own
// face on the end that lies on the grid. The dialog rides beneath it and is never see-through: on
// the way back it goes once the sheet covers it.
function grow(tile, dialog, open) {
  // A run that is cut short hands over the place and the colour it had reached.
  const at = growth && { box: dialog.getBoundingClientRect(), opacity: getComputedStyle(growth.sheet).opacity };
  growth?.end();
  const a = tile.getBoundingClientRect();
  const b = dialog.getBoundingClientRect();
  const duration = durationMs(cssToken(tile, open ? "--motion-page" : "--motion-panel"));
  if (!a.width || !b.width || !duration) return;
  const css = getComputedStyle(tile);
  const sheet = document.createElement("div");
  const face = tile.cloneNode(true);
  stillVideos(tile, face);
  const host = document.createElement("div");
  host.className = "tile-growth";
  host.setAttribute("aria-hidden", "true");
  host.inert = true;
  Object.assign(sheet.style, boxStyle(b), { background: css.background, borderRadius: getComputedStyle(dialog).borderRadius });
  sheet.className = "tile-growth-sheet";
  Object.assign(face.style, boxStyle(a));
  face.classList.remove("dragging", "kb-focus", "kb-leaving");
  face.removeAttribute("id");
  host.append(sheet, face);
  document.body.append(host);
  const timing = { duration, easing: cssToken(tile, open ? "--ease-out" : "--ease-move") || "ease", fill: "both" };
  const small = overlay(a, b);
  const start = at?.box.width ? overlay(at.box, b) : open ? small : "none";
  const goal = open ? "none" : small;
  const steps = open
    ? [{ transform: start, opacity: at?.opacity ?? 1 }, { opacity: at?.opacity ?? 1, offset: 0.7 }, { transform: goal, opacity: 0 }]
    : [{ transform: start, opacity: at?.opacity ?? 0 }, { opacity: 1, offset: 0.4 }, { transform: goal, opacity: 1 }];
  // The face keeps its size and stays in the middle of the sheet.
  const middle = `${b.left + b.width / 2 - a.left - a.width / 2}px ${b.top + b.height / 2 - a.top - a.height / 2}px`;
  const looks = open
    ? [{ translate: "0px 0px", opacity: at ? 0 : 1 }, { opacity: 0, offset: 0.65 }, { translate: middle, opacity: 0 }]
    : [{ translate: middle, opacity: 0 }, { opacity: 0, offset: 0.5 }, { translate: "0px 0px", opacity: 1 }];
  const anims = [
    sheet.animate(steps, timing),
    face.animate(looks, timing),
    dialog.animate([{ transform: start, transformOrigin: "0 0" }, { transform: goal, transformOrigin: "0 0" }], timing),
    ...(open ? [] : [dialog.animate([{ opacity: 1 }, { opacity: 1, offset: 0.4 }, { opacity: 0, offset: 0.41 }, { opacity: 0 }], timing)]),
    // The tile itself is away meanwhile; ends with the run, whatever becomes of the tile.
    tile.animate([{ opacity: 0 }, { opacity: 0 }], { duration }),
  ];
  const end = () => {
    clearTimeout(timer);
    for (const x of anims) x.cancel();
    host.remove();
    growth = null;
  };
  const timer = setTimeout(end, duration);
  growth = { end, sheet };
}

// Called around the moment the dialog appears or goes. Answers whether the tile takes part; the
// class keeps the dialog from its usual growing out of the press.
export function growFrom(tile, dialog) {
  const root = dialog.parentElement;
  const takesPart = !!tile && motionOn();
  root.classList.toggle("from-tile", takesPart);
  if (takesPart) grow(tile, dialog, true);
  else growth?.end();
  return takesPart;
}

export function shrinkTo(tile, dialog) {
  const takesPart = !!tile && motionOn();
  dialog.parentElement.classList.toggle("from-tile", takesPart);
  if (takesPart) grow(tile, dialog, false);
  else growth?.end();
}

// ---- A new theme fades in ----

let heldChange = null;

// A change still waiting for its frame is made now, so nothing later is painted over by it.
export function settleFade() {
  const run = heldChange;
  heldChange = null;
  run?.();
}

export const fadePending = () => !!heldChange;

let fades = 0;

// Fades the whole window from its old look to the one "change" gives it. Only the picture of the
// old look is laid over the window: a page that is itself part of the fade takes no clicks.
export function crossfade(change) {
  settleFade();
  const root = document.documentElement;
  if (!motionOn() || typeof document.startViewTransition !== "function") {
    change();
    return;
  }
  const fade = ++fades;
  root.style.viewTransitionName = "";
  heldChange = change;
  const run = document.startViewTransition(() => {
    // The picture does the fading: hundreds of tiles easing their own colours below it would stutter.
    root.classList.add("motion-off");
    if (heldChange === change) settleFade();
    void root.offsetWidth;
    root.classList.remove("motion-off");
    if (fade === fades) root.style.viewTransitionName = "none";
  });
  // A skipped transition rejects these; the change itself was made all the same.
  run.ready.catch(() => {});
  run.finished.catch(() => {}).then(() => { if (fade === fades) root.style.viewTransitionName = ""; });
}

// ---- The tiles rise once at start ----

const STEP = 40;
const SPREAD = 300;
const RISE_MAX = 150;

export function riseDelay(i, count) {
  return count > 1 ? i * Math.min(STEP, SPREAD / (count - 1)) : 0;
}

// Holds the tiles back until the returned function lets them go. The window may still be hidden
// here, so only the user's own choice against motion counts.
export function prepareRise(grid) {
  if (document.body.classList.contains("noflag-animations")) return () => {};
  if (globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return () => {};
  const duration = durationMs(cssToken(grid, "--motion-panel"));
  const tiles = [...grid.querySelectorAll(".cell > .tile")];
  if (!duration || tiles.length > RISE_MAX) return () => {};
  const easing = cssToken(grid, "--ease-out") || "ease";
  const anims = tiles.map((el, i) => {
    const anim = el.animate(
      [{ opacity: 0, translate: "0px 18px" }, { opacity: 1, translate: "0px 0px" }],
      { duration, easing, delay: riseDelay(i, tiles.length), fill: "backwards" },
    );
    anim.pause();
    return anim;
  });
  return (run = true) => {
    for (const anim of anims) {
      if (run) anim.play();
      else anim.cancel();
    }
  };
}

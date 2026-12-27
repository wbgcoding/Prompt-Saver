// The large movements of the main window: a page pushing the last one out, a tile growing into the
// editor and going back, the colours of a new theme fading in, and the tiles rising once at start.
// Same rules as motion.js: the action itself never waits, every run can be interrupted, and
// without motion the result is simply there.
import { durationMs, finishFold, motionOn } from "./motion.js";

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

// Laying out and painting the new page can take longer than a frame. A run that started before
// that picture stands would skip its first part, so everything waits, in place, for one full frame.
const BACKSTOP = 1000;

// How long a movement waits for content that is still being fetched.
const CONTENT_WAIT = 150;

// Plays the animations together and calls "done" once. The timer only covers a window that is
// hidden meanwhile, which gets no frames.
function playTogether(anims, duration, done, content) {
  let wait = 0;
  let over = false;
  const go = () => {
    if (over) return;
    wait = requestAnimationFrame(() => {
      wait = requestAnimationFrame(() => { for (const a of anims) a.play(); });
    });
  };
  if (content) Promise.race([content, new Promise((r) => setTimeout(r, CONTENT_WAIT))]).then(go, go);
  else go();
  const timer = setTimeout(done, duration + BACKSTOP);
  anims[0].onfinish = done;
  return () => { over = true; cancelAnimationFrame(wait); clearTimeout(timer); };
}

function heldAnim(el, frames, timing) {
  const anim = el.animate(frames, timing);
  anim.pause();
  return anim;
}

// "leaving" already lies where the old page stood; "fresh" are the new page's elements. Both move
// by the width of the page that lies on the left, so they stay edge to edge all the way. Both ends
// are held ("both"): a page back in its old place for one frame after the run is a flash.
function push(frame, leaving, fresh, back, start, release, room = frame.clientWidth, content = null) {
  const width = room * (back ? -1 : 1);
  const duration = durationMs(cssToken(frame, "--motion-page"));
  if (!width || !duration) { release(); return; }
  const timing = { duration, easing: cssToken(frame, "--ease-page") || "ease", fill: "both" };
  const from = start + width;
  const slide = (el) => heldAnim(el, [{ translate: toPx(from) }, { translate: "0px" }], timing);
  const out = heldAnim(leaving, [{ translate: toPx(start) }, { translate: toPx(-width) }], timing);
  const anims = [out, ...fresh.map(slide)];
  let over = false;
  const end = () => {
    if (over) return;
    over = true;
    stop();
    pushes.delete(frame);
    for (const a of anims) a.cancel();
    release();
  };
  const stop = playTogether(anims, duration, end, content);
  // New elements in place of the fresh ones take over their movement where it stands.
  const renew = (els) => {
    for (const a of anims.splice(1)) a.cancel();
    for (const el of els) {
      const anim = slide(el);
      anim.currentTime = out.currentTime;
      if (out.playState === "running") anim.play();
      anims.push(anim);
    }
  };
  pushes.set(frame, { anims, from, end, leaving, renew });
}

// ---- A dialog takes the size of its new content ----

const sizeRuns = new WeakMap(); // dialog -> the run on it

export const sizeOf = (box) => ({ w: box?.offsetWidth || 0, h: box?.offsetHeight || 0 });

export function endSize(box) {
  sizeRuns.get(box)?.end();
}

// Lets a dialog that is as large as its content travel from the size "was" to the one it has now.
// "pin" is a page that has its final size from the first frame, so its content is laid out once;
// it stays at least "tall" while a taller old page still leaves inside it.
export function settleSize(box, was, pin = sizeRuns.get(box)?.pin, tall = sizeRuns.get(box)?.tall || 0) {
  if (!box) return;
  const before = sizeRuns.get(box);
  const time = before?.anim.currentTime;
  const running = before?.anim.playState === "running";
  endSize(box);
  const now = sizeOf(box);
  if (!motionOn() || !was.w || !now.w || (was.w === now.w && was.h === now.h)) return;
  const duration = durationMs(cssToken(box, "--motion-page"));
  if (!duration) return;
  const held = pin && holdStyles(pin, { width: toPx(pin.offsetWidth), height: toPx(Math.max(pin.offsetHeight, tall)), flex: "none" });
  box.classList.add("resizing");
  // A redraw that leaves the goal where it was does not start the movement over.
  const goesOn = before && before.to.w === now.w && before.to.h === now.h;
  const from = goesOn ? before.from : was;
  const anim = heldAnim(box, [
    { width: toPx(from.w), height: toPx(from.h) }, { width: toPx(now.w), height: toPx(now.h) },
  ], { duration, easing: cssToken(box, "--ease-page") || "ease", fill: "both" });
  const end = () => {
    if (sizeRuns.get(box) !== run) return;
    stop();
    sizeRuns.delete(box);
    anim.cancel();
    box.classList.remove("resizing");
    held?.();
  };
  const run = { end, pin, tall, anim, from, to: now };
  sizeRuns.set(box, run);
  const stop = playTogether([anim], duration, end);
  if (goesOn) {
    anim.currentTime = time;
    if (running) anim.play();
  }
}

// For a page that is filled only once "content" has arrived: the dialog keeps its size until then,
// instead of shrinking around the empty page and growing again. Content that takes long lets the
// page be used meanwhile, never lower than the last one.
function sizeAfter(box, was, pin, content) {
  let from = was;
  let free = holdStyles(box, { width: toPx(was.w), height: toPx(was.h) });
  box.classList.add("resizing");
  const timer = setTimeout(() => {
    free();
    box.classList.remove("resizing");
    free = holdStyles(box, { "min-height": toPx(was.h) });
    from = sizeOf(box);
  }, CONTENT_WAIT);
  const end = () => {
    if (sizeRuns.get(box) !== run) return;
    clearTimeout(timer);
    sizeRuns.delete(box);
    free();
    box.classList.remove("resizing");
  };
  const run = { end, pin, anim: {}, to: {} };
  sizeRuns.set(box, run);
  const arrived = () => {
    if (sizeRuns.get(box) !== run) return;
    end();
    settleSize(box, from, pin);
  };
  content.then(arrived, arrived);
}

// Redraws a page in place. A push that is on its way goes on with the new elements, and the
// dialog around it follows its new size.
export function redrawPage(page, box, draw) {
  const run = pushes.get(page);
  const shown = !!box?.offsetWidth;
  const was = shown && sizeOf(box);
  run?.leaving.remove();
  draw();
  if (run) {
    run.renew([...page.children]);
    page.append(run.leaving);
  }
  if (shown) settleSize(box, was);
}

// For a page whose content is rebuilt in place. "change" swaps the content of "page"; the nodes it
// dropped are kept for the length of the run in a copy of the bare page element, out of reach.
// "dir" is 1 for a page further on, -1 for one further back, 0 for the same page.
// With "inside" the page is its own frame (a scroller), else the frame is its parent. "box" is a
// dialog whose size follows the content.
export async function pushContent(page, dir, change, { inside = false, also = [], box: dialog = null } = {}) {
  const frame = inside ? page : page.parentElement;
  if (!dir || !motionOn()) {
    finishFold();
    if (frame) endPush(frame);
    endSize(dialog);
    return change();
  }
  const start = offsetNow(frame);
  const was = sizeOf(dialog);
  const tall = page.clientHeight;
  finishFold();
  endPush(frame);
  endSize(dialog);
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
  if (inside) box.height = toPx(Math.max(tall, page.clientHeight));
  holdStyles(ghost, box);
  ghost.append(...gone, ...shown);
  if (inside) ghost.firstElementChild?.style.setProperty("margin-top", toPx(-top));
  const fresh = inside ? [...page.children] : [page, ...also.filter((el) => el.offsetWidth)];
  // A list that fits once the dialog has grown shows no scroll bar on the way there.
  const release = inside
    ? holdStyles(page, {
      ...(css.position === "static" ? { position: "relative" } : {}),
      ...(page.scrollHeight <= page.clientHeight ? { "overflow-y": "hidden" } : {}),
    })
    : () => {};
  frame.append(ghost);
  push(frame, ghost, fresh, dir < 0, start, () => { ghost.remove(); release(); });
  if (dialog) settleSize(dialog, was, inside ? page : undefined, tall);
  return result;
}

// For pages that are elements of their own and are shown by turns. "change" hides one and shows
// the other; the hidden one stays painted, out of reach, until it has left. "content" is a promise
// for what the new page still has to fetch.
export function pushPages(frame, leaving, entering, dir, change, content = null) {
  if (!dir || !motionOn() || !leaving.offsetWidth) {
    finishFold();
    endPush(frame);
    endSize(frame);
    const size = sizeOf(frame);
    change();
    if (content && size.w && motionOn()) sizeAfter(frame, size, entering, content);
    return;
  }
  const start = offsetNow(frame);
  const was = sizeOf(frame);
  const tall = frame.clientHeight;
  finishFold();
  endPush(frame);
  endSize(frame);
  const wide = frame.clientWidth;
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
  // Never past the lower edge of the dialog, old or new, which would give it something to scroll to.
  const cut = holdStyles(leaving, {
    top: toPx(frame.scrollTop + room), left: toPx(entering.offsetLeft),
    height: toPx(Math.max(0, Math.min(height, Math.max(tall, frame.clientHeight) - room))),
    ...(own ? {} : { overflow: "clip" }),
  });
  push(frame, leaving, [entering], dir < 0, start, () => {
    cut();
    release();
  }, dir < 0 ? frame.clientWidth : wide, content);
  if (content) sizeAfter(frame, was, entering, content);
  else settleSize(frame, was, entering);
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
    tile.animate([{ opacity: 0 }, { opacity: 0 }], { duration, fill: "both" }),
  ];
  const end = () => {
    clearTimeout(timer);
    for (const x of anims) x.cancel();
    host.remove();
    growth = null;
  };
  const timer = setTimeout(end, duration + BACKSTOP);
  anims[0].onfinish = end;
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

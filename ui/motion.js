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

// ---- fold ----
// A fold changes the layout at once and once more at the end. In between only pictures move:
// what folds is cut at its lower edge, everything around it glides from where it stood, and a
// card that shows the fold takes its bottom line, or its whole look, along.

const DONE = Promise.resolve();
const ROOM = "-48px"; // a cut leaves this much for a shadow and a focus ring
// Every run rests this long at its goal: shortly before an animation ends the browser goes back to
// drawing, and laying out, each frame itself. By then nothing moves any more.
const REST = 50;
let folding = null; // the run on screen
let batched = null; // the calls of this task, prepared together before the next paint

const asPx = (n) => `${Math.round(n * 100) / 100}px`;
const noBox = (r) => !r || (!r.width && !r.height);
const rects = (nodes) => new Map(nodes.map((node) => [node, node.getBoundingClientRect()]));

// The children of a node, those of a wrapper without a box of its own included.
const shownChildren = (node) => [...(node.children || [])].flatMap(
  (c) => (getComputedStyle(c).display === "contents" ? [c, ...shownChildren(c)] : [c]));

// An element and what holds it, up to the dialog it stands in.
function lineOf(el) {
  const line = [];
  for (let e = el; e && e !== document.body; e = e.parentElement) {
    line.unshift(e);
    if (e.classList.contains("modal")) break;
  }
  return line;
}

// What a change of these items can move, outer parts first.
function partsOf(items) {
  const lines = items.map((item) => lineOf(item.el));
  const parts = new Set();
  for (let depth = 0; lines.some((line) => line[depth]); depth++) {
    for (const line of lines) {
      const el = line[depth];
      if (el) (el.parentElement ? shownChildren(el.parentElement) : [el]).forEach((node) => parts.add(node));
    }
  }
  for (const item of items) if (item.box) shownChildren(item.el).forEach((node) => parts.add(node));
  return [...parts];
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

// Starts one part of a run: along the way with its curve, then at rest at the goal.
function carry(run, node, from, to, options = {}) {
  const { length, easing } = run.timing;
  const anim = node.animate([{ ...from, easing }, { ...to, offset: length / (length + REST) }, to],
    { duration: length + REST, fill: "both", ...options });
  run.anims.push(anim);
  return anim;
}

// Takes the run off the screen and leaves the layout where the last change put it.
function halt() {
  const run = folding;
  folding = null;
  run.watches.forEach((watch) => watch.disconnect());
  run.arrows.filter((arrow) => arrow.playState === "paused").forEach((arrow) => arrow.play());
  run.anims.forEach((anim) => anim.cancel());
  run.undo.reverse().forEach((undo) => undo());
  return run;
}

function arrive() {
  halt().items.forEach((item) => item.resolve());
}

// For a movement that measures or moves the same box: a fold on the way is done first.
export function finishFold() {
  if (folding) arrive();
}

// An element that is set without motion leaves the run; what else moves there is done at once.
function forget(el) {
  batched?.items.delete(el);
  if (!folding?.items.has(el)) return;
  folding.items.delete(el);
  arrive();
}

// Notes the picture as shown, a run on the way included, and makes the change of all these items.
function queue(added, change) {
  const batch = batched || { start: new Map(), cuts: new Map(), items: new Map() };
  for (const [node, rect] of rects(partsOf([...added, ...(folding?.items.values() || [])]))) {
    if (!batch.start.has(node)) batch.start.set(node, rect);
  }
  if (folding) {
    for (const [node, shownCut] of folding.cuts) batch.cuts.set(node, shownCut());
    for (const [el, other] of halt().items) batch.items.set(el, other);
  }
  change();
  for (const item of added) {
    batch.items.delete(item.el); // the newest comes last and names the curve
    batch.items.set(item.el, item);
  }
  if (batched) return;
  batched = batch;
  queueMicrotask(prepare);
}

// What gives its height to a fold (a text field above it) is held at its largest height, laid out
// as tall as before: the cut then shows the height it has on the way. Returns the held parts and
// what draws the frame of each.
function holdGiving(items, start, cuts, end, undo) {
  const giving = [...items.values()].flatMap((item) => item.gives || []).filter((node) => !noBox(end.get(node)));
  const sized = [...new Set(giving)].map((node) => {
    const css = getComputedStyle(node);
    const own = node.getBoundingClientRect().height;
    const shown = (start.get(node)?.height || 0) - (cuts.get(node) || 0);
    const frame = paints(css) ? node : [...node.children].find((c) => !noBox(c.getBoundingClientRect()) && paints(getComputedStyle(c)));
    return { node, own, frame: frame || node, tall: Math.max(own, shown, end.get(node).height), margin: parseFloat(css.marginBottom) || 0 };
  });
  for (const { node, own, frame, tall, margin } of sized) {
    const size = { flex: "0 0 auto", height: asPx(tall), "min-height": "0", "max-height": "none", "box-sizing": "border-box" };
    if (frame !== node) undo.push(holdStyle(frame, { ...size, flex: "1 1 auto" }));
    undo.push(holdStyle(node, { ...size, "margin-bottom": asPx(margin - (tall - own)) }));
  }
  return new Map(sized.map(({ node, frame }) => [node, frame]));
}

// The larger of the two layouts is held until the run ends.
function holdLarger(item, shown, end, undo) {
  const { el } = item;
  const closing = item.box ? end.height < shown - 0.5 : !item.open;
  if (!closing) return false;
  el.classList.add("unrolling");
  undo.push(() => el.classList.remove("unrolling"));
  if (!item.box) {
    undo.push(holdStyle(el, { display: item.display }));
    const was = el.inert;
    el.inert = true;
    undo.push(() => { el.inert = was; });
  } else if (el.getBoundingClientRect().height < shown - 0.5) {
    // What the change took away cannot be shown again: the box alone keeps its height.
    undo.push(holdStyle(el, { "min-height": asPx(shown), "box-sizing": "border-box" }));
  }
  return true;
}

// Styles are copied out before the run writes any: a live style read after a write lays out again.
const LOOK = ["backgroundColor", "borderBottomLeftRadius", "borderBottomRightRadius", "borderColor", "borderRadius",
  "borderStyle", "borderTopLeftRadius", "borderTopRightRadius", "borderWidth", "boxShadow", "overflowX", "overflowY",
  "position", "backgroundImage", ...["Top", "Right", "Bottom", "Left"].flatMap(
    (side) => ["Width", "Style", "Color"].map((what) => `border${side}${what}`))];
const lookOf = (css) => Object.fromEntries(LOOK.map((k) => [k, css[k]]));

const paints = (css) => css.backgroundImage !== "none" || css.boxShadow !== "none" || parseFloat(css.borderBottomWidth) > 0
  || !/^(transparent|rgba\(.*, 0\))$/.test(css.backgroundColor);

// A decoration of the run, out of reach and of the reading order.
function ornament(rules) {
  const el = document.createElement("i");
  el.className = "motion-edge";
  el.setAttribute("aria-hidden", "true");
  Object.assign(el.style, rules);
  return el;
}

// The four distances of the cut an element shows right now: top, right, bottom, left.
function insetOf(el) {
  const [top, right = top, bottom = top, left = right] = getComputedStyle(el).clipPath.replace(/^inset\(| round.*|\)$/g, "")
    .split(" ").map((v) => parseFloat(v) || 0);
  return [top, right, bottom, left];
}

// A cut would take a card's shadow with it, so its look moves to two plates: the upper one
// stands, the lower one travels with the edge. They lie inside the card; for a dialog, which
// cuts what it holds, they lie behind it and follow its way.
function plates(run, card, css, held, way, c0, c1, place, behind) {
  const height = held.height;
  const top = Math.max(parseFloat(css.borderTopLeftRadius) || 0, parseFloat(css.borderTopRightRadius) || 0,
    Math.min(48, (height - Math.max(c0, c1)) / 2));
  const [head, foot] = [0, 1].map(() => ornament({
    ...place, zIndex: "-1", borderWidth: css.borderWidth, borderStyle: css.borderStyle, borderColor: css.borderColor,
    borderRadius: css.borderRadius, background: css.backgroundColor, boxShadow: css.boxShadow,
  }));
  head.style.clipPath = `inset(${ROOM} ${ROOM} ${asPx(height - top)} ${ROOM})`;
  const still = holdStyle(card, { transition: "none" });
  const bare = { background: "none", "box-shadow": "none", "border-color": "transparent" };
  if (!behind) Object.assign(bare, { isolation: "isolate" }, css.position === "static" ? { position: "relative" } : {});
  const clothe = holdStyle(card, bare);
  // Not at the end: a rule for the last child stays with the card's own.
  for (const plate of [head, foot]) {
    if (behind) card.parentElement.insertBefore(plate, card);
    else card.insertBefore(plate, card.lastElementChild);
  }
  run.undo.push(() => {
    head.remove();
    foot.remove();
    clothe(); // the colours come back at once, not by a transition of their own
    void getComputedStyle(card).backgroundColor;
    still();
  });
  const x = behind ? [way.x0, way.x1] : [0, 0];
  const y = behind ? [way.y0, way.y1] : [0, 0];
  const at = (c, i) => ({ translate: `${asPx(x[i])} ${asPx(y[i] - c)}`, clipPath: `inset(${asPx(c + top)} ${ROOM} ${ROOM} ${ROOM})` });
  if (behind) carry(run, head, ...[0, 1].map((i) => ({ translate: `${asPx(x[i])} ${asPx(y[i])}` })));
  carry(run, foot, at(c0, 0), at(c1, 1));
  return () => insetOf(foot)[0] - top;
}

// The bottom line of a card travels with its cut edge. A scrolling card cannot hold it, unless
// what frames it lies inside of it.
function bottomLine(run, card, css, c0, c1, inside) {
  const line = parseFloat(css.borderBottomWidth);
  if (!line || (!inside && /auto|scroll/.test(css.overflowY))) return;
  const radius = Math.max(parseFloat(css.borderBottomLeftRadius) || 0, parseFloat(css.borderBottomRightRadius) || 0);
  const side = (name) => `${css[`border${name}Width`]} ${css[`border${name}Style`]} ${css[`border${name}Color`]}`;
  const el = ornament({
    ...(inside ? { left: "0", right: "0", bottom: "0" }
      : { left: `-${css.borderLeftWidth}`, right: `-${css.borderRightWidth}`, bottom: `-${css.borderBottomWidth}` }),
    height: asPx(Math.max(radius, line)), borderLeft: side("Left"), borderRight: side("Right"), borderBottom: side("Bottom"),
    borderRadius: `0 0 ${css.borderBottomRightRadius} ${css.borderBottomLeftRadius}`,
  });
  // A card that hides its overflow would hide the line in its own border.
  if (!inside && /hidden|clip/.test(css.overflowY)) {
    run.undo.push(holdStyle(card, { overflow: "clip", "overflow-clip-margin": css.borderBottomWidth }));
  }
  if (!inside && css.position === "static") {
    card.classList.add("motion-host");
    run.undo.push(() => card.classList.remove("motion-host"));
  }
  card.insertBefore(el, card.lastElementChild);
  run.undo.push(() => el.remove());
  carry(run, el, { translate: `0px ${asPx(-c0)}` }, { translate: `0px ${asPx(-c1)}` });
}

// Cuts a part from the height it shows to the one it will have. What it needs to know is read
// now, the returned function starts the cut. "inside": the style is that of a child which frames it.
function cutPart(run, node, style, held, way, c0, c1, painted, inside) {
  const css = lookOf(style);
  const shadow = painted && !inside && css.boxShadow !== "none" && css.backgroundImage === "none";
  const dialog = shadow && node.classList.contains("modal") && node.parentElement.classList.contains("overlay");
  const plated = dialog || (shadow && css.overflowX === "visible");
  const place = dialog
    ? { left: asPx(node.offsetLeft), top: asPx(node.offsetTop), width: asPx(node.offsetWidth), height: asPx(node.offsetHeight) }
    : { inset: `-${css.borderTopWidth} -${css.borderRightWidth} -${css.borderBottomWidth} -${css.borderLeftWidth}` };
  const radius = painted ? parseFloat(css.borderBottomLeftRadius) || 0 : 0;
  const side = radius ? "0px" : ROOM;
  const round = radius ? ` round ${css.borderRadius}` : "";
  return () => {
    if (plated) {
      run.cuts.set(node, plates(run, node, css, held, way, c0, c1, place, dialog));
      if (!dialog) return;
    }
    carry(run, node, ...[c0, c1].map((c) => ({ clipPath: `inset(${side} ${side} ${asPx(c)} ${side}${round})` })));
    run.cuts.set(node, () => insetOf(node)[2]);
    if (painted && !dialog) bottomLine(run, node, css, c0, c1, inside);
  };
}

// Moves a part by the way d. Only a part that has a translate of its own adds to it: an adding
// animation runs on the main thread, which then styles and lays out every frame.
function movePart(run, node, style, d) {
  const own = !/^(none|0px( 0px)?)$/.test(style.translate);
  return () => carry(run, node, { translate: `${asPx(d[0])} ${asPx(d[1])}` }, { translate: `${asPx(d[2])} ${asPx(d[3])}` },
    own ? { composite: "add" } : {});
}

// The arrows that this change has just set turning: they start with the run and rest with it.
function arrowsOf(list, { length }) {
  const inner = list.map(({ el }) => lineOf(el)[0]).filter((el) => el.getAnimations);
  const fresh = [...new Set(inner)].flatMap((el) => el.getAnimations({ subtree: true }))
    .filter((anim) => anim.transitionProperty === "transform" && !anim.currentTime && anim.effect.getTiming().duration <= length);
  for (const anim of fresh) {
    const [from, to] = anim.effect.getKeyframes();
    const { duration, easing } = anim.effect.getTiming();
    anim.effect.setKeyframes([{ transform: from.transform, easing }, { transform: to.transform, offset: duration / (length + REST) },
      { transform: to.transform }]);
    anim.effect.updateTiming({ duration: length + REST, easing: "linear" });
    anim.pause();
  }
  return fresh;
}

// Where a part stands at the start and at the end of the run, seen from where it is laid out.
// A part without a box of its own at one end goes along with what holds it, and what folds
// stands below what comes before it.
function wayOf(a, b, held, beside, base) {
  const from = noBox(a) ? beside || base : { x0: a.x - held.x, y0: a.y - held.y };
  const to = noBox(b) ? beside || base : { x1: b.x - held.x, y1: b.y - held.y };
  return { x0: from.x0, y0: from.y0, x1: to.x1, y1: to.y1 };
}

function prepare() {
  const { start, cuts, items } = batched;
  batched = null;
  const list = [...items.values()];
  if (!list.length) return;
  const newest = list[list.length - 1];
  const parts = partsOf(list);
  const end = rects(parts);
  const scrolled = [];
  for (const { el } of list) {
    for (let e = el; e; e = e.parentElement) scrolled.push([e, e.scrollTop, e.scrollLeft]);
  }
  const run = { items, cuts: new Map(), anims: [], arrows: [], undo: [], watches: [] };
  for (const item of list) {
    const shown = (start.get(item.el)?.height || 0) - (cuts.get(item.el) || 0);
    item.closing = holdLarger(item, shown, end.get(item.el) || item.el.getBoundingClientRect(), run.undo);
  }
  const framed = holdGiving(items, start, cuts, end, run.undo);
  for (const [e, top, left] of scrolled) {
    if (e.scrollTop !== top) e.scrollTop = top;
    if (e.scrollLeft !== left) e.scrollLeft = left;
  }
  const held = rects(parts);
  const css = getComputedStyle(newest.el);
  run.timing = {
    length: durationMs(css.getPropertyValue("--motion-panel")),
    easing: css.getPropertyValue(newest.closing ? "--ease-in" : "--ease-out").trim() || "ease",
  };
  const holders = new Set(list.flatMap((item) => lineOf(item.el).slice(0, -1)));
  const still = { x0: 0, y0: 0, x1: 0, y1: 0 };
  const shift = new Map(); // part -> its whole way
  const carried = new Map(); // part -> what its children get of that way from it
  const view = globalThis.innerHeight || Infinity;
  const starts = []; // the writes, all after the last read
  for (const node of parts) {
    const base = carried.get(node.parentElement) || still;
    carried.set(node, base);
    const h = held.get(node);
    if (noBox(h)) continue;
    const item = items.get(node);
    const a = start.get(node);
    const b = end.get(node);
    const beside = item && !item.box && shift.get(node.previousElementSibling);
    const way = wayOf(a, b, h, beside, base);
    shift.set(node, way);
    if (![h.y, h.y + way.y0, h.y + way.y1].some((y) => y < view && y + h.height > 0)) continue;
    const style = getComputedStyle(node);
    const painted = paints(style);
    // A wrapper that shows nothing stays where it is and its children move.
    const moved = !holders.has(node) || painted;
    if (moved) {
      carried.set(node, way);
      const d = [way.x0 - base.x0, way.y0 - base.y0, way.x1 - base.x1, way.y1 - base.y1];
      if (d.some((v) => Math.abs(v) >= 0.5)) {
        starts.push(movePart(run, node, style, d));
      }
    }
    const frame = framed.get(node);
    if (!item && !painted && !frame) continue;
    const c0 = noBox(a) ? (item ? h.height : 0) : h.height - a.height + (cuts.get(node) || 0);
    const c1 = noBox(b) ? h.height : h.height - b.height;
    if (Math.max(c0, c1) < 0.5) continue;
    if (frame && frame !== node) starts.push(cutPart(run, node, getComputedStyle(frame), h, way, c0, c1, true, true));
    else starts.push(cutPart(run, node, style, h, way, c0, c1, painted));
  }
  const sizes = new Map(list.map(({ el }) => [el, el.scrollHeight]));
  run.arrows = arrowsOf(list, run.timing);
  starts.forEach((start) => start());
  folding = run;
  if (!run.anims.length) { arrive(); return; }
  run.anims[0].onfinish = () => { if (folding === run) arrive(); };
  // Content that arrives while a part opens moves the goal: a new run carries on from here.
  for (const item of list) {
    if (item.closing || typeof MutationObserver !== "function") continue;
    const size = sizes.get(item.el);
    const watch = new MutationObserver(() => {
      if (folding === run && item.el.scrollHeight !== size) queue([item], () => {});
    });
    watch.observe(item.el, { childList: true, subtree: true, characterData: true });
    run.watches.push(watch);
  }
  // The clock starts once the first picture is on screen.
  if (typeof requestAnimationFrame !== "function") return;
  run.anims.forEach((anim) => anim.pause());
  requestAnimationFrame(() => requestAnimationFrame(() => {
    if (folding === run) [...run.anims, ...run.arrows].forEach((anim) => anim.play());
  }));
}

function startFold(items, change) {
  const ends = items.map((item) => new Promise((resolve) => { item.resolve = resolve; }));
  queue(items, change);
  return ends;
}

const takesTime = (el) => motionOn() && durationMs(getComputedStyle(el).getPropertyValue("--motion-panel")) > 0;

// Opens or closes an element. The class "hidden" stays the truth: it is set at once, and a
// closing element is only kept painted, out of reach, until it has rolled up. "gives" names the
// parts that get smaller for it and larger again: their lower edge moves along.
export function unroll(el, open, gives = []) {
  return unrollAll([{ el, open, gives }])[0];
}

// The same for several elements that open or close with one press. All of them are measured before
// the first one changes: one that closes higher up would move the others. One promise for each.
export function unrollAll(list) {
  const items = [];
  const ends = list.map(({ el, open, gives = [] }) => {
    const display = getComputedStyle(el).display;
    const seen = display !== "none";
    // Inside something hidden there is nothing to see, and it must not surface half way later.
    if (!takesTime(el) || el.parentElement?.closest?.(".hidden") || (!open && !seen)) {
      forget(el);
      el.classList.toggle("hidden", !open);
      return DONE;
    }
    return items.push({ el, open, gives, display: seen ? display : "" }) - 1;
  });
  const runs = items.length ? startFold(items, () => {
    for (const { el, open } of items) el.classList.toggle("hidden", !open);
  }) : [];
  return ends.map((end) => (end === DONE ? DONE : runs[end]));
}

// For a change that makes a box taller or shorter (a collapsed group, "show more"): it unrolls
// from where it stands to where the change leaves it. While it shrinks the box carries
// "unrolling", so the stylesheet can keep the leaving content painted.
export function unrollBox(el, change) {
  if (!takesTime(el)) {
    forget(el);
    change();
    return DONE;
  }
  return startFold([{ el, box: true }], change)[0];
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

// Sends every row that moved from its old place to its new one. The row "carried" was held by the
// pointer: it sets off from "from", above the others, or without that lands at once.
function glideRows(container, before, carried, from) {
  if (typing || !motionOn()) return;
  const css = getComputedStyle(container);
  const duration = durationMs(css.getPropertyValue("--motion-panel"));
  if (!duration) return;
  // A row still on its way is measured where it will end up.
  for (const el of container.querySelectorAll("[data-flip]")) flights.get(el)?.cancel();
  const moved = [];
  for (const [key, now] of rowsInView(container)) {
    const was = key === carried ? from : before.get(key);
    if (!was) continue;
    const x = was.x - now.x;
    const y = was.y - now.y;
    if (Math.abs(x) >= 1 || Math.abs(y) >= 1) moved.push({ el: now.el, x, y, lift: key === carried });
  }
  if (moved.length > FLIP_MAX) return;
  const easing = css.getPropertyValue("--ease-move").trim() || "ease";
  for (const { el, x, y, lift } of moved) {
    if (lift) el.animate([{ zIndex: 5 }, { zIndex: 5 }], { duration });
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
export function flipRows(container, change, carried, from) {
  if (!container || typing || !motionOn()) return change();
  const before = rowsInView(container);
  const result = change();
  if (typeof result?.then !== "function") {
    glideRows(container, before, carried, from);
    return result;
  }
  return result.then((value) => {
    glideRows(container, before, carried, from);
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

  // Contrast mode can be switched on while the strip is shown.
  const contrast = globalThis.matchMedia?.("(forced-colors: active)");
  const onContrast = () => place();
  contrast?.addEventListener?.("change", onContrast);
  memory.release = () => {
    mo?.disconnect();
    ro?.disconnect();
    contrast?.removeEventListener?.("change", onContrast);
  };
  place();
  mo?.observe(container, {
    childList: true, subtree: true, characterData: true,
    attributes: true, attributeFilter: ["class", "style"],
  });
  return place;
}

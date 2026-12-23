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

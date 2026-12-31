// The picture of a dragged tile: built once, then kept at the pointer. A page draws one frame or
// more after the system cursor, so a picture set to the last known point trails a fast pointer. It is
// therefore set a little ahead on the way the pointer is going, and falls back onto it at rest.

const LEAD_MS = 16; // how far ahead: one frame at 60 Hz, less than the real delay, so never in front
const WINDOW_MS = 48; // the stretch of the way the speed is taken from
const RECENT_MS = 16; // its newest part: a pointer slowing down counts with its lower speed
const SLOW = 0.15; // px per ms: below it no lead, so a careful aim stays exact
const FAST = 0.5; // from here on the full lead
const MAX_LEAD = 40; // px
const REST_MS = 24; // no move for this long: the pointer stands still

// Speed along one axis between the last sample and the oldest one at most "span" ms before it, or
// the one just before it when none is that new (a pointer reporting once a frame).
function speed(samples, axis, span) {
  const last = samples[samples.length - 1];
  const first = samples[Math.min(samples.findIndex((s) => last.t - s.t <= span), samples.length - 2)];
  return last.t > first.t ? (last[axis] - first[axis]) / (last.t - first.t) : 0;
}

// How far to set the picture ahead of the last sample. Samples are { x, y, t }, oldest first.
export function leadOf(samples) {
  if (samples.length < 2) return { x: 0, y: 0 };
  const along = (axis) => {
    const whole = speed(samples, axis, WINDOW_MS);
    const recent = speed(samples, axis, RECENT_MS);
    if (whole * recent <= 0) return 0; // turned round or stopped
    return Math.abs(recent) < Math.abs(whole) ? recent : whole;
  };
  const vx = along("x");
  const vy = along("y");
  const v = Math.hypot(vx, vy);
  if (v <= SLOW) return { x: 0, y: 0 };
  const share = Math.min(1, (v - SLOW) / (FAST - SLOW));
  const ms = Math.min(LEAD_MS * share, MAX_LEAD / v);
  return { x: vx * ms, y: vy * ms };
}

// Puts a copy of "el" under the pointer, held at the point that was pressed.
export function followPointer(el, startX, startY) {
  const r = el.getBoundingClientRect();
  // Kept within the tile: one still gliding may have left the point that was pressed.
  const offX = Math.min(Math.max(startX - r.left, 0), r.width);
  const offY = Math.min(Math.max(startY - r.top, 0), r.height);
  const ghost = el.cloneNode(true);
  ghost.classList.add("drag-ghost");
  ghost.classList.remove("dragging");
  ghost.style.width = `${r.width}px`;
  ghost.style.height = `${r.height}px`;
  // A cloned <video> would autoplay and decode while following the pointer.
  ghost.querySelectorAll("video").forEach((v) => {
    v.removeAttribute("autoplay");
    v.removeAttribute("src");
  });
  document.body.appendChild(ghost);

  const samples = [];
  let lead = { x: 0, y: 0 };
  let at = { x: r.left, y: r.top };
  let raf = 0;
  const place = () => {
    const last = samples[samples.length - 1];
    at = { x: last.x - offX + lead.x, y: last.y - offY + lead.y };
    ghost.style.transform = `translate(${at.x}px, ${at.y}px)`;
  };
  // Without a further move the picture settles on the pointer within a few frames.
  const settle = () => {
    raf = 0;
    if (!lead.x && !lead.y) return;
    if (performance.now() - samples[samples.length - 1].t >= REST_MS) {
      const near = Math.hypot(lead.x, lead.y) < 1;
      lead = near ? { x: 0, y: 0 } : { x: lead.x / 2, y: lead.y / 2 };
      place();
      if (near) return;
    }
    raf = requestAnimationFrame(settle);
  };
  return {
    el: ghost,
    // Where the picture is shown now.
    get at() { return at; },
    move(e) {
      const steps = e.getCoalescedEvents?.() || [];
      for (const s of steps.length ? steps : [e]) samples.push({ x: s.clientX, y: s.clientY, t: s.timeStamp });
      const newest = samples[samples.length - 1].t;
      while (newest - samples[0].t > WINDOW_MS) samples.shift();
      lead = leadOf(samples);
      place();
      if (!raf && (lead.x || lead.y)) raf = requestAnimationFrame(settle);
    },
    remove() {
      cancelAnimationFrame(raf);
      raf = 0;
      ghost.remove();
    },
  };
}

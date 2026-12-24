// The folder that shows while a file is dragged over the window: it opens as the file comes closer
// and shuts behind it when it is let go.
import { durationMs, motionOn } from "./motion.js";

const NEAR = 40;
const FAR = 260;

let shownFolder = null;
let leaveTimer = 0;

// 0 shut, 1 wide open, by how far the file is from the middle of the folder.
export function openness(distance) {
  return Math.max(0, Math.min(1, 1 - (distance - NEAR) / (FAR - NEAR)));
}

function buildFolder() {
  const el = document.createElement("div");
  el.className = "drop-folder";
  el.setAttribute("aria-hidden", "true");
  for (const part of ["back", "paper", "front"]) {
    const piece = document.createElement("i");
    piece.className = `drop-folder-${part}`;
    el.append(piece);
  }
  document.body.append(el);
  return el;
}

const windowMiddle = () => ({ x: globalThis.innerWidth / 2, y: globalThis.innerHeight / 2 });

function removeFolder() {
  clearTimeout(leaveTimer);
  shownFolder?.remove();
  shownFolder = null;
}

function leaveAfter(ms) {
  clearTimeout(leaveTimer);
  leaveTimer = setTimeout(removeFolder, ms);
}

// The file is over the window, at this place of the page.
export function folderFollows(x, y) {
  if (!motionOn()) { removeFolder(); return; }
  if (shownFolder?.classList.contains("shut")) removeFolder();
  clearTimeout(leaveTimer);
  shownFolder ||= buildFolder();
  shownFolder.classList.remove("going");
  const m = windowMiddle();
  shownFolder.style.setProperty("--open", openness(Math.hypot(x - m.x, y - m.y)).toFixed(3));
}

// The file left the window again.
export function folderLeaves() {
  if (!shownFolder || shownFolder.classList.contains("shut")) return;
  shownFolder.style.setProperty("--open", "0");
  shownFolder.classList.add("going");
  leaveAfter(durationMs(getComputedStyle(shownFolder).getPropertyValue("--motion-fast")));
}

// The file was let go at this place: it dives in, the folder shuts and is gone.
export function folderTakes(x, y) {
  if (!shownFolder || !motionOn()) { removeFolder(); return; }
  const css = getComputedStyle(shownFolder);
  const dive = durationMs(css.getPropertyValue("--motion-panel"));
  const fast = durationMs(css.getPropertyValue("--motion-fast"));
  const m = windowMiddle();
  shownFolder.style.setProperty("--open", "1");
  shownFolder.querySelector(".drop-folder-paper").animate(
    [
      { translate: `${x - m.x}px ${y - m.y}px`, opacity: 0.4 },
      { translate: "0px -40px", opacity: 1, offset: 0.6 },
      { translate: "0px 0px", opacity: 1 },
    ],
    { duration: dive, easing: css.getPropertyValue("--ease-move").trim() || "ease", fill: "forwards" },
  );
  shownFolder.classList.add("shut");
  const box = shownFolder;
  setTimeout(() => {
    box.style.setProperty("--open", "0");
    box.classList.add("going");
  }, dive);
  leaveAfter(dive + 2 * fast);
}

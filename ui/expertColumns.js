// The expert cards sit in real columns. They are dealt on every render and again when the number
// of columns changes, never when a card opens or closes: CSS columns rebalance on every change of
// height, which moved the card under the pointer.

const MIN_WIDTH = 340;
const GAP = 14; // the stylesheet's space between columns and between cards

const columnCount = (width) => Math.max(1, Math.floor((width + GAP) / (MIN_WIDTH + GAP)));

// The column of each card: the cards keep their order, down the first column and then the next,
// and the tallest column is as short as that allows.
function splitColumns(heights, count) {
  const split = (limit) => {
    let column = 0;
    let used = 0;
    return heights.map((h) => {
      if (used && used + h > limit) { column++; used = 0; }
      used += h;
      return column;
    });
  };
  let low = Math.max(...heights);
  let high = heights.reduce((sum, h) => sum + h, 0);
  while (low < high) {
    const mid = Math.floor((low + high) / 2);
    if (split(mid).at(-1) < count) high = mid;
    else low = mid + 1;
  }
  return split(low);
}

// A card folding near the end of the list would shorten it past the scroll position and pull the
// clicked heading down. So the stack keeps the height the current position needs, and gives it
// back as the list is scrolled up.
export function holdScroll(stack) {
  const box = stack.parentElement;
  const rest = box.scrollHeight - stack.offsetHeight;
  stack.style.minHeight = `${Math.max(0, box.scrollTop + box.clientHeight - rest)}px`;
}

// Deals the cards of the stack into columns; the card of foreign hits stays below them at full width.
export function dealColumns(stack) {
  const count = columnCount(stack.clientWidth);
  stack.dataset.columns = String(count);
  stack.style.minHeight = "";
  const cards = [...stack.querySelectorAll(".expert-group:not(.expert-foreign-group)")];
  if (!cards.length) return;
  const old = stack.querySelector(".expert-columns");
  const row = document.createElement("div");
  row.className = "expert-columns";
  const columns = Array.from({ length: count }, () => {
    const column = document.createElement("div");
    column.className = "expert-column";
    row.appendChild(column);
    return column;
  });
  stack.prepend(row);
  columns[0].append(...cards); // measured at the width they will have
  old?.remove();
  const heights = cards.map((card) => card.offsetHeight + GAP);
  splitColumns(heights, count).forEach((column, i) => { if (column) columns[column].appendChild(cards[i]); });
}

// Deals again once the box has room for another number of columns. The cards are only moved, so
// what they hold stays; focus and scroll position are put back.
export function watchColumns(box) {
  box.addEventListener("scroll", () => {
    const stack = box.querySelector(".expert-masonry");
    if (stack?.style.minHeight) holdScroll(stack);
  }, { passive: true });
  if (typeof ResizeObserver !== "function") return;
  const redeal = () => {
    const stack = box.querySelector(".expert-masonry");
    // A hidden page has no width: nothing to decide until it shows again.
    if (!stack?.clientWidth || String(columnCount(stack.clientWidth)) === stack.dataset.columns) return;
    const focused = document.activeElement;
    const scroll = box.scrollTop;
    dealColumns(stack);
    if (focused && stack.contains(focused)) focused.focus({ preventScroll: true });
    box.scrollTop = scroll;
  };
  // A frame later: moving cards inside the observer's own callback would resize the box again.
  new ResizeObserver(() => requestAnimationFrame(redeal)).observe(box);
}

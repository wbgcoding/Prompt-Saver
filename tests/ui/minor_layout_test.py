"""Small layout and count guards on the main window, one probe each.

Boots the real index.html against tests/ui/tauri_stub.js in headless Chromium and checks:
  * global search: pin and delete buttons of the recent rows are lit and at least 32 px,
  * library tab counts: an archived prompt hidden by the archive toggle counts neither
    in the shown number nor in the total ("12", never "12 of 13"),
  * copy history at the 680 px minimum window: the tag chip row is one line that
    scrolls sideways with no visible scrollbar,
  * expert menu tab strip at 680 px (German): sideways scroll without a scrollbar, a soft
    fade on the edge that has more content, the active tab scrolled into view when the
    menu opens and when a tab is chosen,
  * expert menu search field at 680 px (German): the whole placeholder is visible,
  * contrast theme: colour swatches and status dots that are content keep their colours,
  * largest Windows text: the speech model dialog never scrolls sideways, theme editor values fit
    their fields, the capture overlay's colour strip and size label cover nothing,
  * the remove button of a tag chip takes a 24 px press and names its tag; theme fields are named,
  * keyboard shortcuts at 680x460: both lists stay readable and the dialog scrolls to them,
  * large Windows text (1.5) at 680x460: the settings dialog stays in the window and the
    backup overview cards do not clip their values,
  * Windows text 100/150/225 %: the main grid keeps tile titles inside their tiles and the header
    title uncut; the launcher (560x420 grown by the factor) shows its search field, four whole
    rows and the key hints; the tray menu (sized like the backend sizes it) neither scrolls nor
    cuts a row,
  * settings System section at 680 px: one line, every item centred on it,
  * expert menu cards: two grid tracks at 880 px, one at 680 px, groups drawn as cards,
  * grid tile names at 880x600 and 680x460: every name of the demo tiles shares one font
    size and "Prompt 10" sits on one line (the one-line size is used when it is at least
    80 % of the wrapping size),
  * the same rule inside the open grid folder (shared size, "Prompt N" on one line).
  * floating button: caption, copied message and missing-file warning are painted over the
    picture and the name; the folder window paints its name over the preview.
  * floating button: the lettering keeps its size while the right-click menu is open and
    follows the button again when its edge is dragged,
  * floating button in high contrast: the chosen size and the merge mark take system colours,

Run:  python tests/ui/minor_layout_test.py
Exit: 0 = clean, 1 = problems found. Skips cleanly when no Chromium is installed.
"""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
HERE = Path(__file__).parent
sys.path.insert(0, str(REPO / "tests"))
from browser_path import feed_clock, find_browser, headless_args  # noqa: E402
# Cases are independent (own page, own profile): three browsers at a time, below normal
# priority and hidden, results printed in the declared order.
MAX_JOBS = 3
BROWSER_FLAGS = (0x00004000 | 0x08000000) if os.name == "nt" else 0

# The app's own minimum window width: the narrowest the user can make it.
MIN_W = json.loads((REPO / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))["app"]["windows"][0]["minWidth"]

# The page runs inside an iframe of the exact size (headless Chrome will not make its own
# window narrower than ~500 px) and the wrapper republishes the result.
WRAPPER = """<!doctype html><meta charset="utf-8">
<style>html,body{margin:0}iframe{border:0;display:block}</style>
<iframe id="f" src="%s" style="width:%dpx;height:%dpx"></iframe><pre id="SMOKE"></pre>
<script>
setInterval(() => {
  try {
    const p = f.contentDocument.getElementById('SMOKE');
    const own = document.getElementById('SMOKE');
    if (p && !own.textContent) own.textContent = p.textContent;
  } catch (e) {}
}, 200);
</script>"""

COMMON = """
  const errs = [];
  const info = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn, tries) => {
    for (let i = 0; i < (tries || 80) && !fn(); i++) await sleep(50);
    return fn();
  };
  const $ = (id) => document.getElementById(id);
  const finish = () => {
    errs.push(...(window.__SMOKE_ERRORS__ || []));
    const pre = document.createElement('pre');
    pre.id = 'SMOKE';
    pre.textContent = JSON.stringify({ errs, info });
    document.body.appendChild(pre);
  };
  // Headless Chrome stops producing frames in a small quiet frame, and the app reveals
  // its window from a nested requestAnimationFrame: keep frames coming.
  setInterval(() => {
    document.documentElement.style.setProperty('--smoke-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  // The buttons are static markup and only work once the app has bound them, which takes
  // longer on a cold first start; the grid is drawn after that.
  const booted = () => until(() => document.querySelector('#grid .tile'));
  const openLibrary = async () => {
    await booted();
    await sleep(500);
    $('library-btn').click();
    await sleep(400);
  };
  const openExpert = async () => {
    await booted();
    $('gear').click();
    await sleep(250);
    $('expert-open').click();
    await sleep(350);
  };
  const lastTab = () => { const t = document.querySelectorAll('#expert-tabs-bar .expert-tab'); return t[t.length - 1]; };
  const inView = (el, box) => {
    const r = el.getBoundingClientRect(), b = box.getBoundingClientRect();
    return r.left >= b.left - 1 && r.right <= b.right + 1;
  };
"""

# Library tab counts: archived prompts hidden by the toggle are in neither number.
COUNTS = """
<script>
(async () => {""" + COMMON + """
  try {
    await openLibrary();
    const tab = () => $('library-tab-prompts-count').textContent.trim();
    const head = () => $('library-count').textContent.trim();
    const total = document.querySelectorAll('#library-list .lib-item').length;
    if (!(total > 3)) errs.push('counts: the fixture shows only ' + total + ' prompts');
    if (tab() !== '(' + total + ')') errs.push('counts: unfiltered tab count is ' + tab() + ', expected (' + total + ')');
    const row = document.querySelector('#library-list .lib-item');
    row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: 40, clientY: 40 }));
    await sleep(200);
    const act = document.querySelector('#ctx [data-act="archive"]');
    if (!act) { errs.push('counts: the archive action is missing'); }
    else {
      act.click();
      await sleep(300);
      const left = total - 1;
      if (tab() !== '(' + left + ')') errs.push('counts: with one prompt archived the tab count is ' + tab() + ', expected (' + left + ')');
      if (head() !== String(left)) errs.push('counts: with one prompt archived the header count is "' + head() + '", expected ' + left);
      // A filter: shown of total, where the total leaves the hidden archived prompt out.
      const fav = $('library-fav');
      fav.click();
      await sleep(300);
      const m = /^(\\d+)\\D+(\\d+)$/.exec(head());
      if (!m) errs.push('counts: the filtered header count is "' + head() + '", expected "<shown> of <total>"');
      else if (Number(m[2]) !== left) errs.push('counts: the filtered total is ' + m[2] + ', expected ' + left + ' (archived prompt hidden)');
      fav.click();
      await sleep(300);
      // Showing the archive puts the prompt back into both numbers.
      $('library-archive').click();
      await sleep(300);
      if (tab() !== '(' + total + ')') errs.push('counts: with the archive shown the tab count is ' + tab() + ', expected (' + total + ')');
      $('library-archive').click();
      await sleep(300);
      if (tab() !== '(' + left + ')') errs.push('counts: with the archive hidden again the tab count is ' + tab() + ', expected (' + left + ')');
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Expert menu tab strip: scroll without a bar, fade on the open edge, active tab in view.
EXPERT_STRIP = """
<script>
(async () => {""" + COMMON + """
  try {
    if (innerWidth !== %d) errs.push('expert-strip: the page is ' + innerWidth + 'px wide, expected %d');
    await until(() => $('gear'));
    await sleep(500);
    await openExpert();
    const strip = () => document.querySelector('#expert-tabs-bar .expert-tabs');
    let s = strip();
    if (!s) { errs.push('expert-strip: no tab strip'); }
    else {
      info.push('expert-strip scrollW=' + s.scrollWidth + ' clientW=' + s.clientWidth);
      if (!(s.scrollWidth > s.clientWidth + 2)) errs.push('expert-strip: the tabs fit at ' + innerWidth + 'px, so the strip cannot be checked');
      const mask = (el) => { const c = getComputedStyle(el); return c.maskImage && c.maskImage !== 'none' ? c.maskImage : (c.webkitMaskImage && c.webkitMaskImage !== 'none' ? c.webkitMaskImage : 'none'); };
      if (getComputedStyle(s).scrollbarWidth !== 'none') errs.push('expert-strip: a scrollbar shows (scrollbar-width ' + getComputedStyle(s).scrollbarWidth + ')');
      const first = mask(s);
      if (first === 'none') errs.push('expert-strip: no fade mask on the strip at the start');
      s.scrollLeft = s.scrollWidth;
      s.dispatchEvent(new Event('scroll'));
      for (let i = 0; i < 60 && mask(s) === first; i++) await sleep(50);
      const end = mask(s);
      if (end === 'none') errs.push('expert-strip: no fade mask on the strip at the end');
      if (end === first) errs.push('expert-strip: the fade mask does not change with the scroll position');
      // Choosing a tab at the far end brings it fully into view.
      s.scrollLeft = 0;
      s.dispatchEvent(new Event('scroll'));
      await sleep(100);
      const lt = lastTab();
      lt.click();
      await sleep(300);
      s = strip();
      const act = s.querySelector('.expert-tab.active');
      if (!act || act.textContent !== lt.textContent) errs.push('expert-strip: the chosen tab is not active');
      else if (!inView(act, s)) errs.push('expert-strip: the chosen last tab is not scrolled into view');
      // Closing and reopening the menu keeps the tab, and it is in view straight away.
      $('expert-back').click();
      await sleep(250);
      $('expert-open').click();
      await sleep(350);
      s = strip();
      const act2 = s.querySelector('.expert-tab.active');
      if (!act2) errs.push('expert-strip: no active tab after reopening');
      else if (!inView(act2, s)) errs.push('expert-strip: the active tab is not in view after the menu opens');
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
""" % (MIN_W, MIN_W)

# Expert menu search: the German placeholder fits in full.
EXPERT_SEARCH = """
<script>
(async () => {""" + COMMON + """
  try {
    if (innerWidth !== %d) errs.push('expert-search: the page is ' + innerWidth + 'px wide, expected %d');
    await until(() => $('gear'));
    await sleep(500);
    await openExpert();
    const inp = $('expert-search');
    const ph = inp.getAttribute('placeholder') || '';
    const cs = getComputedStyle(inp);
    const c = document.createElement('canvas').getContext('2d');
    c.font = cs.fontWeight + ' ' + cs.fontSize + ' ' + cs.fontFamily;
    const need = c.measureText(ph).width;
    const room = inp.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
    info.push('expert-search placeholder="' + ph + '" need=' + Math.round(need) + ' room=' + Math.round(room) + ' w=' + Math.round(inp.getBoundingClientRect().width));
    if (ph.length < 5) errs.push('expert-search: no placeholder');
    if (need > room + 0.5) errs.push('expert-search: the placeholder needs ' + Math.round(need) + 'px, the field has ' + Math.round(room) + 'px');
    const wrap = inp.closest('.clear-wrap') || inp;
    const row = wrap.parentElement;
    const rr = row.getBoundingClientRect();
    const others = [...row.children].filter((e) => e !== wrap && e.getClientRects().length);
    const used = others.reduce((a, e) => a + e.getBoundingClientRect().width, 0) + (others.length) * 8;
    info.push('expert-search row=' + Math.round(rr.width) + ' others=' + Math.round(used) + ' wrap=' + Math.round(wrap.getBoundingClientRect().width));
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
""" % (MIN_W, MIN_W)

# Settings System section: one line, every item centred on it.
ABOUT = """
<script>
(async () => {""" + COMMON + """
  try {
    if (innerWidth !== %d) errs.push('about: the page is ' + innerWidth + 'px wide, expected %d');
    await booted();
    await sleep(500);
    $('gear').click();
    await sleep(400);
    const lines = [...document.querySelectorAll('#updates-field > .update-line')];
    if (lines.length !== 1) { errs.push('about: expected 1 System line, found ' + lines.length); }
    else {
      // Vertical alignment: the line may wrap at the narrowest width (the auto switch
      // drops to a row of its own); every item is centred on its row.
      const kids = [...lines[0].querySelectorAll('#update-btn, #update-version, .update-auto > label')].filter((k) => k && k.getClientRects().length);
      const rows = [];
      for (const kid of kids) {
        const kr = kid.getBoundingClientRect();
        const row = rows.find((r) => kr.top < r.bottom - 1 && kr.bottom > r.top + 1);
        if (row) { row.kids.push(kid); row.top = Math.min(row.top, kr.top); row.bottom = Math.max(row.bottom, kr.bottom); }
        else rows.push({ kids: [kid], top: kr.top, bottom: kr.bottom });
      }
      if (rows.length > 2) errs.push('about: the version row wraps into ' + rows.length + ' rows');
      if (!rows.length || rows[0].kids.length < 2) errs.push('about: the version row holds only ' + (rows[0] ? rows[0].kids.length : 0) + ' items');
      for (const row of rows) {
        for (const kid of row.kids) {
          const kr = kid.getBoundingClientRect();
          const off = Math.abs((kr.top + kr.bottom) / 2 - (row.top + row.bottom) / 2);
          if (off > 1) errs.push('about: ' + (kid.id || kid.className) + ' is ' + Math.round(off) + 'px off its row centre');
        }
      }
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
""" % (MIN_W, MIN_W)

# Tag manager at the minimum width: every tag name keeps readable room beside its buttons,
# its action buttons stay on the same line, and no row grows a second line.
TAG_MANAGER = """
<script>
(async () => {""" + COMMON + """
  try {
    await openLibrary();
    const manage = [...document.querySelectorAll('.tag-action')].pop();
    if (!manage) { errs.push('tags: the manage action is missing'); }
    else {
      manage.click();
      await sleep(400);
      const names = [...document.querySelectorAll('#tag-modal .tag-manage-name')];
      if (!names.length) errs.push('tags: the tag manager lists no tags');
      for (const el of names) {
        const w = el.getBoundingClientRect().width;
        // A short name may be narrow; a cut one must still show a readable part.
        if (el.scrollWidth > el.clientWidth + 1 && w < 60) errs.push('tags: "' + el.textContent + '" gets only ' + Math.round(w) + 'px');
        const row = el.closest('.tag-manage-row');
        const acts = row && row.querySelectorAll('.tag-manage-act');
        if (!acts || acts.length !== 3) { errs.push('tags: "' + el.textContent + '" has ' + (acts ? acts.length : 0) + ' action buttons, not 3'); continue; }
        const nr = el.getBoundingClientRect();
        for (const b of acts) {
          const br = b.getBoundingClientRect();
          if (br.width < 1 || getComputedStyle(b).opacity === '0') errs.push('tags: an action of "' + el.textContent + '" is hidden');
          if (br.top > nr.bottom || br.bottom < nr.top) errs.push('tags: an action of "' + el.textContent + '" wrapped off the name line');
        }
        if (row.getBoundingClientRect().height > 80) errs.push('tags: the row of "' + el.textContent + '" is ' + Math.round(row.getBoundingClientRect().height) + 'px tall');
      }
      info.push('tags widths=' + names.map((el) => Math.round(el.getBoundingClientRect().width)).join(','));
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Expert menu cards: the cards sit in columns (two at the default window, one at the
# 680 px minimum), each group renders as a card, and no column holds a gap taller than the
# 14 px card spacing. Closing or opening a group moves no card to another column and leaves
# the clicked heading where it is, and neither does a redraw by a switch; another column count
# keeps the reading order and the focus.
EXPERT_CARDS = """
<script>
(async () => {""" + COMMON + """
  try {
    await until(() => $('gear'));
    await sleep(500);
    await openExpert();
    const flags = $('expert-flags');
    const stack = flags.querySelector('.expert-masonry');
    if (!stack) errs.push('cards: no .expert-masonry wrapper');
    const groups = [...flags.querySelectorAll('.expert-masonry .expert-column > .expert-group')];
    const tracks = new Set(groups.map((x) => Math.round(x.getBoundingClientRect().left))).size;
    if (tracks !== __TRACKS__) errs.push('cards: ' + tracks + ' columns at ' + innerWidth + 'px, expected __TRACKS__');
    const g = groups[0];
    if (!g) { errs.push('cards: no expert group rendered'); }
    else {
      const cs = getComputedStyle(g);
      if (cs.borderTopWidth !== '1px') errs.push('cards: the group has no border');
      if (cs.backgroundColor === 'rgba(0, 0, 0, 0)') errs.push('cards: the group has no card background');
      const byLeft = new Map();
      for (const x of groups) {
        const r = x.getBoundingClientRect();
        const k = Math.round(r.left);
        if (!byLeft.has(k)) byLeft.set(k, []);
        byLeft.get(k).push(r);
      }
      for (const [k, list] of byLeft) {
        list.sort((p, q) => p.top - q.top);
        for (let i = 1; i < list.length; i++) {
          const gap = list[i].top - list[i - 1].bottom;
          if (gap > 15) errs.push('cards: ' + Math.round(gap) + 'px gap in the column at ' + k);
        }
      }
      info.push('cards columns=' + tracks);
      const cards = () => [...flags.querySelectorAll('.expert-masonry .expert-column > .expert-group')];
      const titles = () => cards().map((x) => x.querySelector('.expert-group-title').textContent);
      const places = () => cards().map((x) => Math.round(x.getBoundingClientRect().left)).join(',');
      // The last card with another one above it in the same column, so a wrong deal would show.
      const under = groups.filter((x) => x.previousElementSibling);
      const head = (under[under.length - 1] || g).querySelector('.expert-group-title');
      head.scrollIntoView({ block: 'center' });
      await sleep(100);
      for (const step of ['closing', 'opening']) {
        const was = places();
        const y = Math.round(head.getBoundingClientRect().top);
        const state = () => 'list ' + flags.scrollTop + '/' + flags.scrollHeight + '/' + flags.clientHeight + ', dialog ' + flags.closest('.modal').scrollTop;
        const before = state();
        const height = head.parentElement.offsetHeight;
        head.querySelector('button').click();
        await sleep(600);
        if (head.parentElement.offsetHeight === height) errs.push('cards: ' + step + ' a group changed no height');
        if (places() !== was) errs.push('cards: ' + step + ' a group moved a card from ' + was + ' to ' + places());
        const moved = Math.round(head.getBoundingClientRect().top) - y;
        if (moved) errs.push('cards: ' + step + ' a group moved its heading by ' + moved + 'px (' + before + ' -> ' + state() + ')');
      }
      // A switch folds its rows in place, a new search word redraws the list: either way every
      // card that is still there stays in its column.
      const columns = () => new Map(cards().map((x) => [x.dataset.group,
        [...flags.querySelectorAll('.expert-column')].indexOf(x.parentElement)]));
      const switches = () => [...flags.querySelectorAll('.expert-column input[type=checkbox]')];
      const keptColumns = (was, what) => {
        for (const [name, column] of columns()) {
          if (was.has(name) && was.get(name) !== column) errs.push('cards: ' + what + ' moved ' + name + ' from column ' + was.get(name) + ' to ' + column);
        }
      };
      for (let i = 0; i < switches().length; i++) {
        for (const step of ['off', 'back']) {
          const was = columns();
          if (!switches()[i]) break;
          switches()[i].click();
          await sleep(200);
          keptColumns(was, 'switch ' + i + ' ' + step);
        }
      }
      const drawn = columns();
      const firstCard = cards()[0];
      document.getElementById('expert-search').dispatchEvent(new Event('input', { bubbles: true }));
      await sleep(600);
      if (cards()[0] === firstCard) errs.push('cards: the search field did not redraw the list');
      keptColumns(drawn, 'a redraw');
      const order = titles().join('|');
      const button = cards()[cards().length - 1].querySelector('.expert-group-title-btn');
      button.focus({ preventScroll: true });
      flags.style.width = '420px';
      await sleep(300);
      if (new Set(places().split(',')).size !== 1) errs.push('cards: a narrow box keeps several columns');
      if (titles().join('|') !== order) errs.push('cards: another column count changed the reading order');
      if (document.activeElement !== button) errs.push('cards: another column count lost the focus');
      flags.style.width = '';
      await sleep(300);
      if (new Set(places().split(',')).size !== __TRACKS__) errs.push('cards: the columns did not come back');
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Tile names: one shared size, and one line when that costs at most a fifth of the size.
TILE_NAMES = """
<script>
(async () => {""" + COMMON + """
  try {
    await until(() => document.querySelectorAll('#grid .tile[data-id] .tile-name').length > 3);
    await sleep(800);
    const rows = [];
    for (const t of document.querySelectorAll('#grid .tile[data-id]')) {
      const n = t.querySelector('.tile-name');
      if (!n || t.classList.contains('has-image') || !n.classList.contains('fit')) continue;
      const rg = document.createRange();
      rg.selectNodeContents(n);
      const lines = new Set([...rg.getClientRects()].map((q) => Math.round(q.top))).size;
      rows.push({ name: n.textContent.trim(), fs: parseFloat(n.style.fontSize), lines, sw: n.scrollWidth, cw: n.clientWidth });
    }
    info.push('tiles ' + innerWidth + 'x' + innerHeight + ' ' + JSON.stringify(rows));
    if (rows.length < 4) errs.push('tile names: only ' + rows.length + ' auto-fit tiles found');
    const sizes = new Set(rows.map((r) => r.fs));
    if (sizes.size !== 1) errs.push('tile names: the tiles do not share one font size: ' + [...sizes].join(','));
    const p10 = rows.find((r) => r.name === 'Prompt 10');
    if (!p10) errs.push('tile names: no "Prompt 10" tile');
    else if (p10.lines !== 1) errs.push('tile names: "Prompt 10" wraps onto ' + p10.lines + ' lines at ' + innerWidth + 'x' + innerHeight + ' (size ' + p10.fs + 'px)');
    for (const r of rows) if (r.sw > r.cw) errs.push('tile names: "' + r.name + '" overflows its box (' + r.sw + ' > ' + r.cw + ')');
    // A long name would cost far more than a fifth of the size on one line: wrapping stays.
    const { fitTilesShared } = await import('./tiles.js');
    const host = document.createElement('div');
    host.style.cssText = 'position:fixed;left:0;top:0;width:200px;visibility:hidden;';
    document.body.appendChild(host);
    const mk = (text) => {
      const tile = document.createElement('div');
      tile.dataset.fitMode = 'auto';
      const nm = document.createElement('span');
      nm.className = 'tile-name';
      nm.textContent = text;
      tile.appendChild(nm);
      host.appendChild(tile);
      return [tile, nm];
    };
    const [ta, na] = mk('Prompt 2');
    const [tb, nb] = mk('Write a friendly reply to the customer about the delayed order');
    fitTilesShared([ta, tb], 200, 96);
    if (na.classList.contains('fit-one-line') || nb.classList.contains('fit-one-line')) errs.push('tile names: a long name was forced onto one line');
    if (!(parseFloat(na.style.fontSize) > parseFloat(nb.style.fontSize))) errs.push('tile names: the wrapping fallback lost the per-name size');
    host.remove();
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Tile names inside the open grid folder follow the same shared-size rule as the grid.
FOLDER_NAMES = """
<script>
(async () => {""" + COMMON + """
  try {
    await until(() => document.querySelector('#grid .folder-tile'));
    await sleep(800);
    const t = document.querySelector('#grid .folder-tile');
    t.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: 5, clientY: 5 }));
    window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, clientX: 5, clientY: 5 }));
    await sleep(600);
    const rows = [];
    for (const m of document.querySelectorAll('.tile-folder-pop .folder-member-tile')) {
      const n = m.querySelector('.tile-name');
      if (!n || m.classList.contains('has-image') || !n.classList.contains('fit')) continue;
      const rg = document.createRange();
      rg.selectNodeContents(n);
      const lines = new Set([...rg.getClientRects()].map((q) => Math.round(q.top))).size;
      rows.push({ name: n.textContent.trim(), fs: parseFloat(n.style.fontSize), lines, sw: n.scrollWidth, cw: n.clientWidth });
    }
    info.push('folder ' + innerWidth + 'x' + innerHeight + ' ' + JSON.stringify(rows));
    if (rows.length < 4) errs.push('folder names: only ' + rows.length + ' auto-fit members found');
    const sizes = new Set(rows.map((r) => r.fs));
    if (sizes.size !== 1) errs.push('folder names: the members do not share one font size: ' + [...sizes].join(','));
    for (const r of rows) {
      if (r.name.startsWith('Prompt ') && r.lines !== 1) errs.push('folder names: "' + r.name + '" wraps onto ' + r.lines + ' lines at ' + innerWidth + 'x' + innerHeight);
      if (r.sw > r.cw) errs.push('folder names: "' + r.name + '" overflows its box (' + r.sw + ' > ' + r.cw + ')');
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Folding a section holds the reading place with a mark in the settings scroller. Another page must
# neither inherit that room nor the scroll position: the main page would open on blank space.
SETTINGS_PAGES = """
<script>
(async () => {""" + COMMON + """
  try {
    await booted();
    await sleep(500);
    $('gear').click();
    await sleep(300);
    const modal = document.querySelector('#settings > .modal');
    const mainHeight = modal.scrollHeight;
    $('settings-backup-btn').click();
    await sleep(700);
    for (const h of document.querySelectorAll('#settings-backup .backup-list-head:not(.open)')) h.click();
    await sleep(500);
    for (const h of document.querySelectorAll('#backup-panel .backup-list-head:not(.open)')) h.click();
    await sleep(500);
    modal.scrollTop = modal.scrollHeight;
    await sleep(100);
    const heads = [...document.querySelectorAll('#backup-panel .backup-list-head.open')];
    heads.at(-1)?.click();
    await sleep(400);
    if (!modal.querySelector(':scope > .scroll-hold')) errs.push('settings pages: folding set no mark, so this case proves nothing');
    $('expert-back').click();
    await sleep(300);
    info.push('main ' + mainHeight + ' back ' + modal.scrollHeight + ' top ' + modal.scrollTop);
    if (modal.querySelector(':scope > .scroll-hold')) errs.push('settings pages: the mark is still there on the main page');
    if (modal.scrollTop !== 0) errs.push('settings pages: the main page opens scrolled to ' + modal.scrollTop);
    if (modal.scrollHeight > mainHeight + 1) errs.push('settings pages: the main page grew from ' + mainHeight + ' to ' + modal.scrollHeight);
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Large Windows text at the minimum window: the backup overview cards drop to fewer columns
# instead of clipping their values, and the settings dialog stays inside the window.
TEXT_SCALE = """
<script>
(async () => {""" + COMMON + """
  try {
    document.documentElement.style.setProperty('--text-scale', '1.5');
    await booted();
    await sleep(500);
    $('gear').click();
    await sleep(400);
    const m = document.querySelector('#settings .modal').getBoundingClientRect();
    if (m.left < -1 || m.right > innerWidth + 1) errs.push('text-scale: the settings dialog leaves the window (' + Math.round(m.left) + '..' + Math.round(m.right) + ' of ' + innerWidth + ')');
    $('settings-backup-btn').click();
    await sleep(700);
    const cards = [...document.querySelectorAll('#backup-panel .backup-overview-cards .stat-card')];
    if (cards.length < 4) errs.push('text-scale: expected the 4 overview cards, found ' + cards.length);
    for (const c of cards) {
      for (const el of c.children) {
        if (el.scrollWidth > el.clientWidth + 1) errs.push('text-scale: "' + el.textContent.trim() + '" is clipped in its overview card');
      }
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Large Windows text in a window as small as the app lets it get (the minimum grows by 60 % of the
# extra text size): with the examples banner up, the tile rows keep a height a title fits in and no
# tile name is cut at the bottom; whatever does not fit scrolls.
TEXT_SCALE_GRID = """
<script>
(async () => {""" + COMMON + """
  try {
    const ts = __TS__;
    document.documentElement.style.setProperty('--text-scale', String(ts));
    await until(() => document.querySelectorAll('#grid .tile[data-id] .tile-name').length > 3);
    $('examples-banner').classList.remove('hidden');
    // Six rows: more than the window has room for at a large text size.
    $('qg-rows').dispatchEvent(new Event('focus'));
    $('qg-rows').value = '6';
    $('qg-rows').dispatchEvent(new Event('blur'));
    await sleep(1200);
    const wrap = document.querySelector('.grid-wrap');
    const cells = [...document.querySelectorAll('#grid .cell')];
    const minH = Math.min(...cells.map((c) => c.getBoundingClientRect().height));
    info.push('ts ' + ts + ' ' + innerWidth + 'x' + innerHeight + ' cell height ' + Math.round(minH) + ' wrap ' + wrap.scrollHeight + '/' + wrap.clientHeight);
    // A line of tile text is ~1.3 em at the tile font (15px) and the tile has 6px padding.
    // (At 100 % the rows keep sharing the height as before: the control case checks the text only.)
    if (ts > 1 && minH < 15 * 1.3 * 2 + 12) errs.push('text-scale grid: the tile rows are squeezed to ' + Math.round(minH) + 'px at text size ' + ts);
    for (const t of document.querySelectorAll('#grid .tile[data-id]')) {
      const n = t.querySelector('.tile-name');
      if (!n || t.classList.contains('has-image')) continue;
      const rg = document.createRange();
      rg.selectNodeContents(n);
      const box = t.getBoundingClientRect();
      for (const q of rg.getClientRects()) {
        if (q.bottom > box.bottom + 1 || q.top < box.top - 1) errs.push('text-scale grid: "' + n.textContent.trim() + '" leaves its tile (' + Math.round(q.top) + '..' + Math.round(q.bottom) + ' of ' + Math.round(box.top) + '..' + Math.round(box.bottom) + ')');
      }
    }
    const title = document.querySelector('.brand .title');
    if (title && title.scrollHeight > title.clientHeight + 1) errs.push('text-scale grid: the header title is cut at its bottom (' + title.scrollHeight + ' > ' + title.clientHeight + ')');
    const ex = document.getElementById('examples-banner').getBoundingClientRect();
    if (ex.right > innerWidth + 1) errs.push('text-scale grid: the banner leaves the window');
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# The quick launcher in the window the backend gives it at a Windows text size (560x420 logical,
# grown by the factor): the search field, at least four result rows and the key hints all sit
# inside the window, and the result list is what scrolls.
LAUNCHER_FIT = """
<script>
(async () => {""" + COMMON + """
  try {
    const ts = __TS__;
    document.documentElement.style.setProperty('--text-scale', String(ts));
    await until(() => document.querySelectorAll('.launcher-row').length > 3 && document.getElementById('keys').textContent.trim());
    await sleep(400);
    const card = document.getElementById('card').getBoundingClientRect();
    const keys = document.getElementById('keys').getBoundingClientRect();
    const search = document.getElementById('search').getBoundingClientRect();
    info.push('ts ' + ts + ' ' + innerWidth + 'x' + innerHeight + ' card ' + Math.round(card.top) + '..' + Math.round(card.bottom) + ' keys ' + Math.round(keys.top) + '..' + Math.round(keys.bottom));
    if (card.bottom > innerHeight + 1 || card.right > innerWidth + 1) errs.push('launcher: the card leaves the window at text size ' + ts);
    if (keys.bottom > card.bottom + 1 || keys.height < 8) errs.push('launcher: the key hints are cut off at text size ' + ts);
    if (search.height < 14 * ts) errs.push('launcher: the search field is squeezed to ' + Math.round(search.height) + 'px');
    const list = document.getElementById('results').getBoundingClientRect();
    const rows = [...document.querySelectorAll('.launcher-row')];
    const whole = rows.filter((r) => { const q = r.getBoundingClientRect(); return q.top >= list.top - 1 && q.bottom <= list.bottom + 1; });
    if (whole.length < 4) errs.push('launcher: only ' + whole.length + ' result rows are fully visible at text size ' + ts);
    for (const r of rows.slice(0, 4)) {
      const n = r.querySelector('.launcher-row-name');
      const rg = document.createRange();
      rg.selectNodeContents(n);
      const box = r.getBoundingClientRect();
      for (const q of rg.getClientRects()) if (q.bottom > box.bottom + 1) errs.push('launcher: a row title is cut at its bottom edge');
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# The custom tray menu in the window the backend gives it (rows, headers and the filter row grow
# with the factor): every row is whole, the last one (Quit) is inside the card and the card does
# not scroll.
TRAY_FIT = """
<script>
(async () => {""" + COMMON + """
  try {
    const ts = __TS__;
    document.documentElement.style.setProperty('--text-scale', String(ts));
    await until(() => document.querySelectorAll('.tray-menu-row').length > 3);
    await sleep(400);
    const card = document.querySelector('.tray-menu-card');
    const cr = card.getBoundingClientRect();
    const rows = [...document.querySelectorAll('.tray-menu-row')];
    info.push('ts ' + ts + ' ' + innerWidth + 'x' + innerHeight + ' card ' + Math.round(cr.height) + ' scroll ' + card.scrollHeight + ' rows ' + rows.length);
    if (card.scrollHeight > card.clientHeight + 1) errs.push('tray: the menu scrolls (' + card.scrollHeight + ' > ' + card.clientHeight + ') at text size ' + ts);
    const last = rows[rows.length - 1].getBoundingClientRect();
    if (last.bottom > cr.bottom + 1 || last.bottom > innerHeight + 1) errs.push('tray: the last row is cut off at text size ' + ts);
    for (const r of rows) {
      const q = r.getBoundingClientRect();
      const n = r.querySelector('.tray-menu-row-name');
      const rg = document.createRange();
      rg.selectNodeContents(n);
      for (const t of rg.getClientRects()) {
        if (t.bottom > q.bottom + 1 || t.top < q.top - 1) errs.push('tray: "' + n.textContent.trim() + '" does not fit its row (' + Math.round(t.height) + ' in ' + Math.round(q.height) + ')');
      }
    }
    const search = document.querySelector('.tray-menu-search');
    if (search && search.getBoundingClientRect().height < 20 * ts) errs.push('tray: the filter row is squeezed');
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Global search: the pin and delete buttons of the recent and pinned rows are lit at rest and
# at least 32 px square.
GS_BUTTONS = """
<script>
(async () => {""" + COMMON + """
  try {
    await until(() => document.querySelectorAll('#grid .tile').length > 3);
    await sleep(400);
    const open = () => document.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true }));
    const run = async (term) => {
      open();
      await sleep(150);
      const inp = $('gs-input');
      inp.value = term;
      inp.dispatchEvent(new Event('input', { bubbles: true }));
      await sleep(200);
      inp.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
      await sleep(150);
    };
    await run('Prompt 1');
    await run('Prompt 2');
    open();
    await sleep(250);
    const first = document.querySelector('#gs-results .gs-recent-row .search-suggest-pin');
    if (!first) { errs.push('gs: no pin button on a recent row'); }
    else {
      first.click();
      await sleep(250);
    }
    const rows = [...document.querySelectorAll('#gs-results .gs-recent-row')];
    info.push('rows ' + rows.length + ' pinned ' + rows.filter((r) => r.dataset.pinned === '1').length);
    if (rows.length < 2 || !rows.some((r) => r.dataset.pinned === '1')) errs.push('gs: expected a pinned and a recent row');
    for (const r of rows) {
      for (const sel of ['.search-suggest-pin', '.search-suggest-del']) {
        const b = r.querySelector(sel);
        if (!b) { errs.push('gs: row "' + r.dataset.term + '" lacks ' + sel); continue; }
        const q = b.getBoundingClientRect();
        info.push(sel + ' ' + Math.round(q.width) + 'x' + Math.round(q.height) + ' op ' + getComputedStyle(b).opacity);
        if (q.width < 32 || q.height < 32) errs.push('gs: ' + sel + ' is ' + Math.round(q.width) + 'x' + Math.round(q.height) + ', under 32 px');
        if (getComputedStyle(b).opacity !== '1') errs.push('gs: ' + sel + ' is hidden at rest');
      }
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Floating button: the messages and the caption are painted over the picture and the name.
FLOAT_OVERLAYS = """
<script>
(async () => {""" + COMMON + """
  try {
    await sleep(600);
    const pill = $('pill'), img = $('img'), cap = $('caption'), label = $('label');
    $('resize').style.display = 'none';
    // With nothing opting out of hit testing, elementFromPoint follows the paint order.
    const onTop = (el) => {
      img.style.pointerEvents = el.style.pointerEvents = 'auto';
      const r = el.getBoundingClientRect();
      return document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2) === el;
    };
    const expect = (what, el) => { if (!onTop(el)) errs.push('overlay: ' + what + ' is painted under the button content'); };
    label.textContent = 'A long prompt name';
    pill.classList.add('file-missing');
    expect('the missing-file warning (text button)', $('file-error'));
    pill.classList.remove('file-missing');
    pill.classList.add('has-image');
    img.classList.remove('hidden');
    cap.classList.remove('hidden');
    cap.textContent = 'Caption';
    // The resting message is transparent but would still take the hit test.
    $('feedback').style.visibility = 'hidden';
    expect('the caption', cap);
    $('feedback').style.visibility = '';
    pill.classList.add('copied');
    expect('the copied message', $('feedback'));
    pill.classList.remove('copied');
    pill.classList.add('file-missing');
    expect('the missing-file warning (image button)', $('file-error'));
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

FOLDER_WINDOW_NAME = """
<script>
(async () => {""" + COMMON + """
  try {
    await sleep(600);
    const name = $('fname');
    $('resize').style.display = 'none';
    name.classList.remove('hidden');
    name.textContent = 'Folder';
    name.style.pointerEvents = 'auto';
    const r = name.getBoundingClientRect();
    const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    if (hit !== name) errs.push('folder: the name is painted under the preview');
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Floating button: opening the menu grows the window; the lettering must stay with the button.
FLOAT_MENU_FONTS = """
<script>
(async () => {""" + COMMON + """
  try {
    await sleep(600);
    const pill = $('pill'), cap = $('caption'), warn = $('file-error'), frame = window.frameElement;
    cap.classList.remove('hidden');
    cap.classList.add('auto');
    cap.textContent = 'Caption';
    pill.classList.add('file-missing');
    const sizes = () => [cap, warn].map((e) => getComputedStyle(e).fontSize).join(' ');
    const resizeFrame = async (w, h) => { frame.style.width = w + 'px'; frame.style.height = h + 'px'; await sleep(200); };
    const closed = sizes();
    pill.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    await sleep(300);
    await resizeFrame(420, 260);
    if ($('menu').classList.contains('hidden')) errs.push('menu fonts: the menu did not open');
    if (sizes() !== closed) errs.push('menu fonts: ' + closed + ' became ' + sizes() + ' with the menu open');
    $('rz-catch').dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0, clientX: 419, clientY: 130 }));
    window.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, buttons: 1, screenX: 60, screenY: 60 }));
    await resizeFrame(200, 80);
    info.push('after the edge drag ' + sizes());
    if (!$('menu').classList.contains('hidden')) errs.push('menu fonts: dragging the edge did not close the menu');
    if (sizes() !== '14px 24px') errs.push('menu fonts: after resizing to 200x80 the sizes are ' + sizes() + ', expected 14px 24px');
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Floating windows in Windows high contrast: the marks that rely on colour take system colours.
FLOAT_CONTRAST = """
<script>
(async () => {""" + COMMON + """
  try {
    const rules = [];
    for (const sheet of document.styleSheets) {
      for (const r of sheet.cssRules) if (r.media && r.media.mediaText.includes('forced-colors')) rules.push(...r.cssRules);
    }
    const value = (selector, prop) => rules
      .filter((r) => r.selectorText.split(',').map((s) => s.trim()).includes(selector))
      .map((r) => r.style.getPropertyValue(prop).toLowerCase()).filter(Boolean).join(' ');
    const want = (selector, prop, v) => {
      if (value(selector, prop) !== v) errs.push('contrast: ' + selector + ' needs ' + prop + ' ' + v);
    };
    want('.size-row button.sel', 'forced-color-adjust', 'none');
    want('.size-row button.sel', 'background-color', 'highlight');
    want('.size-row button.sel', 'color', 'highlighttext');
    for (const s of ['.pill.merge-hint::before', '.pill.merge-hint::after', '.folder-icon.merge-hint::before', '.folder-icon.merge-hint::after']) {
      want(s, 'forced-color-adjust', 'none');
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Windows contrast theme: a swatch whose colour is its content keeps it.
SWATCH_CONTRAST = FLOAT_CONTRAST.split("    want('.size-row")[0] + """    for (const s of ['.color-swatch', '.pick-history-swatch', '.toast.tinted .toast-ico', '.view-row-dot']) {
      want(s, 'forced-color-adjust', 'none');
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Largest Windows text in the smallest window: the speech model dialog never scrolls sideways.
WHISPER_FIT = """
<script>
(async () => {""" + COMMON + """
  try {
    await booted();
    document.documentElement.style.setProperty('--text-scale', '2.25');
    const core = await import('./core.js');
    core.settings.ui_flags.voice = true;
    await openExpert();
    const find = () => document.querySelector(".expert-action[data-action='whisper-models-open']");
    for (const tab of document.querySelectorAll('#expert-tabs-bar .expert-tab')) {
      if (find()) break;
      tab.click();
      await sleep(150);
    }
    find().click();
    await sleep(700);
    const box = document.querySelector('#whisper-models-modal .modal');
    if (!box.clientWidth) errs.push('whisper: the dialog did not open');
    if (box.scrollWidth > box.clientWidth + 1) errs.push('whisper: the dialog scrolls sideways (' + box.scrollWidth + ' > ' + box.clientWidth + ')');
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# The small x on a tag chip takes a 24 px press and says which tag it removes.
TAG_REMOVE = """
<script>
(async () => {""" + COMMON + """
  try {
    await booted();
    await sleep(400);
    $('confirm-cancel').click();  // the first-run question covers the page
    await sleep(400);
    const editor = await import('./editorSession.js');
    editor.openModal({ mode: 'create', title: 'New', tags: ['Alpha', 'Beta'] });
    await sleep(500);
    $('modal-advanced-head').click();
    await sleep(300);
    for (let i = 0; i < 40 && document.getAnimations().length; i++) await sleep(100);  // a moving section takes no press
    const xs = [...document.querySelectorAll('#modal-tag-chips .tag-x')];
    if (xs.length !== 2) errs.push('tag x: expected 2 chips, found ' + xs.length);
    for (const x of xs) {
      x.scrollIntoView({ block: 'center' });
      const r = x.getBoundingClientRect();
      const cx = r.left + r.width / 2, cy = r.top + r.height / 2;
      for (const [dx, dy] of [[-11, 0], [11, 0], [0, -11], [0, 11]]) {
        if (document.elementFromPoint(cx + dx, cy + dy) !== x) errs.push('tag x: a press at ' + dx + ',' + dy + ' from the middle misses it');
      }
      const name = x.parentElement.querySelector('.tag-chip-label').textContent;
      if (!x.getAttribute('aria-label').includes(name)) errs.push('tag x: "' + x.getAttribute('aria-label') + '" does not name the tag ' + name);
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# The smallest window: the keyboard shortcuts dialog keeps both lists readable and scrolls as a whole.
SHORTCUT_LISTS = """
<script>
(async () => {""" + COMMON + """
  try {
    await booted();
    await sleep(400);
    const chrome = await import('./windowChrome.js');
    chrome.openAllShortcuts();
    await sleep(500);
    for (const id of ['shortcuts-modal-list', 'hotkeys-list']) {
      const h = $(id).clientHeight;
      info.push(id + ' ' + h);
      if (h < Math.min(100, $(id).scrollHeight)) errs.push('shortcuts: #' + id + ' is only ' + h + 'px high');
    }
    const box = document.querySelector('#shortcuts-modal .modal');
    box.scrollTop = box.scrollHeight;
    const r = $('shortcuts-modal-list').getBoundingClientRect();
    if (r.bottom > innerHeight + 1) errs.push('shortcuts: the dialog cannot be scrolled to the key list');
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Theme editor at the largest text size: the colour value fits its field, and the fields say what
# they are for.
THEME_FIELDS = """
<script>
(async () => {""" + COMMON + """
  try {
    await booted();
    document.documentElement.style.setProperty('--text-scale', '2.25');
    $('gear').click();
    await sleep(300);
    const sel = $('theme-select');
    const named = (sel.getAttribute('aria-labelledby') || '').split(' ').map((i) => $(i)?.textContent.trim() || '').join('');
    if (!named) errs.push('theme: the theme list has no name');
    sel.value = '__theme-editor';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    await sleep(600);
    const rows = [...document.querySelectorAll('.theme-var-row')];
    if (!rows.length) errs.push('theme: the editor shows no colour rows');
    for (const row of rows) {
      const name = row.querySelector('.theme-var-name').textContent;
      const hex = row.querySelector('.theme-hex');
      if (hex.scrollWidth > hex.clientWidth + 1) errs.push('theme: "' + hex.value + '" is cut (' + hex.scrollWidth + ' > ' + hex.clientWidth + ')');
      for (const el of [hex, row.querySelector('.theme-swatch')]) {
        if (!(el.getAttribute('aria-label') || '').includes(name)) errs.push('theme: the ' + el.className + ' of ' + name + ' does not name its colour');
      }
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# Capture overlay at the largest text size: the colour strip stays clear of the hint, the size
# label clear of the selection.
SNIP_TEXT = """
<script>
(async () => {""" + COMMON + """
  try {
    await sleep(600);
    document.documentElement.style.setProperty('--text-scale', '2.25');
    const strip = $('pick-history'), hint = $('snip-hint'), box = $('snip-box'), size = $('snip-size');
    strip.innerHTML = '<button class="pick-history-item" style="background:#e11d48"></button>';
    strip.classList.remove('hidden');
    hint.classList.remove('hidden', 'error');
    hint.textContent = 'Click to copy the colour';
    box.classList.remove('hidden');
    Object.assign(box.style, { left: '200px', top: '150px', width: '200px', height: '120px' });
    size.classList.remove('inside');
    size.textContent = '200 x 120';
    await sleep(200);
    const s = strip.getBoundingClientRect(), h = hint.getBoundingClientRect();
    if (s.bottom > h.top) errs.push('snip: the colour strip covers the hint by ' + Math.round(s.bottom - h.top) + 'px');
    const l = size.getBoundingClientRect(), b = box.getBoundingClientRect();
    if (l.bottom > b.top + 1) errs.push('snip: the size label reaches ' + Math.round(l.bottom - b.top) + 'px into the selection');
    size.classList.add('inside');
    const i = size.getBoundingClientRect();
    if (Math.abs(i.top - b.top) > 8 || i.height > 60) errs.push('snip: the inside size label is not at the top of the selection (' + Math.round(i.top - b.top) + ', ' + Math.round(i.height) + ' high)');
  } catch (e) { errs.push('probe: ' + e.message); }
  finish();
})();
</script>
"""

# (name, probe, width, height, UI language)
CASES = (
    ("tag-manager", TAG_MANAGER, MIN_W, 800, "de"),
    ("counts", COUNTS, 1000, 800, "en"),
    ("gs-buttons", GS_BUTTONS, 1000, 800, "en"),
    ("gs-buttons-de", GS_BUTTONS, 1000, 800, "de"),
    ("expert-strip", EXPERT_STRIP, MIN_W, 800, "de"),
    ("expert-search", EXPERT_SEARCH, MIN_W, 800, "de"),
    ("about", ABOUT, MIN_W, 800, "en"),
    ("settings-pages", SETTINGS_PAGES, 900, 600, "en"),
    ("text-scale", TEXT_SCALE, MIN_W, 460, "en"),
    ("text-scale-grid-100", TEXT_SCALE_GRID.replace("__TS__", "1"), MIN_W, 460, "de"),
    ("text-scale-grid-150", TEXT_SCALE_GRID.replace("__TS__", "1.5"), 884, 598, "de"),
    ("text-scale-grid-225", TEXT_SCALE_GRID.replace("__TS__", "2.25"), 1190, 805, "de"),
    # Window sizes the backend computes: launcher 560x420 and tray 240 wide, grown by the factor;
    # the tray height for this fixture (6 rows, 2 headers, 3 separators, card padding).
    ("launcher-fit-100", LAUNCHER_FIT.replace("__TS__", "1"), 560, 420, "de"),
    ("launcher-fit-150", LAUNCHER_FIT.replace("__TS__", "1.5"), 840, 630, "de"),
    ("launcher-fit-225", LAUNCHER_FIT.replace("__TS__", "2.25"), 1260, 945, "de"),
    ("tray-fit-100", TRAY_FIT.replace("__TS__", "1"), 240, 271, "de"),
    ("tray-fit-150", TRAY_FIT.replace("__TS__", "1.5"), 360, 383, "de"),
    ("tray-fit-225", TRAY_FIT.replace("__TS__", "2.25"), 540, 551, "de"),
    ("expert-cards-wide", EXPERT_CARDS.replace("__TRACKS__", "2"), 880, 600, "en"),
    ("expert-cards-narrow", EXPERT_CARDS.replace("__TRACKS__", "1"), 680, 460, "en"),
    ("tile-names-wide", TILE_NAMES, 880, 600, "en"),
    ("tile-names-narrow", TILE_NAMES, 680, 460, "en"),
    ("folder-names-wide", FOLDER_NAMES, 880, 600, "de"),
    ("folder-names-narrow", FOLDER_NAMES, 680, 460, "de"),
    ("swatch-contrast", SWATCH_CONTRAST, MIN_W, 460, "en"),
    ("whisper-fit-225", WHISPER_FIT, MIN_W, 460, "de"),
    ("tag-remove", TAG_REMOVE, 880, 600, "de"),
    ("shortcut-lists", SHORTCUT_LISTS, MIN_W, 460, "de"),
    ("theme-fields-225", THEME_FIELDS, MIN_W, 460, "de"),
    ("snip-text-225", SNIP_TEXT, 900, 600, "de"),
    ("floating-contrast", FLOAT_CONTRAST, 200, 80, "en"),
    ("floating-menu-fonts", FLOAT_MENU_FONTS, 130, 44, "en"),
    ("floating-overlays", FLOAT_OVERLAYS, 200, 80, "en"),
    ("floating-folder-name", FOLDER_WINDOW_NAME, 96, 96, "en"),
)

LANGS = ("en", "de", "es", "it", "pt", "pl", "zh", "ja", "nl", "tr", "ro", "fr")
PRELOADS = "".join(f'<link rel="modulepreload" href="i18n/{c}.js" />' for c in LANGS)


def run(browser, tmp, name, probe, w, h, lang):
    prefixes = (("snip", "snip"), ("launcher", "launcher"), ("tray", "tray"), ("floating-folder", "folder"), ("floating", "floating"))
    source = next((page for prefix, page in prefixes if name.startswith(prefix)), "index") + ".html"
    page = tmp / "ui" / f"index-{name}.html"
    pre = '<script src="tauri_stub.js"></script>' + PRELOADS + '\n<script>SETTINGS.language = "%s";</script>' % lang
    page.write_text(
        (REPO / "ui" / source).read_text(encoding="utf-8")
        .replace("<script", pre + "\n<script", 1)
        .replace("</body>", probe + "</body>"),
        encoding="utf-8")
    feed_clock(page)
    wrapper = tmp / f"wrap-{name}.html"
    wrapper.write_text(WRAPPER % (f"ui/{page.name}", w, h), encoding="utf-8")
    proc = subprocess.run(
        [browser, *headless_args(browser), "--disable-gpu", "--no-first-run",
         f"--user-data-dir={tmp / ('profile-' + name)}", "--allow-file-access-from-files",
         f"--window-size={max(w + 30, 520)},{h + 140}", "--virtual-time-budget=60000",
         "--dump-dom", wrapper.as_uri()],
        capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=240,
        creationflags=BROWSER_FLAGS)
    m = re.search(r'<pre id="SMOKE">(\{.*?\})</pre>', proc.stdout, re.S)
    if not m:
        return ["no probe result"], []
    raw = m.group(1).replace("&quot;", '"').replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
    data = json.loads(raw)
    return data["errs"], data["info"]


def main():
    browser = find_browser()
    if not browser:
        if os.environ.get("CI"):
            print("FAIL: no Chromium browser found on a CI runner")
            return 1
        print("SKIP: no Chromium browser found")
        return 0
    verbose = bool(os.environ.get("MINOR_VERBOSE"))
    tmp = Path(tempfile.mkdtemp(prefix="ps-minor-"))
    failed = 0
    try:
        shutil.copytree(REPO / "ui", tmp / "ui")
        shutil.copy(HERE / "tauri_stub.js", tmp / "ui" / "tauri_stub.js")
        # `python tests/ui/minor_layout_test.py text-scale` runs the matching cases only
        chosen = [c for c in CASES if not sys.argv[1:] or any(a in c[0] for a in sys.argv[1:])]
        with ThreadPoolExecutor(max_workers=MAX_JOBS) as pool:
            futures = [pool.submit(run, browser, tmp, *case) for case in chosen]
            for (name, _probe, w, h, lang), fut in zip(chosen, futures):
                errs, info = fut.result()
                print(f"-- {name} ({w}x{h}, {lang})")
                if verbose:
                    for i in info:
                        print(f"   info: {i}")
                for e in errs:
                    print(f"   FAIL: {e}")
                failed += len(errs)
                if not errs:
                    print("   ok")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

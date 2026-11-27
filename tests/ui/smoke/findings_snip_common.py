"""Shared fixtures of the screenshot-editor findings: the opener helpers and the seed that switches the save flag on."""


BA_COMMON = r"""
    const BAW = 200, BAH = 120, BGC = [136, 170, 204];
    const loadImg = (u) => new Promise((res) => { const i = new Image(); i.onload = () => res(i); i.src = u; });
    const pixelsOf = async (u) => {
      const i = await loadImg(u);
      const c = document.createElement('canvas'); c.width = i.width; c.height = i.height;
      const g = c.getContext('2d'); g.drawImage(i, 0, 0);
      return { w: i.width, h: i.height, px: (x, y) => Array.from(g.getImageData(x, y, 1, 1).data) };
    };
    const near = (p, c, tol) => [0, 1, 2].every((i) => Math.abs(p[i] - c[i]) <= (tol || 8));
    const captureFixture = () => {
      const cv = document.createElement('canvas'); cv.width = BAW; cv.height = BAH;
      const g = cv.getContext('2d'); g.fillStyle = '#88aacc'; g.fillRect(0, 0, BAW, BAH);
      return cv.toDataURL('image/png');
    };
    const baOpen = async (path) => {
      await bootReady();
      window.__FIRE__('snip-captured', { data_url: captureFixture(), path: path || '', name: 'ba.png' });
      await sleep(400);
      return !document.getElementById('snip-edit').classList.contains('hidden');
    };
    const baTool = async (n) => { document.querySelector('#snip-edit-tools button[data-tool="' + n + '"]').click(); await sleep(60); };
    const baPt = (x, y) => {
      const c = document.getElementById('snip-edit-base'), r = c.getBoundingClientRect();
      const z = r.width / c.width;
      return [r.left + x * z, r.top + y * z];
    };
    const baPtr = (type, x, y, target) => (target || window).dispatchEvent(new PointerEvent(type, {
      bubbles: true, cancelable: true, button: 0, pointerId: 1, isPrimary: true, clientX: x, clientY: y, altKey: true,
    }));
    const baDrag = async (x1, y1, x2, y2) => {
      const live = document.getElementById('snip-edit-live');
      // every position is worked out again after the previous event: a selection can
      // re-render the context bar and shift the canvas
      let a = baPt(x1, y1);
      baPtr('pointerdown', a[0], a[1], live);
      a = baPt((x1 + x2) / 2, (y1 + y2) / 2);
      baPtr('pointermove', a[0], a[1], live);
      a = baPt(x2, y2);
      baPtr('pointermove', a[0], a[1], live);
      baPtr('pointerup', a[0], a[1], window);
      await sleep(40);
    };
    const baClick = async (x, y) => {
      const live = document.getElementById('snip-edit-live');
      const a = baPt(x, y);
      baPtr('pointerdown', a[0], a[1], live);
      baPtr('pointerup', a[0], a[1], window);
      await sleep(40);
    };
    // The crop box starts as the whole image; carving it down is dragging its four edges in.
    const baCropTo = async (x1, y1, x2, y2) => {
      let r = { x: 0, y: 0, w: BAW, h: BAH };
      await baDrag(r.x, r.y + r.h / 2, x1, r.y + r.h / 2);
      r = { x: x1, y: r.y, w: r.w - x1, h: r.h };
      await baDrag(r.x + r.w, r.y + r.h / 2, x2, r.y + r.h / 2);
      r = { x: r.x, y: r.y, w: x2 - r.x, h: r.h };
      await baDrag(r.x + r.w / 2, r.y, r.x + r.w / 2, y1);
      r = { x: r.x, y: y1, w: r.w, h: r.h - y1 };
      await baDrag(r.x + r.w / 2, r.y + r.h, r.x + r.w / 2, y2);
    };
    const baKey = (key, extra) => document.dispatchEvent(new KeyboardEvent('keydown', Object.assign({ key, bubbles: true, cancelable: true }, extra || {})));
    const baExport = async () => {
      window.__SMOKE_ARGS__.length = 0;
      document.getElementById('snip-edit-saveas').click(); await new Promise((r) => setTimeout(r, 60)); document.querySelector('.snip-save-pop button.current').click();
      await sleep(200);
      const c = callsFor('save_screenshot_as');
      return c.length ? pixelsOf(c[c.length - 1].dataUrl) : null;
    };
    const baScale50 = async () => {
      document.getElementById('snip-edit-scale').click(); await sleep(150);
      const pop = document.querySelector('.snip-scale-pop');
      [...pop.querySelectorAll('.snip-scale-presets button')].find((b) => b.textContent === '50%').click();
      await sleep(50);
      pop.querySelector('.primary-btn').click(); await sleep(250);
    };
    const baUndo = async () => { document.getElementById('snip-edit-undo').click(); await sleep(60); };
    const baRedo = async () => { document.getElementById('snip-edit-redo').click(); await sleep(60); };
    // Answers the question a close with unsaved edits asks: confirm-ok = Save, confirm-alt = Don't save.
    const baAsk = async (id) => {
      await until(() => visible(document.getElementById('confirm-modal')), 30);
      const b = document.getElementById(id || 'confirm-ok');
      if (visible(document.getElementById('confirm-modal'))) b.click();
      await sleep(150);
    };
    const baCtxPop = () => [...document.body.children].find((e) => e.classList.contains('ctx') && !e.id && !e.classList.contains('hidden'));
    const baCtx = async (x, y) => {
      const a = baPt(x, y);
      document.getElementById('snip-edit-live').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: a[0], clientY: a[1] }));
      await sleep(60);
      return baCtxPop();
    };
"""


BA_SEED = '<script>window.__SEED_SETTINGS__ = { ui_flags: { screenshotSave: true } };</script>\n'

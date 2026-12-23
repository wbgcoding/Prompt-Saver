"""Findings suite, screenshot editor tools: the option panel, crop box and handles, zoom, bar layout and text boxes."""
from .arprobe import make_ar_probe


def run(browser, tmp):
    failed = 0
    ar_probe = make_ar_probe(browser, tmp)

    # Screenshot editor probes share one opener: a plain canvas fired as a capture.
    snip_common = r"""
    await bootReady();
    const snipOpen = async (w, h, color) => {
      const cv = document.createElement('canvas'); cv.width = w; cv.height = h;
      const g = cv.getContext('2d'); g.fillStyle = color || '#ffffff'; g.fillRect(0, 0, w, h);
      window.__FIRE__('snip-captured', { data_url: cv.toDataURL('image/png'), path: '', name: 'x.png' });
      await until(() => !document.getElementById('snip-edit').classList.contains('hidden'), 100);
      await sleep(400);
    };
"""
    # The help button sits right beside the window buttons, not in the middle of the title bar.
    for size_828 in ('880x600', '680x460'):
        failed += ar_probe('bq828-' + size_828, '828: the editor help button sits beside the window buttons at ' + size_828, 'index', size_828, '', snip_common + r"""
    await snipOpen(300, 200);
    const help = document.getElementById('snip-edit-shortcuts').getBoundingClientRect();
    const nextBtn = document.getElementById('snip-edit-minimize').getBoundingClientRect();
    const gap = nextBtn.left - help.right;
    if (!(gap >= 0 && gap <= 8)) errs.push('828: the help button is ' + gap + ' px left of the window buttons, want 0 to 8');
""")
    # Tool options open in a panel under the tool button, not in the toolbar row.
    snip_panel_common = snip_common + r"""
    const panel = document.getElementById('snip-edit-context');
    const toolBtn = (n) => document.querySelector('#snip-edit-tools button[data-tool="' + n + '"]');
    const panelOpen = () => !panel.classList.contains('hidden');
    const esc = async () => {
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
      await sleep(80);
    };
"""
    for size_829 in ('880x600', '680x460'):
        failed += ar_probe('bq829a-' + size_829, '829: the rect options open under the tool button and the toolbar stays one row at ' + size_829, 'index', size_829, '', snip_panel_common + r"""
    await snipOpen(300, 200);
    const bar = document.querySelector('.snip-edit-toolbar');
    if (bar.getBoundingClientRect().height > 52) errs.push('829: the toolbar is ' + bar.getBoundingClientRect().height + ' px tall before a tool is picked');
    toolBtn('rect').click(); await sleep(200);
    if (!panelOpen()) errs.push('829: picking rect did not open the options panel');
    else {
      const pr = panel.getBoundingClientRect(), br = toolBtn('rect').getBoundingClientRect();
      if (pr.top < br.bottom - 0.5) errs.push('829: the panel top ' + pr.top + ' sits above the tool button bottom ' + br.bottom);
      if (Math.abs(pr.left - br.left) > 40) errs.push('829: the panel left ' + pr.left + ' is ' + Math.abs(pr.left - br.left) + ' px from the tool button left ' + br.left);
      if (getComputedStyle(panel).position !== 'fixed') errs.push('829: the panel is ' + getComputedStyle(panel).position + ', not fixed');
      if (!panel.querySelector('.snip-edit-width-row')) errs.push('829: the panel holds no width field');
    }
    const h = bar.getBoundingClientRect().height;
    if (h > 52) errs.push('829: the toolbar is ' + h + ' px tall with the rect panel open, want at most 52');
    if (bar.scrollWidth > bar.clientWidth + 1) errs.push('829: the toolbar overflows sideways (' + bar.scrollWidth + ' > ' + bar.clientWidth + ')');
    for (const tool of ['hand', 'crop']) {
      toolBtn(tool).click(); await sleep(120);
      if (panelOpen()) errs.push('829: the ' + tool + ' tool opened the options panel');
    }
""")
    failed += ar_probe('bq829b', '829: canvas press, outside click and Escape close the options panel', 'index', '880x600', '', snip_panel_common + r"""
    await snipOpen(300, 200);
    toolBtn('rect').click(); await sleep(150);
    if (!panelOpen()) errs.push('829: the panel did not open');
    const live = document.getElementById('snip-edit-live');
    const lr = live.getBoundingClientRect();
    live.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, button: 0, pointerId: 1, clientX: lr.left + 20, clientY: lr.top + 20 }));
    live.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, pointerId: 1, clientX: lr.left + 60, clientY: lr.top + 50 }));
    window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerId: 1, clientX: lr.left + 60, clientY: lr.top + 50 }));
    await sleep(120);
    if (panelOpen()) errs.push('829: a press on the canvas left the panel open');
    if (document.getElementById('snip-edit-undo').disabled) errs.push('829: the press on the canvas did not start the stroke');
    // A click on the already-active tool opens it again; a press elsewhere closes it.
    toolBtn('rect').click(); await sleep(120);
    if (!panelOpen()) errs.push('829: a click on the active tool did not open the panel');
    document.querySelector('.snip-edit-titlebar-label').dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, button: 0, pointerId: 2 }));
    await sleep(80);
    if (panelOpen()) errs.push('829: an outside press left the panel open');
    // Picking another tool swaps the panel to that tool.
    toolBtn('rect').click(); await sleep(120);
    toolBtn('pixelate').click(); await sleep(150);
    if (!panelOpen() || !panel.querySelector('input')) errs.push('829: pixelate did not show its own panel');
    // Escape: first the panel, then the editor as before.
    await esc();
    if (panelOpen()) errs.push('829: the first Escape left the panel open');
    if (document.getElementById('snip-edit').classList.contains('hidden')) errs.push('829: the first Escape closed the whole editor');
    await esc();
    // Escape is Close: the edit is not in a file, so it asks, and Don't save closes the editor.
    await sleep(120);
    if (document.getElementById('confirm-modal').classList.contains('hidden')) errs.push('829: the second Escape closed an edited shot without asking');
    else document.getElementById('confirm-alt').click();
    await sleep(300);
    if (!document.getElementById('snip-edit').classList.contains('hidden')) errs.push('829: the second Escape did not close the editor after Don\'t save');
""")
    failed += ar_probe('bq829c', '829: popups that belong to the panel do not close it', 'index', '880x600', '', snip_panel_common + r"""
    await snipOpen(300, 200);
    toolBtn('text').click(); await sleep(200);
    if (!panelOpen()) errs.push('829: the text tool did not open the panel');
    const sel = panel.querySelector('select.snip-edit-select');
    if (!sel) { errs.push('829: no background select in the text panel'); }
    else {
      const before = sel.value;
      sel.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
      await sleep(120);
      const rows = [...document.querySelectorAll('.select-pop:not(.hidden) button[role="option"]')];
      if (rows.length < 2) errs.push('829: the select list did not open');
      else {
        const pick = rows.find((r) => r.getAttribute('aria-selected') !== 'true');
        pick.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, button: 0, pointerId: 3 }));
        await sleep(150);
        if (!panelOpen()) errs.push('829: choosing a background closed the panel');
        const after = panel.querySelector('select.snip-edit-select');
        if (!after || after.value === before) errs.push('829: the background choice did not stick');
      }
    }
    // The colour popover is part of the panel too.
    const trig = panel.querySelector('.snip-edit-color-trigger');
    if (!trig) { errs.push('829: no colour trigger in the text panel'); }
    else {
      trig.click(); await sleep(150);
      const cp = document.querySelector('.snip-color-pop:not(.hidden)');
      if (!cp) errs.push('829: the colour popover did not open');
      else {
        const sw = cp.querySelector('.swatch');
        sw.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, button: 0, pointerId: 4 }));
        sw.click(); await sleep(150);
        if (!panelOpen()) errs.push('829: picking a colour closed the panel');
      }
    }
    // The number field preset list is part of the panel too.
    const lst = panel.querySelector('.numfield-list');
    if (!lst) { errs.push('829: no preset list button in the text panel'); }
    else {
      lst.click(); await sleep(120);
      const pb = document.querySelector('.numfield-pop button');
      if (!pb) errs.push('829: the preset list did not open');
      else {
        pb.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, button: 0, pointerId: 5 }));
        await sleep(150);
        if (!panelOpen()) errs.push('829: choosing a preset closed the panel');
      }
    }
""")
    # The crop tool starts with a full-image box; the edges are dragged in, and each drag is an undoable crop.
    failed += ar_probe('bq830', '830: the crop box starts at the whole image and is dragged in by its edges', 'index', '880x600', '', snip_common + r"""
    const live = document.getElementById('snip-edit-live');
    const stage = document.getElementById('snip-edit-stage');
    const wrap = document.getElementById('snip-edit-canvas-wrap');
    const undo = document.getElementById('snip-edit-undo');
    const redo = document.getElementById('snip-edit-redo');
    const sleepMs = (ms) => new Promise((r) => setTimeout(r, ms));
    const shown = (n) => { const h = document.querySelector('#snip-edit-handles .snip-h[data-h="' + n + '"]'); return !!h && getComputedStyle(h).visibility === 'visible'; };
    const firePtr = (type, x, y, target) => (target || window).dispatchEvent(new PointerEvent(type, {
      bubbles: true, cancelable: true, button: 0, pointerId: 1, isPrimary: true, clientX: x, clientY: y,
    }));
    const dragEdge = async (side, fromImg, toImg) => {
      const sr = stage.getBoundingClientRect();
      const z = sr.width / live.width;
      const x0 = sr.left + fromImg * z + (side === 'right' ? -2 : 2), x1 = sr.left + toImg * z;
      const y0 = sr.top + sr.height / 2;
      firePtr('pointerdown', x0, y0, live);
      firePtr('pointermove', (x0 + x1) / 2, y0, live);
      firePtr('pointermove', x1, y0, live);
      firePtr('pointerup', x1, y0, window);
      await sleepMs(150);
    };
    const filled = () => {
      const sr = stage.getBoundingClientRect();
      const z = sr.width / live.width;
      // The view keeps 48 CSS px free around the image for the handles that sit outside it.
      return Math.min(Math.abs(1200 * z - (wrap.clientWidth - 48)), Math.abs(800 * z - (wrap.clientHeight - 48)));
    };
    const exportSize = async () => {
      window.__SMOKE_ARGS__.length = 0;
      document.getElementById('snip-edit-saveas').click(); await new Promise((r) => setTimeout(r, 60)); document.querySelector('.snip-save-pop button.current').click();
      await sleepMs(250);
      const c = callsFor('save_screenshot_as');
      if (!c.length) return null;
      return await new Promise((res) => { const i = new Image(); i.onload = () => res(i.width + 'x' + i.height); i.src = c[c.length - 1].dataUrl; });
    };
    await snipOpen(1400, 800);
    document.querySelector('#snip-edit-tools button[data-tool="crop"]').click(); await sleepMs(200);
    if (!undo.disabled) errs.push('830: the undo button is enabled before any crop');
    for (const n of ['nw', 'ne', 'sw', 'se', 'n', 's', 'w', 'e']) {
      if (!shown(n)) errs.push('830: no handle is shown at the full-image box (' + n + ')');
    }
    await dragEdge('right', 1400, 1200);
    if (undo.disabled) errs.push('830: dragging an edge in did not create an undoable crop');
    const f1 = filled();
    if (f1 > 2) errs.push('830: the crop box misses the view by ' + f1 + ' px after the drag');
    document.getElementById('snip-edit-undo').click(); await sleepMs(150);
    if (!undo.disabled) errs.push('830: undo left a crop behind');
    if (redo.disabled) errs.push('830: undo did not enable redo');
    if (!shown('nw') || !shown('se')) errs.push('830: the full-image box is not back after undo');
    redo.click(); await sleepMs(150);
    if (undo.disabled) errs.push('830: redo did not bring the crop back');
    const size = await exportSize();
    if (size !== '1200x800') errs.push('830: the export is ' + size + ', expected 1200x800');
    // After an undo the full box is still draggable.
    document.getElementById('snip-edit-undo').click(); await sleepMs(150);
    await dragEdge('left', 0, 100);
    if (undo.disabled) errs.push('830: the full-image box could not be dragged after an undo');
    if (await exportSize() !== '1300x800') errs.push('830: dragging the left edge in by 100 did not export 1300x800');
    // Dragging back out to the image bounds removes the crop again.
    await dragEdge('left', 100, 0);
    if (await exportSize() !== '1400x800') errs.push('830: dragging the edge back out did not restore the full image');
    // A press outside the box and inside a full box does nothing.
    const before = await exportSize();
    const sr = stage.getBoundingClientRect();
    firePtr('pointerdown', sr.left + sr.width / 2, sr.top + sr.height / 2, live);
    firePtr('pointermove', sr.left + sr.width / 2 + 40, sr.top + sr.height / 2 + 40, live);
    firePtr('pointerup', sr.left + sr.width / 2 + 40, sr.top + sr.height / 2 + 40, window);
    await sleepMs(100);
    const after = await exportSize();
    if (after !== before) errs.push('830: a press inside the full-image box changed the crop, export ' + before + ' became ' + after);
""")
    # The crop handles keep their on-screen size at every zoom and stay inside the image.
    failed += ar_probe('cropgrip1', 'crop handles at the image corners are full 10 px squares outside the image at every zoom', 'index', '880x600', '', snip_common + r"""
    const base = document.getElementById('snip-edit-base');
    const grip = (n) => document.querySelector('#snip-edit-handles .snip-h[data-h="' + n + '"]');
    const near = (a, b) => Math.abs(a - b) <= 1;
    const probe = (when) => {
      const c = base.getBoundingClientRect();
      const nw = grip('nw').getBoundingClientRect(), se = grip('se').getBoundingClientRect();
      if (!near(nw.width, 10) || !near(nw.height, 10) || !near(se.width, 10)) errs.push('cropgrip: ' + when + ' a corner handle is not 10 px (' + nw.width.toFixed(1) + ')');
      if (!near(nw.right, c.left) || !near(nw.bottom, c.top)) errs.push('cropgrip: ' + when + ' the top-left handle does not touch the image corner from outside');
      if (!near(se.left, c.right) || !near(se.top, c.bottom)) errs.push('cropgrip: ' + when + ' the bottom-right handle does not touch the image corner from outside');
      const w = document.getElementById('snip-edit-canvas-wrap').getBoundingClientRect();
      if (when === 'at fit' && (nw.left < w.left - 0.5 || nw.top < w.top - 0.5 || se.right > w.right + 0.5 || se.bottom > w.bottom + 0.5)) errs.push('cropgrip: ' + when + ' a corner handle is cut off by the view');
    };
    await snipOpen(1400, 800);
    document.querySelector('#snip-edit-tools button[data-tool="crop"]').click(); await sleep(300);
    probe('at fit');
    for (let i = 0; i < 2; i++) { document.getElementById('snip-edit-zoom-in').click(); await sleep(200); }
    probe('after zooming in');
""")
    failed += ar_probe('bq830b', '830: Enter with the untouched full-image box leaves the editor open', 'index', '880x600', '', snip_common + r"""
    await snipOpen(1400, 800);
    document.querySelector('#snip-edit-tools button[data-tool="crop"]').click(); await sleep(200);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    await sleep(500);
    if (document.getElementById('snip-edit').classList.contains('hidden')) errs.push('830: Enter with the full-image box closed the editor');
    if (callsFor('copy_image_data').length) errs.push('830: an untouched full-image box put a new image on the clipboard');
""")
    failed += ar_probe('bq830c', '830: Apply after a dragged crop exports the cropped picture', 'index', '880x600', '', snip_common + r"""
    await snipOpen(1400, 800);
    document.querySelector('#snip-edit-tools button[data-tool="crop"]').click(); await sleep(200);
    const live = document.getElementById('snip-edit-live');
    const sr = live.getBoundingClientRect();
    const z = sr.width / live.width;
    const firePtr = (type, x, y, target) => (target || window).dispatchEvent(new PointerEvent(type, {
      bubbles: true, cancelable: true, button: 0, pointerId: 1, isPrimary: true, clientX: x, clientY: y,
    }));
    firePtr('pointerdown', sr.right - 2, sr.top + sr.height / 2, live);
    firePtr('pointermove', sr.right - 200 * z, sr.top + sr.height / 2, live);
    firePtr('pointerup', sr.right - 200 * z, sr.top + sr.height / 2, window);
    await sleep(150);
    document.getElementById('snip-edit-apply').click();
    await until(() => visible(document.getElementById('confirm-modal')), 30);
    document.getElementById('confirm-alt').click();
    await sleep(500);
    const copied = callsFor('copy_image_data').pop();
    if (!copied) errs.push('830: Close after a dragged crop put nothing on the clipboard');
    else {
      const img = await new Promise((res) => { const i = new Image(); i.onload = () => res(i); i.src = copied.dataUrl; });
      if (img.naturalWidth !== 1200 || img.naturalHeight !== 800) errs.push('830: the closed picture is ' + img.naturalWidth + 'x' + img.naturalHeight + ', expected 1200x800');
    }
""")
    # 100 % is one image pixel per device pixel: at a device pixel ratio of 1.5 a 300x200 picture is 200x133 CSS pixels.
    failed += ar_probe('bq831', '831: 100 percent shows one image pixel per device pixel', 'index', '880x600', '', snip_common + r"""
    Object.defineProperty(window, 'devicePixelRatio', { get: () => 1.5, configurable: true });
    await snipOpen(300, 200, '#ffffff');
    const stage = document.getElementById('snip-edit-stage');
    const zoomVal = document.getElementById('snip-edit-zoom-val').textContent.trim();
    if (zoomVal !== '100%') errs.push('831: the zoom label reads ' + zoomVal + ', expected 100%');
    const sr = stage.getBoundingClientRect();
    if (Math.abs(sr.width - 200) > 0.6) errs.push('831: the stage is ' + sr.width + ' CSS px wide, expected 200 (300 / 1.5)');
    if (Math.abs(sr.height - 200 / 1.5) > 0.6) errs.push('831: the stage is ' + sr.height + ' CSS px tall, expected ' + (200 / 1.5));
    // A rect dragged from the stage top-left to its bottom-right corner covers the whole picture.
    document.querySelector('#snip-edit-tools button[data-tool="rect"]').click(); await sleep(150);
    const live = document.getElementById('snip-edit-live');
    const fire = (type, x, y, target) => (target || window).dispatchEvent(new PointerEvent(type, {
      bubbles: true, cancelable: true, button: 0, pointerId: 1, isPrimary: true, clientX: x, clientY: y,
    }));
    fire('pointerdown', sr.left, sr.top, live);
    fire('pointermove', (sr.left + sr.right) / 2, (sr.top + sr.bottom) / 2, live);
    fire('pointermove', sr.right, sr.bottom, live);
    fire('pointerup', sr.right, sr.bottom, window);
    await sleep(150);
    window.__SMOKE_ARGS__.length = 0;
    document.getElementById('snip-edit-saveas').click(); await new Promise((r) => setTimeout(r, 60)); document.querySelector('.snip-save-pop button.current').click();
    await sleep(300);
    const calls = callsFor('save_screenshot_as');
    if (!calls.length) { errs.push('831: the export did not run'); }
    else {
      const img = await new Promise((res) => { const i = new Image(); i.onload = () => res(i); i.src = calls[calls.length - 1].dataUrl; });
      if (img.width !== 300 || img.height !== 200) errs.push('831: the export is ' + img.width + 'x' + img.height + ', expected 300x200');
      const c = document.createElement('canvas'); c.width = img.width; c.height = img.height;
      const g = c.getContext('2d'); g.drawImage(img, 0, 0);
      const inked = (x, y) => { const d = g.getImageData(x, y, 1, 1).data; return d[0] < 250 || d[1] < 250 || d[2] < 250; };
      for (const [x, y] of [[1, 100], [298, 100], [150, 1], [150, 198]]) {
        if (!inked(x, y)) errs.push('831: the rect does not reach the picture edge at ' + x + ',' + y);
      }
    }
""")
    failed += ar_probe('bq831b', '831: magnified pixels stay sharp and the label keeps showing the zoom', 'index', '880x600', '', snip_common + r"""
    Object.defineProperty(window, 'devicePixelRatio', { get: () => 1.5, configurable: true });
    await snipOpen(300, 200, '#ffffff');
    const base = document.getElementById('snip-edit-base');
    if (getComputedStyle(base).imageRendering === 'pixelated') errs.push('831: the canvas is pixelated at 100 percent');
    document.getElementById('snip-edit-zoom-in').click(); await sleep(150);
    const label = document.getElementById('snip-edit-zoom-val').textContent.trim();
    if (label !== '120%') errs.push('831: one zoom step reads ' + label + ', expected 120%');
    if (getComputedStyle(base).imageRendering !== 'pixelated') errs.push('831: the base canvas is not pixelated above 100 percent');
    if (getComputedStyle(document.getElementById('snip-edit-live')).imageRendering !== 'pixelated') errs.push('831: the live canvas is not pixelated above 100 percent');
    const w = document.getElementById('snip-edit-stage').getBoundingClientRect().width;
    if (Math.abs(w - 300 * 1.2 / 1.5) > 0.6) errs.push('831: at 120 percent the stage is ' + w + ' CSS px wide, expected ' + (300 * 1.2 / 1.5));
""")
    # At the minimum width the whole toolbar, view controls included, fits one row without scrolling, in both languages.
    for lang_829 in ('en', 'de'):
        failed += ar_probe('bq829w-' + lang_829, '829: the toolbar fits one row at 680x460 (' + lang_829 + ')', 'index', '680x460', '<script>window.__SEED_SETTINGS__ = { language: "' + lang_829 + '" };</script>\n', snip_common + r"""
    await snipOpen(300, 200);
    const bar = document.querySelector('.snip-edit-toolbar');
    if (bar.scrollWidth > bar.clientWidth) errs.push('829: the toolbar is ' + bar.scrollWidth + ' px wide in a ' + bar.clientWidth + ' px bar');
    if (bar.getBoundingClientRect().height > 52) errs.push('829: the toolbar is ' + bar.getBoundingClientRect().height + ' px tall');
    const eye = document.getElementById('snip-edit-original').getBoundingClientRect();
    if (eye.right > bar.getBoundingClientRect().right + 0.5) errs.push('829: the eye button sticks out past the toolbar');
    for (const id of ['snip-edit-fit', 'snip-edit-scale']) {
      const b = document.getElementById(id);
      if (!b.getAttribute('aria-label')) errs.push('829: ' + id + ' has no accessible name');
      if (!b.title) errs.push('829: ' + id + ' has no title');
    }
""")
    # Undo and zoom live in the bottom bar; the toolbar stays one line and the bottom row stays one line in German.
    for size_932 in ('880x600', '680x460'):
        failed += ar_probe('bq932a-' + size_932, '932-de: undo and zoom sit in the bottom bar, the toolbar stays one line and the bottom bar at most two at ' + size_932, 'index', size_932, '<script>window.__SEED_SETTINGS__ = { language: "de" };</script>\n', snip_common + r"""
    // 932-de: the status group (undo, redo, zoom) moved from the toolbar into the bottom row.
    await snipOpen(300, 200);
    const bar = document.querySelector('.snip-edit-toolbar');
    const actions = document.querySelector('.snip-edit-actions');
    const checkBars = (when) => {
      const bh = bar.getBoundingClientRect().height;
      if (bh > 52) errs.push('932-de: the toolbar is ' + bh + ' px tall ' + when + ', want at most 52');
      if (bar.scrollWidth > bar.clientWidth + 1) errs.push('932-de: the toolbar overflows sideways ' + when + ' (' + bar.scrollWidth + ' > ' + bar.clientWidth + ')');
      const ah = actions.getBoundingClientRect().height;
      if (ah > 112) errs.push('932-de: the bottom row is ' + ah + ' px tall ' + when + ', want at most two lines (112)');
    };
    checkBars('on open');
    const ar = actions.getBoundingClientRect();
    for (const id of ['snip-edit-undo', 'snip-edit-redo', 'snip-edit-zoom-out', 'snip-edit-zoom-in', 'snip-edit-fit']) {
      const r = document.getElementById(id).getBoundingClientRect();
      if (r.left < ar.left - 0.5 || r.right > ar.right + 0.5 || r.top < ar.top - 0.5 || r.bottom > ar.bottom + 0.5) {
        errs.push('932-de: ' + id + ' lies outside the bottom row');
      }
    }
    const undo = document.getElementById('snip-edit-undo');
    if (!undo.disabled) errs.push('932-de: undo is enabled on open');
    const op = getComputedStyle(undo).opacity;
    if (Math.abs(Number(op) - 0.35) > 0.01) errs.push('932-de: the disabled undo button has opacity ' + op + ', want 0.35');
    const eye = document.getElementById('snip-edit-original');
    const tap = async () => {
      const [x, y] = centre(eye);
      ptr('pointerdown', x, y, eye);
      ptr('pointerup', x, y, eye);
      await sleep(150);
    };
    await tap();
    if (document.getElementById('snip-edit-original-badge').classList.contains('hidden')) errs.push('932-de: a tap on the eye did not show the badge');
    checkBars('with the original badge shown');
    await tap();
    if (!document.getElementById('snip-edit-original-badge').classList.contains('hidden')) errs.push('932-de: a second tap on the eye did not release the badge');
""")
    # A long translation may wrap the bottom row but nothing may leave the window.
    for lang_932 in ('it', 'pl'):
        failed += ar_probe('bq932b-' + lang_932, '932-de: the bottom row stays inside the window at 680x460 (' + lang_932 + ')', 'index', '680x460', '<script>window.__SEED_SETTINGS__ = { language: "' + lang_932 + '" };</script>\n', snip_common + r"""
    await snipOpen(300, 200);
    const actions = document.querySelector('.snip-edit-actions');
    for (const el of actions.querySelectorAll('button, .snip-edit-status, .snip-edit-zoom-val')) {
      const r = el.getBoundingClientRect();
      if (r.width === 0) continue;
      if (r.left < -0.5 || r.right > window.innerWidth + 0.5) errs.push('932-de: ' + (el.id || el.className) + ' leaves the window (' + Math.round(r.left) + ' to ' + Math.round(r.right) + ' of ' + window.innerWidth + ')');
    }
""")
    # A placed text box opens again on a double-click or F2; one undo step brings the old text back.
    for how_tx19 in ('dblclick', 'f2'):
        failed += ar_probe('tx19-' + how_tx19, 'a placed text box is edited again by ' + how_tx19, 'index', '880x600', '', snip_common + r"""
    const how = '""" + how_tx19 + r"""';
    const live = document.getElementById('snip-edit-live');
    const base = document.getElementById('snip-edit-base');
    const stage = document.getElementById('snip-edit-stage');
    const input = document.getElementById('snip-edit-text-input');
    const sleepMs = (ms) => new Promise((r) => setTimeout(r, ms));
    const firePtr = (type, x, y, target) => (target || window).dispatchEvent(new PointerEvent(type, {
      bubbles: true, cancelable: true, button: 0, pointerId: 1, isPrimary: true, clientX: x, clientY: y,
    }));
    const at = (ix, iy) => { const sr = stage.getBoundingClientRect(); const z = sr.width / live.width; return [sr.left + ix * z, sr.top + iy * z]; };
    const shot = () => base.toDataURL();
    const key = (k, ctrl) => { document.dispatchEvent(new KeyboardEvent('keydown', { key: k, ctrlKey: !!ctrl, bubbles: true, cancelable: true })); };
    const typeInto = (text, k) => {
      input.value = text; input.dispatchEvent(new Event('input', { bubbles: true }));
      input.dispatchEvent(new KeyboardEvent('keydown', { key: k || 'Enter', bubbles: true, cancelable: true }));
    };
    await snipOpen(400, 200);
    const blank = shot();
    document.querySelector('#snip-edit-tools button[data-tool="text"]').click(); await sleepMs(150);
    const [px, py] = at(40, 60);
    firePtr('pointerdown', px, py, live); firePtr('pointerup', px, py, window); await sleepMs(120);
    if (input.classList.contains('hidden')) throw new Error('tx19: a click with the text tool opened no input');
    typeInto('Totla'); await sleepMs(120);
    const totla = shot();
    if (totla === blank) errs.push('tx19: the first text was not drawn');
    // The pair of presses a double-click is made of, then the dblclick itself.
    const [hx, hy] = at(50, 70);
    if (how === 'dblclick') {
      // Any tool opens the box again, not only the text tool.
      document.querySelector('#snip-edit-tools button[data-tool="rect"]').click(); await sleepMs(100);
      firePtr('pointerdown', hx, hy, live); firePtr('pointerup', hx, hy, window);
      firePtr('pointerdown', hx, hy, live); firePtr('pointerup', hx, hy, window);
      live.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, cancelable: true, clientX: hx, clientY: hy }));
    } else {
      key('F2');
    }
    await sleepMs(150);
    if (input.classList.contains('hidden')) throw new Error('tx19: ' + how + ' did not open the text again');
    if (input.value !== 'Totla') errs.push('tx19: the input shows "' + input.value + '", want Totla');
    if (shot() === totla) errs.push('tx19: the box is still drawn on the canvas while its input is open');
    typeInto('Total'); await sleepMs(150);
    const total = shot();
    if (total === totla || total === blank) errs.push('tx19: the corrected text did not replace the old one');
    document.getElementById('snip-edit-undo').click(); await sleepMs(120);
    if (shot() !== totla) errs.push('tx19: one undo did not bring back Totla');
    document.getElementById('snip-edit-redo').click(); await sleepMs(120);
    if (shot() !== total) errs.push('tx19: redo did not bring back Total');
    document.getElementById('snip-edit-undo').click(); await sleepMs(80);
    document.getElementById('snip-edit-undo').click(); await sleepMs(120);
    if (shot() !== blank) errs.push('tx19: the edit left a second text op behind');
""")
    # The editor bar carries minimize and maximize/restore buttons in front of the close button.
    failed += ar_probe('wb20', 'the editor bar has minimize and maximize buttons that follow the window state', 'index', '880x600', '', snip_common + r"""
    const sleepMs = (ms) => new Promise((r) => setTimeout(r, ms));
    await snipOpen(300, 200);
    await sleepMs(100);
    const bar = document.querySelector('.snip-edit-titlebar');
    const mn = document.getElementById('snip-edit-minimize');
    const mx = document.getElementById('snip-edit-maximize');
    const cl = document.getElementById('snip-edit-close');
    if (bar.getAttribute('data-tauri-drag-region') !== 'deep') errs.push('wb20: the bar drag region is "' + bar.getAttribute('data-tauri-drag-region') + '", want deep');
    if (!mn || !mx) { errs.push('wb20: a window button is missing'); }
    else {
      for (const b of [mn, mx]) {
        if (b.getAttribute('data-tauri-drag-region') !== 'false') errs.push('wb20: ' + b.id + ' does not opt out of the drag region');
        const sv = b.querySelector('svg');
        if (!sv || sv.getAttribute('width') !== '18' || sv.getAttribute('stroke-width') !== '1.5') errs.push('wb20: ' + b.id + ' icon is not 18px with stroke 1.5');
        if (!b.getAttribute('aria-label')) errs.push('wb20: ' + b.id + ' has no label');
      }
      const r = (e) => e.getBoundingClientRect();
      if (!(r(mn).right <= r(mx).left + 1 && r(mx).right <= r(cl).left + 1)) errs.push('wb20: the buttons are not in the order minimize, maximize, close');
      if (Math.abs(r(mn).height - r(cl).height) > 1) errs.push('wb20: the minimize button is not as tall as the close button');
      const maxLabel = mx.getAttribute('aria-label');
      if (mx.dataset.maximized !== '0') errs.push('wb20: the maximize button starts in the maximized state');
      const iconBefore = mx.innerHTML;
      mx.click(); await sleepMs(150);
      if (mx.dataset.maximized !== '1' || mx.innerHTML === iconBefore) errs.push('wb20: a click did not switch to the restore icon');
      if (mx.getAttribute('aria-label') === maxLabel) errs.push('wb20: the label did not change to Restore');
      mx.click(); await sleepMs(150);
      if (mx.dataset.maximized !== '0' || mx.innerHTML !== iconBefore) errs.push('wb20: a second click did not switch back');
      if (document.getElementById('snip-edit').classList.contains('hidden')) errs.push('wb20: a window button closed the editor');
    }
""")
    return failed

"""Video editor probes added with the editor rework: title bar, selection, overlays. Each probe has its own boot."""
import json
import re

from .harness import REPO, unescape, run_chrome


SCAFFOLD = r"""
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn, tries) => { for (let i = 0; i < (tries || 100) && !fn(); i++) await sleep(50); return fn(); };
  try {
    await until(() => {
      const hint = document.querySelector('#ve-ops-list p');
      return document.getElementById('ve-stage-msg').classList.contains('hidden') &&
        document.querySelectorAll('#ve-filmstrip .ve-thumb').length > 0 &&
        !!hint && hint.textContent && hint.textContent !== 'veOpsEmpty';
    }, 300);
    const mod = Object.assign({}, ...(await Promise.all(['videoCore', 'videoOps', 'videoTimeline', 'videoPlayback', 'videoOverlays']
      .map((n) => import('./' + n + '.js')))));
    const { VE } = mod;
    const ptr = (type, x, y, el, extra) => (el || window).dispatchEvent(new PointerEvent(type, Object.assign({
      bubbles: true, cancelable: true, button: 0, isPrimary: true, pointerId: 7, clientX: x, clientY: y,
    }, extra || {})));
    // The body runs in its own function, so an early `return` in a setup guard ends only the
    // body and the verdict below is still written.
    await (async () => {
%s
    })();
  } catch (e) { errs.push('probe threw: ' + e.message + ' ' + (e.stack || '').split('\n')[1]); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


def run(browser, tmp):
    failed = 0

    def vprobe(tag, label, body, pre="", size="1130,860"):
        side = tmp / "ui" / f"ve-{tag}.html"
        side.write_text(
            (REPO / "ui" / "video.html").read_text(encoding="utf-8")
            .replace("<script", pre + '<script src="tauri_stub.js"></script>\n<script', 1)
            .replace("</body>", SCAFFOLD % body + "</body>"),
            encoding="utf-8")
        proc = run_chrome(browser, tmp / ("profile-ve-" + tag), size, 30000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- video.html {label}")
        for e in errs:
            print(f"   FAIL: {e}")
        if not errs:
            print("   ok")
        return len(errs)

    # The camera window's bar is a deep drag region too (its markup is static, nothing to boot).
    cam = (REPO / "ui" / "camera.html").read_text(encoding="utf-8")
    print("-- camera.html title bar drags everywhere")
    if 'class="cam-titlebar" data-tauri-drag-region="deep"' in cam:
        print("   ok")
    else:
        print('   FAIL: the camera title bar is not data-tauri-drag-region="deep"')
        failed += 1

    # 4021: a bare drag attribute moves only from the bar itself; the file name and label need "deep".
    failed += vprobe('bar', 'title bar is a deep drag region, buttons opt out', r"""
    // 4021: the video editor title bar.
    const bar = document.querySelector('.ve-titlebar');
    if (bar.getAttribute('data-tauri-drag-region') !== 'deep') errs.push('4021: the bar drag region is "' + bar.getAttribute('data-tauri-drag-region') + '", want deep');
    for (const b of bar.querySelectorAll('button')) {
      if (b.getAttribute('data-tauri-drag-region') !== 'false') errs.push('4021: ' + b.id + ' does not opt out of the drag region');
    }
    """)

    # 4022: minimize and maximize/restore sit between the shortcuts and close buttons.
    failed += vprobe('winbtn', 'minimize and maximize buttons follow the window state', r"""
    // 4022: window buttons in the video editor bar.
    const mn = document.getElementById('ve-minimize');
    const mx = document.getElementById('ve-maximize');
    const sh = document.getElementById('ve-shortcuts');
    const cl = document.getElementById('ve-close');
    if (!mn || !mx) { errs.push('4022: a window button is missing'); }
    else {
      for (const b of [mn, mx]) {
        if (b.getAttribute('data-tauri-drag-region') !== 'false') errs.push('4022: ' + b.id + ' does not opt out of the drag region');
        const sv = b.querySelector('svg');
        if (!sv || sv.getAttribute('width') !== '18' || sv.getAttribute('stroke-width') !== '1.5') errs.push('4022: ' + b.id + ' icon is not 18px with stroke 1.5');
        if (!b.getAttribute('aria-label') || /^win[A-Z]/.test(b.getAttribute('aria-label'))) errs.push('4022: ' + b.id + ' has no label');
      }
      const r = (e) => e.getBoundingClientRect();
      if (!(r(sh).right <= r(mn).left + 1 && r(mn).right <= r(mx).left + 1 && r(mx).right <= r(cl).left + 1)) errs.push('4022: the order is not shortcuts, minimize, maximize, close');
      if (Math.abs(r(mn).height - r(cl).height) > 1) errs.push('4022: the minimize button is not as tall as the close button');
      const iconBefore = mx.innerHTML, labelBefore = mx.getAttribute('aria-label');
      mx.click(); await sleep(150);
      if (mx.dataset.maximized !== '1' || mx.innerHTML === iconBefore) errs.push('4022: a click did not switch to the restore icon');
      if (mx.getAttribute('aria-label') === labelBefore) errs.push('4022: the label did not change to Restore');
      mx.click(); await sleep(150);
      if (mx.dataset.maximized !== '0' || mx.innerHTML !== iconBefore) errs.push('4022: a second click did not switch back');
    }
    """)

    # 4023: a plain drag on the region track selects, a click only moves the playhead, the ruler scrubs.
    failed += vprobe('drag', 'drag selects, click seeks, ruler scrubs', r"""
    // 4023: timeline pointer input.
    const reg = document.getElementById('ve-regions');
    const rr = reg.getBoundingClientRect();
    const X = (ms) => rr.left + (ms / VE.dur) * rr.width;
    const tol = (VE.dur / rr.width) * 1.5 + 1;
    const near = (a, b) => Math.abs(a - b) <= tol;
    const yBody = rr.top + 40, yRuler = rr.top + 6;
    // The stub clip is ten minutes long, so a few pixels are seconds: use ranges well past the 4 px slop.
    ptr('pointerdown', X(20000), yBody, reg); ptr('pointermove', X(120000), yBody, reg); ptr('pointerup', X(120000), yBody, reg);
    if (!VE.sel || !near(VE.sel.a, 20000) || !near(VE.sel.b, 120000)) errs.push('4023: a drag from 20 s to 120 s selected ' + JSON.stringify(VE.sel));
    VE.sel = null; mod.renderRegions();
    ptr('pointerdown', X(70000), yBody, reg); ptr('pointerup', X(70000), yBody, reg);
    await sleep(100);
    if (VE.sel) errs.push('4023: a click left a selection ' + JSON.stringify(VE.sel));
    if (!near(VE.playhead, 70000)) errs.push('4023: a click did not move the playhead (' + VE.playhead + ')');
    ptr('pointerdown', X(80000), yBody, reg); ptr('pointermove', X(80000) + 2, yBody, reg); ptr('pointerup', X(80000) + 2, yBody, reg);
    if (VE.sel) errs.push('4023: a 2 px wobble made a selection ' + JSON.stringify(VE.sel));
    ptr('pointerdown', X(30000), yRuler, reg); ptr('pointermove', X(40000), yRuler, reg); ptr('pointerup', X(40000), yRuler, reg);
    await sleep(100);
    if (!near(VE.playhead, 40000)) errs.push('4023: a drag on the ruler did not scrub (' + VE.playhead + ')');
    if (VE.sel) errs.push('4023: scrubbing on the ruler made a selection');
    // A selection shorter than the minimum is dropped on release: on a one-second clip a few pixels are milliseconds.
    const longDur = VE.dur;
    VE.dur = 1000; mod.renderRegions();
    const r2 = reg.getBoundingClientRect();
    ptr('pointerdown', r2.left + 100, yBody, reg); ptr('pointermove', r2.left + 106, yBody, reg); ptr('pointerup', r2.left + 106, yBody, reg);
    if (VE.sel) errs.push('4023: a selection shorter than the minimum survived the release ' + JSON.stringify(VE.sel));
    VE.dur = longDur; mod.renderRegions();
    if (!document.getElementById('ve-timeline').title) errs.push('4023: the timeline has no hint tooltip');
    """)

    # 4024: buttons follow the selection; trim and cut act on it; marks default to the trim range.
    failed += vprobe('selbtn', 'selection buttons: disabled without a range, trim and cut, merge', r"""
    // 4024: selection tools.
    const $ = (id) => document.getElementById(id);
    const cuts = () => VE.ops.filter((o) => o.tool === 'cut').map((o) => [o.startMs, o.endMs]);
    const trimOp = () => VE.ops.filter((o) => o.tool === 'trim').pop() || null;
    const press = (key, code) => document.dispatchEvent(new KeyboardEvent('keydown', { key, code, bubbles: true, cancelable: true }));
    mod.renderRegions();
    if (!$('ve-trim-set').disabled || !$('ve-cut-add').disabled) errs.push('4024: trim or cut is enabled without a selection');
    if ($('ve-trim-set').title !== 'Select a range first: drag on the timeline or use the selection buttons.') errs.push('4024: the disabled trim button has the tooltip "' + $('ve-trim-set').title + '"');
    if (!($('ve-mark-out').compareDocumentPosition($('ve-mark-in')) & Node.DOCUMENT_POSITION_FOLLOWING)) errs.push('4024: mark out does not come before mark in');
    press('c', 'KeyC');
    if ($('ve-toast').textContent !== 'Select a range on the timeline first.') errs.push('4024: C without a selection did not toast, got "' + $('ve-toast').textContent + '"');
    VE.sel = { a: 3000, b: 3000 }; mod.renderRegions();
    if (!$('ve-trim-set').disabled) errs.push('4024: a collapsed selection enables trim');
    VE.sel = { a: 2000, b: 5000 }; mod.renderRegions();
    if ($('ve-trim-set').disabled || $('ve-cut-add').disabled) errs.push('4024: a real selection leaves trim or cut disabled');
    if ($('ve-trim-set').title === 'Select a range first: drag on the timeline or use the selection buttons.') errs.push('4024: the enabled trim button keeps the need-selection tooltip');
    $('ve-trim-set').click();
    const tr = trimOp();
    if (!tr || tr.startMs !== 2000 || tr.endMs !== 5000) errs.push('4024: trim to selection gave ' + JSON.stringify(tr));
    if (VE.sel) errs.push('4024: trim kept the selection');
    VE.sel = { a: 3000, b: 4000 }; mod.renderRegions(); $('ve-cut-add').click();
    if (JSON.stringify(cuts()) !== '[[3000,4000]]') errs.push('4024: a valid cut gave ' + JSON.stringify(cuts()));
    VE.sel = { a: 3500, b: 4800 }; mod.renderRegions(); $('ve-cut-add').click();
    if (JSON.stringify(cuts()) !== '[[3000,4800]]') errs.push('4024: overlapping cuts did not merge: ' + JSON.stringify(cuts()));
    mod.undo();
    if (JSON.stringify(cuts()) !== '[[3000,4000]]') errs.push('4024: one undo did not restore the earlier cut: ' + JSON.stringify(cuts()));
    mod.redo();
    if (JSON.stringify(cuts()) !== '[[3000,4800]]') errs.push('4024: redo did not restore the merged cut: ' + JSON.stringify(cuts()));
    VE.sel = { a: 4500, b: 9000 }; mod.renderRegions(); $('ve-cut-add').click();
    if (JSON.stringify(cuts()) !== '[[3000,5000]]') errs.push('4024: a cut running past the trim end was not clamped: ' + JSON.stringify(cuts()));
    VE.sel = { a: 6000, b: 7000 }; mod.renderRegions(); $('ve-cut-add').click();
    if ($('ve-toast').textContent !== 'The selection is outside the trimmed part.') errs.push('4024: a cut outside the trim did not toast, got "' + $('ve-toast').textContent + '"');
    if (JSON.stringify(cuts()) !== '[[3000,5000]]') errs.push('4024: a cut outside the trim was accepted: ' + JSON.stringify(cuts()));
    """)

    # 54: "Remove all cuts" clears every cut made the way a user makes them, in one undo step.
    failed += vprobe('rmcuts', 'remove all cuts clears cuts, bands, count line and plan in one undo', r"""
    // 54: one cut from the button, one from the C key, then the clear button.
    const $ = (id) => document.getElementById(id);
    const cuts = () => VE.ops.filter((o) => o.tool === 'cut');
    const bands = () => document.querySelectorAll('#ve-regions .ve-cut').length;
    const press = (key, code) => document.dispatchEvent(new KeyboardEvent('keydown', { key, code, bubbles: true, cancelable: true }));
    const dur = (ms) => mod.fmtTime(ms);
    const full = mod.keptSegments().length;
    VE.sel = { a: 1000, b: 2000 }; mod.renderRegions(); $('ve-cut-add').click();
    VE.sel = { a: 3000, b: 4000 }; mod.renderRegions(); press('c', 'KeyC');
    if (cuts().length !== 2) { errs.push('54: setup made ' + cuts().length + ' cuts, want 2'); return; }
    if (bands() !== 2) errs.push('54: ' + bands() + ' cut bands before the clear, want 2');
    if ($('ve-cut-clear').disabled) errs.push('54: the clear button is disabled with two cuts');
    if (mod.keptSegments().length !== 3) errs.push('54: two cuts gave ' + mod.keptSegments().length + ' kept parts, want 3');
    const lenCut = $('ve-cut-count').textContent;
    $('ve-cut-clear').click();
    await sleep(60);
    if (cuts().length !== 0) errs.push('54: ' + cuts().length + ' cut ops left after the clear');
    if (bands() !== 0) errs.push('54: ' + bands() + ' cut bands still drawn after the clear');
    if ($('ve-cut-count').textContent !== 'Finished length ' + dur(mod.totalOutMs())) errs.push('54: the count line says "' + $('ve-cut-count').textContent + '" after the clear');
    if (mod.keptSegments().length !== full) errs.push('54: the kept parts were not rejoined: ' + mod.keptSegments().length);
    if (!$('ve-cut-clear').disabled) errs.push('54: the clear button stays enabled with no cuts');
    if (!VE.ops.length) errs.push('54: the clear left no undo step');
    mod.undo();
    await sleep(60);
    if (cuts().length !== 2 || bands() !== 2) errs.push('54: one undo brought back ' + cuts().length + ' cuts and ' + bands() + ' bands, want 2 and 2');
    if ($('ve-cut-count').textContent !== lenCut) errs.push('54: the count line after undo says "' + $('ve-cut-count').textContent + '", was "' + lenCut + '"');
    // A trim alone (clip start/end fields) also enables the button, and the button resets it.
    const trims = () => VE.ops.filter((o) => o.tool === 'trim');
    $('ve-cut-clear').click(); await sleep(60);
    mod.pushOp({ tool: 'trim', startMs: 500, endMs: 5000 }); await sleep(60);
    if ($('ve-cut-clear').disabled) errs.push('54: the clear button is disabled with only a trim set');
    $('ve-cut-clear').click(); await sleep(60);
    if (trims().length !== 0) errs.push('54: the clear left ' + trims().length + ' trim ops');
    """)

    # 4025: mark in/out fall back to the trim range, not the recording.
    failed += vprobe('marks', 'mark in and out default to the trim range', r"""
    // 4025: marks against a trimmed clip.
    const $ = (id) => document.getElementById(id);
    mod.pushOp({ tool: 'trim', startMs: 10000, endMs: 60000 });
    await sleep(100);
    mod.seek(30000); await sleep(150);
    $('ve-mark-out').click();
    if (!VE.sel || VE.sel.a !== 10000 || Math.abs(VE.sel.b - VE.playhead) > 1) errs.push('4025: mark out gave ' + JSON.stringify(VE.sel) + ' at ' + VE.playhead);
    VE.sel = null;
    mod.seek(40000); await sleep(150);
    $('ve-mark-in').click();
    if (!VE.sel || VE.sel.b !== 60000 || Math.abs(VE.sel.a - VE.playhead) > 1) errs.push('4025: mark in gave ' + JSON.stringify(VE.sel) + ' at ' + VE.playhead);
    """)

    # 4026: the keys preview shows W as the pressed sample key, never Esc, and says so.
    failed += vprobe('keyssample', 'keys preview highlights W and explains it', r"""
    // 4026: sample key of the keys preview.
    const { keysPreviewModel } = await import('./videoKeys.js');
    const rect = { x: 0, y: 0, w: 900, h: 300 };
    for (const preset of ['full', 'half', 'game']) {
      const active = keysPreviewModel({ preset, rect, keys: [] }).cells.filter((c) => c.active);
      if (active.length !== 1 || active[0].label !== 'W') errs.push('4026: ' + preset + ' layout highlights ' + JSON.stringify(active.map((c) => c.label)));
    }
    const custom = keysPreviewModel({ preset: 'custom', rect, keys: [0x41, 0x42] }).cells;
    if (!custom[0].active || custom[1].active) errs.push('4026: a custom pick without W should highlight its first key');
    const mixed = keysPreviewModel({ preset: 'custom', rect, keys: [0x41, 0x57] }).cells;
    if (mixed[0].active || !mixed[1].active) errs.push('4026: a custom pick with W should highlight W');
    const { addOverlay } = await import('./videoOverlays.js');
    VE.keySidecar = true;
    mod.pushOp({ tool: 'overlay', id: 'k1', kind: 'keys', startMs: 0, endMs: 5000, preset: 'full', keys: [], color: '#303030', activeColor: '#e0a000', opacity: 100, rect: { x: 0, y: 0, w: 400, h: 120 } });
    mod.selectOverlay('k1'); await sleep(150);
    const hints = [...document.querySelectorAll('#ve-ov-editor .modal-hint')].filter((h) => h.textContent === 'The highlighted key shows how a pressed key looks.');
    if (hints.length !== 1) errs.push('4026: the sample hint appears ' + hints.length + ' times in the keys editor');
    """)

    # 4027: each overlay row ends in a two-step remove cross; Delete removes the selected overlay.
    failed += vprobe('ovremove', 'overlay row remove cross arms, removes, undoes', r"""
    // 4027: overlay removal.
    const { addOverlay } = await import('./videoOverlays.js');
    const rowsOf = () => [...document.querySelectorAll('#ve-ov-list .ve-ov-item')];
    const count = () => VE.ops.filter((o) => o.tool === 'overlay').length;
    await addOverlay('frame'); await addOverlay('pixelate'); await sleep(150);
    if (count() !== 2 || rowsOf().length !== 2) { errs.push('4027: setup gave ' + count() + ' overlays and ' + rowsOf().length + ' rows'); return; }
    const del = () => rowsOf()[0].querySelector('.ve-ov-del');
    if (!del()) { errs.push('4027: the row has no remove cross'); return; }
    if (del().getAttribute('aria-label') !== 'Remove this overlay') errs.push('4027: cross label is "' + del().getAttribute('aria-label') + '"');
    del().click(); await sleep(50);
    if (!del().classList.contains('confirm') || del().textContent !== 'Remove?') errs.push('4027: the first click did not arm, text "' + del().textContent + '"');
    if (count() !== 2) errs.push('4027: the first click already removed an overlay');
    await sleep(3400);
    if (del().classList.contains('confirm') || del().textContent === 'Remove?') errs.push('4027: the armed cross did not expire');
    del().click(); await sleep(50); del().click(); await sleep(150);
    if (count() !== 1 || rowsOf().length !== 1) errs.push('4027: the second click left ' + count() + ' overlays');
    mod.undo(); await sleep(150);
    if (count() !== 2 || rowsOf().length !== 2) errs.push('4027: undo gave ' + count() + ' overlays');
    // Delete on a selected overlay removes it without arming.
    const id = VE.ops.filter((o) => o.tool === 'overlay')[0].id;
    mod.selectOverlay(id); await sleep(100);
    document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true, cancelable: true }));
    await sleep(150);
    if (count() !== 1 || VE.ops.some((o) => o.id === id)) errs.push('4027: Delete did not remove the selected overlay');
    mod.undo(); await sleep(100);
    if (count() !== 2) errs.push('4027: undo after Delete gave ' + count() + ' overlays');
    """)

    # gfpops: Delete and the arrows belong to an open colour picker or "Add a video" menu, never to the
    # overlay or the playhead behind it.
    failed += vprobe('gfpops', 'Delete and arrows stay out of the overlay behind an open picker or menu', r"""
    // gfpops: keys behind open pop-ups.
    const { addOverlay } = await import('./videoOverlays.js');
    const count = () => VE.ops.filter((o) => o.tool === 'overlay').length;
    await addOverlay('frame'); await sleep(150);
    if (count() !== 1) { errs.push('gfpops: setup gave ' + count() + ' overlays'); return; }
    mod.selectOverlay(VE.ops.find((o) => o.tool === 'overlay').id); await sleep(100);
    const press = (key) => { const ev = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }); document.body.dispatchEvent(ev); return ev.defaultPrevented; };
    const cp = document.querySelector('.color-pop');
    const avp = document.getElementById('ve-add-video-pop');
    for (const [label, pop] of [['colour picker', cp], ['add-video menu', avp]]) {
      if (!pop) { errs.push('gfpops: fixture: no ' + label); continue; }
      pop.classList.remove('hidden');
      if (document.activeElement && document.activeElement !== document.body) document.activeElement.blur();
      for (const key of ['Delete', 'ArrowRight']) {
        const t0 = VE.playhead;
        const rect0 = JSON.stringify(VE.ops.find((o) => o.tool === 'overlay')?.rect);
        const prevented = press(key);
        await sleep(100);
        if (!prevented) errs.push('gfpops: ' + key + ' was not held back while the ' + label + ' is open');
        if (count() !== 1) errs.push('gfpops: ' + key + ' removed the overlay behind the ' + label);
        if (VE.playhead !== t0) errs.push('gfpops: ' + key + ' moved the playhead behind the ' + label);
        if (count() === 1 && JSON.stringify(VE.ops.find((o) => o.tool === 'overlay').rect) !== rect0) errs.push('gfpops: ' + key + ' nudged the overlay behind the ' + label);
      }
      pop.classList.add('hidden');
    }
    """)

    # 4028: a drag that leaves the timeline while zoomed scrolls it on its own.
    failed += vprobe('autoscroll', 'dragging past the timeline edge scrolls it', r"""
    // 4028: drag autoscroll.
    const $ = (id) => document.getElementById(id);
    for (let i = 0; i < 6 && $('ve-track').getBoundingClientRect().width <= $('ve-timeline').clientWidth * 1.5; i++) { $('ve-zoom-in').click(); await sleep(60); }
    const tl = $('ve-timeline');
    if (tl.scrollWidth <= tl.clientWidth) { errs.push('4028: setup did not zoom in, scrollWidth ' + tl.scrollWidth); return; }
    tl.scrollLeft = 0;
    const reg = $('ve-regions');
    const rr = reg.getBoundingClientRect(), tr = tl.getBoundingClientRect();
    const y = rr.top + 40;
    ptr('pointerdown', tr.left + 100, y, reg);
    ptr('pointermove', tr.left + 160, y, reg);
    ptr('pointermove', tr.right + 60, y, reg);
    const moved = await until(() => tl.scrollLeft > 20, 60);
    const mid = tl.scrollLeft;
    await sleep(200);
    const later = tl.scrollLeft;
    ptr('pointerup', tr.right + 60, y, reg);
    if (!moved) errs.push('4028: the timeline did not scroll while the pointer was past its right edge');
    if (later <= mid) errs.push('4028: the scroll did not continue while the pointer stayed outside (' + mid + ' -> ' + later + ')');
    const stop = tl.scrollLeft;
    await sleep(200);
    if (tl.scrollLeft !== stop) errs.push('4028: the timeline kept scrolling after the release');
    if (!VE.sel || VE.sel.b <= VE.sel.a) errs.push('4028: the drag past the edge gave no selection ' + JSON.stringify(VE.sel));
    """)

    # 4029: cut bands and overlay bars take clicks; their edges resize.
    failed += vprobe('barclick', 'overlay bars and cut bands select on click, edges resize', r"""
    // 4029: clickable bars.
    const { addOverlay } = await import('./videoOverlays.js');
    const $ = (id) => document.getElementById(id);
    await addOverlay('frame'); await addOverlay('pixelate'); await sleep(150);
    const ovs = () => VE.ops.filter((o) => o.tool === 'overlay');
    if (ovs().length !== 2) { errs.push('4029: setup gave ' + ovs().length + ' overlays'); return; }
    // Widen both so the bars are clearly clickable, then deselect.
    VE.selOv = null; mod.renderRegions();
    const bars = () => [...document.querySelectorAll('#ve-regions .ve-ovbar')];
    if (bars().length !== 2) { errs.push('4029: ' + bars().length + ' overlay bars'); return; }
    const first = ovs()[0];
    const bar = bars().find((b) => b.title.indexOf(mod.overlayName(first)) === 0) || bars()[0];
    const br = bar.getBoundingClientRect();
    const hit = document.elementFromPoint(br.left + br.width / 2, br.top + br.height / 2);
    if (!hit || !hit.closest('.ve-ovbar')) errs.push('4029: a click on the bar centre would not reach the bar (' + (hit && hit.className) + ')');
    const reg = $('ve-regions');
    ptr('pointerdown', br.left + br.width / 2, br.top + br.height / 2, bar);
    ptr('pointerup', br.left + br.width / 2, br.top + br.height / 2, reg);
    await sleep(120);
    const barOfSel = () => bars().filter((b) => b.classList.contains('sel'));
    if (!VE.selOv) errs.push('4029: pressing an overlay bar selected nothing');
    if (barOfSel().length !== 1) errs.push('4029: ' + barOfSel().length + ' bars show as selected');
    if (!document.querySelector('#ve-ov-list .ve-ov-row.sel')) errs.push('4029: the matching list row is not selected');
    if (VE.sel) errs.push('4029: a bar click started a range selection');
    // Resize through the left edge: the start moves, the end stays, undo restores.
    const id = VE.selOv;
    const op0 = ovs().find((o) => o.id === id);
    const b2 = barOfSel()[0];
    const edge = b2.querySelector('.ve-bar-edge-a');
    if (!edge) { errs.push('4029: the selected bar has no start edge handle'); return; }
    const er = edge.getBoundingClientRect();
    const ex = er.left + 2, ey = er.top + er.height / 2;
    const hit2 = document.elementFromPoint(ex, ey);
    if (!hit2 || !hit2.classList.contains('ve-bar-edge')) errs.push('4029: the edge handle is covered by ' + (hit2 && hit2.className));
    const pxPerMs = $('ve-track').getBoundingClientRect().width / VE.dur;
    const dx = Math.round(40 / pxPerMs / 1000) * 1000 * pxPerMs;
    ptr('pointerdown', ex, ey, edge);
    ptr('pointermove', ex + dx, ey, reg);
    ptr('pointerup', ex + dx, ey, reg);
    await sleep(120);
    const op1 = ovs().find((o) => o.id === id);
    if (!op1 || op1.endMs !== op0.endMs || op1.startMs === op0.startMs) errs.push('4029: the edge drag gave ' + JSON.stringify([op0.startMs, op0.endMs]) + ' -> ' + JSON.stringify(op1 && [op1.startMs, op1.endMs]));
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', code: 'KeyZ', ctrlKey: true, bubbles: true, cancelable: true }));
    await sleep(120);
    const op2 = ovs().find((o) => o.id === id);
    if (!op2 || op2.startMs !== op0.startMs || op2.endMs !== op0.endMs) errs.push('4029: undo did not restore the overlay range');
    // A cut band selects its entry in the ops list.
    VE.sel = { a: 3000, b: 9000 }; mod.renderRegions(); $('ve-cut-add').click(); await sleep(100);
    const cut = document.querySelector('#ve-regions .ve-cut');
    if (!cut) { errs.push('4029: no cut band after adding a cut'); return; }
    VE.selOv = null; mod.renderRegions();
    const cr = document.querySelector('#ve-regions .ve-cut').getBoundingClientRect();
    const cutOp = VE.ops.find((o) => o.tool === 'cut');
    VE.playhead = 100;
    ptr('pointerdown', cr.left + cr.width / 2, cr.top + cr.height / 2, document.querySelector('#ve-regions .ve-cut'));
    ptr('pointerup', cr.left + cr.width / 2, cr.top + cr.height / 2, reg);
    await sleep(150);
    if (VE.sel) errs.push('4029: a cut band click started a range selection');
    if (Math.abs(VE.playhead - cutOp.startMs) > 50) errs.push('4029: a cut band click left the playhead at ' + VE.playhead + ' instead of the cut start ' + cutOp.startMs);
    """)

    # 4030: letter shortcuts follow the printed letter, the physical key on a non-Latin layout.
    failed += vprobe('keycode', 'shortcuts work on German and non-Latin layouts', r"""
    // 4030: letterCode dispatch.
    const $ = (id) => document.getElementById(id);
    if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
    VE.sel = null; mod.renderRegions();
    VE.playhead = 5000;
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ш', code: 'KeyI', bubbles: true, cancelable: true }));
    await sleep(60);
    if (!VE.sel) errs.push('4030: Mark in on a Cyrillic layout (code KeyI) did nothing');
    else if (VE.sel.a !== 5000) errs.push('4030: mark in set ' + JSON.stringify(VE.sel));
    VE.sel = { a: 2000, b: 4000 }; mod.renderRegions();
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'с', code: 'KeyC', bubbles: true, cancelable: true }));
    await sleep(80);
    if (!VE.ops.some((o) => o.tool === 'cut')) errs.push('4030: Cut on a Cyrillic layout (code KeyC) did nothing');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'я', code: 'KeyZ', ctrlKey: true, bubbles: true, cancelable: true }));
    await sleep(80);
    if (VE.ops.some((o) => o.tool === 'cut')) errs.push('4030: Ctrl+Z on a Cyrillic layout (code KeyZ) did not undo');
    // A Latin layout goes by the printed letter: on a German keyboard the Z key sits where a
    // US keyboard has Y (code KeyY), and Ctrl+Z there must undo, not redo.
    VE.sel = { a: 2000, b: 4000 }; mod.renderRegions();
    $('ve-cut-add').click();
    await sleep(80);
    if (!VE.ops.some((o) => o.tool === 'cut')) errs.push('4030: no cut to undo on the German layout');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', code: 'KeyY', ctrlKey: true, bubbles: true, cancelable: true }));
    await sleep(80);
    if (VE.ops.some((o) => o.tool === 'cut')) errs.push('4030: Ctrl+Z on a German layout (code KeyY) did not undo');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'y', code: 'KeyZ', ctrlKey: true, bubbles: true, cancelable: true }));
    await sleep(80);
    if (!VE.ops.some((o) => o.tool === 'cut')) errs.push('4030: Ctrl+Y on a German layout (code KeyZ) did not redo');
    """)

    # 4031: an overlay committed without text goes away, the preview shows the exported apostrophe.
    failed += vprobe('emptytext', 'empty text overlay is removed, bar titles name the text', r"""
    // 4031: text overlay edge cases.
    const { addOverlay } = await import('./videoOverlays.js');
    const texts = () => VE.ops.filter((o) => o.tool === 'overlay' && o.kind === 'text');
    const field = () => [...document.querySelectorAll('#ve-ov-editor input.modal-input')].find((i) => i.value === (texts()[0] ? texts()[0].text : '\u0000'));
    const fire = (el, v) => { el.value = v; el.dispatchEvent(new Event('change', { bubbles: true })); };
    await addOverlay('text'); await sleep(150);
    if (texts().length !== 1) { errs.push('4031: setup gave ' + texts().length + ' text overlays'); return; }
    let f = field();
    if (!f) { errs.push('4031: the text field was not found'); return; }
    fire(f, '');
    await sleep(150);
    if (texts().length !== 0) errs.push('4031: a fresh text overlay committed empty is still there');
    if (document.querySelector('#ve-ov-list .ve-ov-item')) errs.push('4031: the list still shows a row after the empty commit');
    if (document.querySelector('#ve-regions .ve-ovbar')) errs.push('4031: the timeline still shows a bar after the empty commit');
    mod.undo(); await sleep(120);
    mod.undo(); await sleep(120);
    // Existing text: an empty commit restores the old text instead.
    await addOverlay('text'); await sleep(150);
    f = field();
    fire(f, "it's a very long overlay line"); await sleep(150);
    let op = texts()[0];
    if (!op || op.text !== "it's a very long overlay line") { errs.push('4031: the text edit gave ' + JSON.stringify(op && op.text)); return; }
    const bar = document.querySelector('#ve-regions .ve-ovbar');
    if (!bar || bar.title.indexOf("it's a very long ove") < 0 || bar.title.indexOf("it's a very long overl") >= 0) errs.push('4031: the bar title is "' + (bar && bar.title) + '"');
    const rowText = document.querySelector('#ve-ov-list .ve-ov-item').textContent;
    if (rowText.indexOf("it's a very long ove") < 0 || rowText.indexOf("very long overlay") >= 0) errs.push('4031: the list row reads "' + rowText + '"');
    const live = document.querySelector('.ve-live-text');
    if (live && live.textContent.indexOf('’') < 0) errs.push('4031: the preview text keeps the plain apostrophe: ' + live.textContent);
    if (!live) errs.push('4031: no live text element to check the apostrophe');
    f = field();
    fire(f, ''); await sleep(150);
    op = texts()[0];
    if (!op || op.text !== "it's a very long overlay line") errs.push('4031: an empty commit on an edited overlay changed it to ' + JSON.stringify(op && op.text));
    f = field();
    if (!f || f.value !== "it's a very long overlay line") errs.push('4031: the field did not get the old text back');
    """)

    # 4032: a picker that answers after another recording loaded adds nothing.
    failed += vprobe('stalepick', 'a late file picker answer is ignored after a reload', r"""
    // 4032: stale pick.
    const { addOverlay } = await import('./videoOverlays.js');
    const count = () => VE.ops.filter((o) => o.tool === 'overlay').length;
    window.__STUB_DELAY_MS__ = { pick_file_path: 300 };
    const p = addOverlay('image');
    await sleep(60);
    VE.loadGen += 1;
    await p;
    await sleep(100);
    if (count() !== 0) errs.push('4032: a stale image pick added ' + count() + ' overlay(s)');
    // The same pick without a reload in between still adds the image.
    const p2 = addOverlay('image');
    await p2;
    await sleep(150);
    if (count() !== 1) errs.push('4032: a current image pick added ' + count() + ' overlays');
    window.__STUB_DELAY_MS__ = {};
    """)

    # 4040: a saved default export scale is the starting state of every loaded source, not an edit.
    failed += vprobe('defscale', 'a saved default scale leaves the editor clean and applies to each source', r"""
    // 4040: default export scale.
    const scaleOps = () => VE.ops.filter((o) => o.tool === 'scale');
    if (scaleOps().length !== 1) errs.push('4040: the saved default scale was not applied (' + scaleOps().length + ' scale ops)');
    if (VE.dirty) errs.push('4040: applying the saved default marked the editor as edited');
    if (!document.getElementById('ve-undo').disabled) errs.push('4040: Undo is enabled for the saved default scale');
    const { loadRecording } = await import('./videoLoad.js');
    await loadRecording('C:/Temp/second.mp4', '', '');
    await sleep(300);
    if (scaleOps().length !== 1) errs.push('4040: a second recording got ' + scaleOps().length + ' scale ops, want the default');
    if (VE.dirty) errs.push('4040: the second recording starts out edited');
    """, pre='<script>window.__SEED_UI_TEXTS__ = {"videoExportScale": "720"};</script>\n')

    # 4041: a preset switches the format programmatically; a typed full destination follows its extension.
    failed += vprobe('presetext', 'a preset changes the extension of a typed destination', r"""
    // 4041: preset vs destination extension.
    const dest = document.getElementById('ve-export-dest');
    dest.value = 'D:/out/clip.mp4';
    dest.dispatchEvent(new Event('change', { bubbles: true }));
    document.getElementById('ve-preset-gif').click();
    await sleep(100);
    if (!/clip[.]gif$/.test(VE.destOverride || '')) errs.push('4041: after the GIF preset the destination is ' + VE.destOverride);
    document.getElementById('ve-preset-same').click();
    await sleep(100);
    if (!/clip[.]mp4$/.test(VE.destOverride || '')) errs.push('4041: after the same-quality preset the destination is ' + VE.destOverride);
    """)

    # 4042: switching fade off and on keeps a deliberate 0 on one side.
    failed += vprobe('fadezero', 'a fade side set to 0 stays 0 when fade is switched on again', r"""
    // 4042: fade zero.
    const on = document.getElementById('ve-fade-on');
    const fin = document.getElementById('ve-fade-in');
    const fout = document.getElementById('ve-fade-out');
    const fire = (el) => el.dispatchEvent(new Event('change', { bubbles: true }));
    on.checked = true; fire(on);
    fin.value = '0'; fire(fin);
    fout.value = '1000'; fire(fout);
    on.checked = false; fire(on);
    on.checked = true; fire(on);
    const fade = VE.ops.find((o) => o.tool === 'fade');
    if (!fade || fade.inMs !== 0 || fade.outMs !== 1000) errs.push('4042: fade came back as ' + JSON.stringify(fade));
    fin.value = ''; on.checked = false; fire(on); on.checked = true; fire(on);
    const again = VE.ops.find((o) => o.tool === 'fade');
    if (!again || again.inMs <= 0) errs.push('4042: an empty field should fall back to the default, got ' + JSON.stringify(again));
    """)

    # 4043: Escape in an edited field abandons the text without committing anything.
    failed += vprobe('escfield', 'Escape in an edited field adds no undo step and leaves the editor clean', r"""
    // 4043: Escape restore.
    const w = document.getElementById('ve-scale-w');
    w.value = '320';
    w.dispatchEvent(new Event('change', { bubbles: true }));
    if (!VE.ops.some((o) => o.tool === 'scale')) errs.push('4043: fixture: no scale op');
    VE.dirty = false;
    const before = JSON.stringify(VE.ops);
    const redoBefore = VE.redo.length;
    w.focus();
    const shown = w.value;
    w.value = '321';
    w.dispatchEvent(new Event('input', { bubbles: true }));
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true, cancelable: true }));
    await sleep(100);
    if (w.value !== shown) errs.push('4043: the field kept the abandoned text: ' + w.value);
    if (JSON.stringify(VE.ops) !== before) errs.push('4043: Escape changed the operations: ' + JSON.stringify(VE.ops));
    if (VE.dirty) errs.push('4043: Escape marked the editor as edited');
    if (VE.redo.length !== redoBefore) errs.push('4043: Escape changed the redo stack');
    """)

    # 4044: after a checkbox was clicked, Ctrl+Z still undoes; Space on it stays the checkbox's own.
    failed += vprobe('boxkeys', 'editor shortcuts work while a checkbox has the focus', r"""
    // 4044: shortcuts with a checkbox focused.
    const w = document.getElementById('ve-scale-w');
    w.value = '320';
    w.dispatchEvent(new Event('change', { bubbles: true }));
    if (!VE.ops.some((o) => o.tool === 'scale')) errs.push('4044: fixture: no scale op');
    const box = document.getElementById('ve-crop-on');
    box.focus();
    if (document.activeElement !== box) errs.push('4044: fixture: the checkbox took no focus');
    const space = new KeyboardEvent('keydown', { key: ' ', code: 'Space', bubbles: true, cancelable: true });
    box.dispatchEvent(space);
    if (space.defaultPrevented) errs.push('4044: Space on a focused checkbox was taken from it');
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', code: 'KeyZ', ctrlKey: true, bubbles: true, cancelable: true }));
    await sleep(60);
    if (VE.ops.some((o) => o.tool === 'scale')) errs.push('4044: Ctrl+Z did nothing with a checkbox focused');
    """)

    # 4045: undo and delete wait while a drag that commits on release is running.
    failed += vprobe('dragundo', 'undo and Delete are ignored during an edit drag', r"""
    // 4045: a rect drag in progress keeps its op.
    const w = document.getElementById('ve-scale-w');
    w.value = '320';
    w.dispatchEvent(new Event('change', { bubbles: true }));
    if (!VE.ops.some((o) => o.tool === 'scale')) errs.push('4045: fixture: no scale op');
    VE.drag = { kind: 'rect' };
    const press = (init) => document.dispatchEvent(new KeyboardEvent('keydown', Object.assign({ bubbles: true, cancelable: true }, init)));
    press({ key: 'z', code: 'KeyZ', ctrlKey: true });
    await sleep(40);
    if (!VE.ops.some((o) => o.tool === 'scale')) errs.push('4045: Ctrl+Z during a drag removed the op');
    VE.drag = null;
    press({ key: 'z', code: 'KeyZ', ctrlKey: true });
    await sleep(40);
    if (VE.ops.some((o) => o.tool === 'scale')) errs.push('4045: fixture: Ctrl+Z without a drag did nothing');
    VE.drag = { kind: 'rect' };
    press({ key: 'y', code: 'KeyY', ctrlKey: true });
    await sleep(40);
    if (VE.ops.some((o) => o.tool === 'scale')) errs.push('4045: Ctrl+Y during a drag redid the op');
    VE.drag = null;
    """)

    # 4046: undo never steps back past the floor through a replaced locked op.
    failed += vprobe('floorprev', 'undo stops at an op that was below the undo floor', r"""
    // 4046: a trim below the floor, edited once, undone twice.
    const trim = { tool: 'trim', startMs: 1000, endMs: 5000 };
    VE.ops = [trim];
    VE.redo = [];
    VE.floor = 1;
    mod.pushReplacing((o) => o.tool === 'trim', { tool: 'trim', startMs: 2000, endMs: 5000 });
    if (VE.ops.length !== 1 || VE.ops[0].startMs !== 2000) errs.push('4046: fixture: the replacement is not the only op');
    mod.undo();
    if (VE.ops.length !== 1 || VE.ops[0].startMs !== 1000) errs.push('4046: the first undo did not bring the old trim back: ' + JSON.stringify(VE.ops));
    mod.undo();
    if (VE.ops.length !== 1) errs.push('4046: a second undo removed the locked trim: ' + JSON.stringify(VE.ops));
    mod.redo();
    if (VE.ops.length !== 1 || VE.ops[0].startMs !== 2000) errs.push('4046: redo did not restore the edited trim: ' + JSON.stringify(VE.ops));
    mod.undo();
    if (VE.ops[0].startMs !== 1000) errs.push('4046: undo after redo did not step back to the old trim');
    """)

    # 4047: a video overlay that plays once is gone from the preview after its footage ends.
    failed += vprobe('ovspent', 'a spent video overlay is hidden in the preview', r"""
    const { renderOverlayLive } = await import('./videoPreview.js');
    const op = { tool: 'overlay', id: 'ov-spent', kind: 'video', z: 1, startMs: 0, endMs: 10000, path: 'C:/Temp/x.mp4',
      rect: { x: 10, y: 10, w: 100, h: 60 }, opacity: 100, volume: 0, loop: false, hasAudio: false, videoDurationMs: 2000 };
    VE.ops = [op];
    VE.playhead = 1000;
    renderOverlayLive();
    const el = VE.liveEls.get('ov-spent');
    if (!el || el.hidden) errs.push('4047: fixture: the overlay is not shown inside its footage');
    VE.playhead = 5000;
    renderOverlayLive();
    if (!VE.liveEls.get('ov-spent').hidden) errs.push('4047: the overlay stays on screen after its footage ended');
    op.loop = true;
    renderOverlayLive();
    if (VE.liveEls.get('ov-spent').hidden) errs.push('4047: a looping overlay was hidden');
    """)

    # 4048: opening the camera take of the recording that is already open adds its overlay.
    failed += vprobe('camsame', 'the camera overlay is added to an already open recording', r"""
    const before = VE.ops.filter((o) => o.tool === 'overlay' && o.kind === 'video').length;
    window.__FIRE__('video-editor-load', { path: VE.src, origin_dir: '', overlay_path: 'C:/Recordings/cam-take.mp4' });
    await until(() => VE.ops.filter((o) => o.tool === 'overlay' && o.kind === 'video').length > before, 60);
    const added = VE.ops.filter((o) => o.tool === 'overlay' && o.kind === 'video' && o.path === 'C:/Recordings/cam-take.mp4');
    if (added.length !== 1) errs.push('4048: ' + added.length + ' camera overlays after the same-source load');
    window.__FIRE__('video-editor-load', { path: VE.src, origin_dir: '', overlay_path: 'C:/Recordings/cam-take.mp4' });
    await sleep(150);
    if (VE.ops.filter((o) => o.kind === 'video' && o.path === 'C:/Recordings/cam-take.mp4').length !== 1) errs.push('4048: a repeated load added the camera overlay twice');
    """)

    # 4049: a text overlay with a plate starts one padding up and left of its anchor, like the export.
    failed += vprobe('platepad', 'a plate text overlay is shifted by its padding', r"""
    const { renderOverlayLive, overlayAt } = await import('./videoPreview.js');
    const base = { tool: 'overlay', kind: 'text', z: 1, startMs: 0, endMs: 10000, x: 100, y: 80, fontPx: 48, text: 'Hi', font: 'segoeui', color: '#ffffff' };
    const plated = { ...base, id: 'ov-plate', back: 'plate' };
    const bare = { ...base, id: 'ov-bare', back: 'none' };
    VE.ops = [plated, bare];
    VE.playhead = 1000;
    renderOverlayLive();
    const a = VE.liveEls.get('ov-plate'), b = VE.liveEls.get('ov-bare');
    if (!a || !b) { errs.push('4049: fixture: overlays not rendered'); }
    else {
      const pad = 12 * parseFloat(a.style.fontSize) / 48;
      const dl = parseFloat(b.style.left) - parseFloat(a.style.left);
      const dt = parseFloat(b.style.top) - parseFloat(a.style.top);
      if (Math.abs(dt - pad) > 0.5) errs.push('4049: the plate top is ' + dt + 'px above the bare text, want ' + pad);
      if (Math.abs(dl - pad) > 0.5) errs.push('4049: the plate left is ' + dl + 'px beside the bare text, want ' + pad);
    }
    const hit = overlayAt({ x: 95, y: 75 }, 0);
    if (!hit || hit.id !== 'ov-plate') errs.push('4049: a click on the plate padding does not pick the overlay');
    """)

    # The help dialog: F1 opens it, a section click swaps the text, the last section lists the registry.
    failed += vprobe('help', 'F1 opens the help, sections switch, shortcut list is complete', r"""
    const $ = (id) => document.getElementById(id);
    const { SHORTCUTS } = await import('./shortcuts.js');
    const modal = $('shortcuts-modal');
    if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
    if (!modal.classList.contains('hidden')) errs.push('help: the dialog starts open');
    if (!/\(F1\)$/.test($('ve-shortcuts').title)) errs.push('help: the button title does not end in (F1): ' + $('ve-shortcuts').title);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'F1', code: 'F1', bubbles: true, cancelable: true }));
    await sleep(60);
    if (modal.classList.contains('hidden')) errs.push('help: F1 did not open the dialog');
    const tabs = [...document.querySelectorAll('#ve-help-nav .ve-help-tab')];
    if (tabs.length !== 6) errs.push('help: ' + tabs.length + ' sections, want 6');
    if (tabs[tabs.length - 1].dataset.help !== 'keys') errs.push('help: the shortcut list is not the last section');
    const heading = () => { const h = document.querySelector('#shortcuts-modal-list .ve-help-h'); return h ? h.textContent : ''; };
    const first = heading();
    if (!first || /^veHelp/.test(first)) errs.push('help: first section has no heading: ' + first);
    if (document.querySelectorAll('#shortcuts-modal-list .ve-help-p').length < 3) errs.push('help: the first section shows fewer than three paragraphs');
    if (document.querySelectorAll('#shortcuts-modal-list .help-sketch svg').length !== 1) errs.push('help: the first section does not hold exactly one sketch');
    if (document.activeElement !== tabs[0]) errs.push('help: the first section button does not hold the focus');
    document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', code: 'ArrowDown', bubbles: true, cancelable: true }));
    await sleep(40);
    if (!tabs[1].classList.contains('active') || heading() === first) errs.push('help: ArrowDown did not move to the next section');
    tabs[3].click(); await sleep(40);
    if (tabs[3].getAttribute('aria-selected') !== 'true' || tabs[1].getAttribute('aria-selected') !== 'false') errs.push('help: aria-selected does not follow the click');
    if (!document.querySelector('#shortcuts-modal-list .ve-help-p')) errs.push('help: the overlays section has no text');
    if (document.querySelector('#shortcuts-modal-list .help-sketch')) errs.push('help: the overlays section shows a sketch');
    tabs[1].click(); await sleep(40);
    if (document.querySelectorAll('#shortcuts-modal-list .help-sketch svg').length !== 1) errs.push('help: the cut section does not hold exactly one sketch');
    tabs[5].click(); await sleep(40);
    const want = new Set(SHORTCUTS.filter((e) => e.scopes.includes('videoEditor') && !(e.action.endsWith('Alt') && (SHORTCUTS.find((s) => s.action === e.action.slice(0, -3)) || {}).descKey === e.descKey)).map((e) => e.descKey)).size;
    const rows = document.querySelectorAll('#shortcuts-modal-list .shortcuts-row');
    if (rows.length !== want || want < 15) errs.push('help: shortcut section has ' + rows.length + ' rows, registry has ' + want);
    const keysOf = [...rows].map((r) => r.querySelector('.shortcuts-row-keys').textContent);
    if (keysOf.indexOf('F1') < 0) errs.push('help: the list does not show F1');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'F1', code: 'F1', bubbles: true, cancelable: true }));
    await sleep(60);
    if (!modal.classList.contains('hidden')) errs.push('help: a second F1 did not close the dialog');
    $('ve-shortcuts').click(); await sleep(60);
    if (!tabs[0].classList.contains('active')) errs.push('help: reopening does not start at the first section');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true, cancelable: true }));
    await sleep(60);
    if (!modal.classList.contains('hidden')) errs.push('help: Escape did not close the dialog');
    """)

    # A bar shrunk to the minimum length keeps both edges draggable, and its body still only selects.
    failed += vprobe('tinybars', 'a bar narrower than 14 px keeps both edge grips', r"""
    // 90-tinybars:
    const { addOverlay } = await import('./videoOverlays.js');
    const $ = (id) => document.getElementById(id);
    const reg = $('ve-regions');
    const mid = Math.round(VE.dur / 2);
    const pxPerMs = () => $('ve-track').getBoundingClientRect().width / VE.dur;
    const rangeOf = (op) => [op.startMs, op.endMs];
    const exercise = async (label, selector, getOp, reset) => {
      for (const edge of ['a', 'b']) {
        reset();
        const bar = document.querySelector(selector);
        if (!bar) { errs.push('90-tinybars: ' + label + ': no bar'); return; }
        const w = bar.getBoundingClientRect().width;
        if (w >= 14) errs.push('90-tinybars: ' + label + ': the setup bar is ' + w + ' px wide, not narrow');
        const grip = bar.querySelector('.ve-bar-edge-' + edge);
        if (!grip) { errs.push('90-tinybars: ' + label + ': the narrow bar has no ' + edge + ' grip'); continue; }
        const gr = grip.getBoundingClientRect();
        const gx = gr.left + gr.width / 2, gy = gr.top + gr.height / 2;
        const hit = document.elementFromPoint(gx, gy);
        if (hit !== grip) errs.push('90-tinybars: ' + label + ': the ' + edge + ' grip is covered by ' + (hit && hit.className));
        const before = rangeOf(getOp());
        const dx = edge === 'a' ? -60 : 60;
        ptr('pointerdown', gx, gy, grip);
        ptr('pointermove', gx + dx, gy, reg);
        ptr('pointerup', gx + dx, gy, reg);
        await sleep(80);
        const after = rangeOf(getOp());
        const moved = Math.abs(after[edge === 'a' ? 0 : 1] - before[edge === 'a' ? 0 : 1]);
        const fixed = after[edge === 'a' ? 1 : 0] === before[edge === 'a' ? 1 : 0];
        if (moved < 30 / pxPerMs() || !fixed) errs.push('90-tinybars: ' + label + ': dragging the ' + edge + ' grip gave ' + JSON.stringify(before) + ' -> ' + JSON.stringify(after));
      }
      // The body of the bar selects and never moves it.
      reset();
      const bar = document.querySelector(selector);
      const br = bar.getBoundingClientRect();
      const cx = br.left + br.width / 2, cy = br.top + br.height / 2;
      const before = rangeOf(getOp());
      ptr('pointerdown', cx, cy, bar);
      ptr('pointermove', cx + 60, cy, reg);
      ptr('pointerup', cx + 60, cy, reg);
      await sleep(80);
      if (JSON.stringify(rangeOf(getOp())) !== JSON.stringify(before)) errs.push('90-tinybars: ' + label + ': a body drag moved the bar');
    };
    await addOverlay('frame'); await sleep(100);
    const ov = () => VE.ops.find((o) => o.tool === 'overlay');
    const resetOv = () => { const o = ov(); o.startMs = mid; o.endMs = mid + 100; VE.selOv = null; mod.renderRegions(); };
    await exercise('overlay', '#ve-regions .ve-ovbar', ov, resetOv);
    VE.ops = VE.ops.filter((o) => o.tool !== 'overlay'); mod.renderRegions();
    VE.sel = { a: mid, b: mid + 100 }; mod.renderRegions(); $('ve-cut-add').click(); await sleep(100);
    const cutOp = () => VE.ops.find((o) => o.tool === 'cut');
    const resetCut = () => { const c = cutOp(); c.startMs = mid; c.endMs = mid + 100; VE.sel = null; mod.renderRegions(); };
    await exercise('cut', '#ve-regions .ve-cut', cutOp, resetCut);
    """)

    # The image overlay only takes a picture: an other file typed into the dialog adds nothing.
    failed += vprobe('imgcheck', 'the image overlay add refuses a file that is not a picture', r"""
    // 90-imgcheck:
    const { addOverlay } = await import('./videoOverlays.js');
    const toastEl = document.getElementById('ve-toast');
    const ovCount = () => VE.ops.filter((o) => o.tool === 'overlay').length;
    const tryAdd = async (path) => {
      window.__PICK_FILE_PATH__ = path;
      toastEl.classList.add('hidden'); toastEl.textContent = '';
      const before = ovCount();
      await addOverlay('image'); await sleep(250);
      return { added: ovCount() - before, toast: toastEl.classList.contains('hidden') ? '' : toastEl.textContent };
    };
    const bad = await tryAdd('C:/Videos/clip.mp4');
    if (bad.added !== 0) errs.push('90-imgcheck: an .mp4 name made an image overlay');
    if (bad.toast !== 'This file is not a picture.') errs.push('90-imgcheck: the .mp4 name shows the toast "' + bad.toast + '"');
    const broken = await tryAdd('C:/Pictures/broken.png');
    if (broken.added !== 0) errs.push('90-imgcheck: a .png name that does not load as a picture made an overlay');
    if (broken.toast !== 'This file is not a picture.') errs.push('90-imgcheck: the unloadable .png shows the toast "' + broken.toast + '"');
    const good = await tryAdd('C:/Pictures/ps-smoke-badge.png');
    if (good.added !== 1) errs.push('90-imgcheck: a real picture added ' + good.added + ' overlays');
    if (good.toast) errs.push('90-imgcheck: a real picture shows the toast "' + good.toast + '"');
    """)

    # A name that would make the file name longer than 200 characters is refused inline.
    failed += vprobe('namelen', 'an over-long export name shows its own hint and blocks Export', r"""
    // 90-namelen:
    const $ = (id) => document.getElementById(id);
    const nameInput = $('ve-export-name'), tooLong = $('ve-export-name-long'), invalid = $('ve-export-name-hint');
    const type = async (v) => { nameInput.value = v; nameInput.dispatchEvent(new Event('input')); await sleep(40); };
    if (!tooLong) { errs.push('90-namelen: there is no too-long hint element'); return; }
    await type('x'.repeat(196));
    if (!tooLong.classList.contains('hidden') || $('ve-export-start').disabled || nameInput.classList.contains('invalid')) errs.push('90-namelen: a name of exactly 200 with its extension is refused');
    await type('x'.repeat(300));
    if (tooLong.classList.contains('hidden')) errs.push('90-namelen: a 300 character name shows no hint');
    if (!invalid.classList.contains('hidden')) errs.push('90-namelen: a 300 character name shows the bad-character hint too');
    if (!$('ve-export-start').disabled) errs.push('90-namelen: Export stays enabled for a 300 character name');
    if (!nameInput.classList.contains('invalid')) errs.push('90-namelen: the field is not marked invalid');
    if (!/200/.test(tooLong.textContent) || /^veExport/.test(tooLong.textContent.trim())) errs.push('90-namelen: the hint text is "' + tooLong.textContent + '"');
    await type('a/' + 'x'.repeat(300));
    if (invalid.classList.contains('hidden') || !tooLong.classList.contains('hidden')) errs.push('90-namelen: bad characters must show only the bad-character hint');
    await type('clip');
    if (!tooLong.classList.contains('hidden') || $('ve-export-start').disabled) errs.push('90-namelen: a short name is still refused');
    """)

    # The Original badge never moves the button: its space stays reserved while it is hidden.
    for size in ("1130,860", "1000,700", "940,640", "780,640"):
        failed += vprobe('origbadge' + size[:3], 'the Original badge does not shift its button (' + size + ')', r"""
    // 90-badge:
    const $ = (id) => document.getElementById(id);
    const btn = $('ve-original'), badge = $('ve-original-badge');
    const x0 = btn.getBoundingClientRect().left, y0 = btn.getBoundingClientRect().top;
    btn.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerId: 4 }));
    btn.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerId: 4 }));
    await sleep(60);
    const bb = badge.getBoundingClientRect();
    if (getComputedStyle(badge).visibility === 'hidden' || bb.width < 10) errs.push('90-badge: not visible while the original is locked on');
    const r1 = btn.getBoundingClientRect();
    if (Math.abs(r1.left - x0) > 0.5 || Math.abs(r1.top - y0) > 0.5) errs.push('90-badge: the button moved from ' + x0 + ',' + y0 + ' to ' + r1.left + ',' + r1.top);
    if (bb.right > r1.left + 0.5 && bb.left < r1.right) errs.push('90-badge: overlaps the button');
    const hit = document.elementFromPoint(x0 + 4, y0 + 4);
    if (!hit || hit.closest('#ve-original') !== btn) errs.push('90-badge: the old button spot is covered by ' + (hit && (hit.id || hit.className)));
    btn.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerId: 4 }));
    btn.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerId: 4 }));
    await sleep(60);
    if (btn.classList.contains('active')) errs.push('90-badge: a second click did not unlock the original');
    """, size=size)
    return failed

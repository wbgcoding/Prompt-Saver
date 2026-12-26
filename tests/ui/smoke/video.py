"""Video editor suite: the two-size boots, the restore-dialog pair, the scale presets, the
superseded restore and the seeded expert values."""
import json
import re
import shutil

from .harness import REPO, unescape, run_chrome
from .video_probe_boot import VIDEO_PROBE_BOOT
from .video_probe_edit import VIDEO_PROBE_EDIT
from .video_probe_export import VIDEO_PROBE_EXPORT


# The same editor booted in German (the longest labels) at the two narrow sizes, for the
# layout probes that depend on label length.
VIDEO_DE_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn, tries) => {
    for (let i = 0; i < (tries || 60) && !fn(); i++) await sleep(50);
    return fn();
  };
  try {
    await until(() => {
      const opsHint = document.querySelector('#ve-ops-list p');
      return document.getElementById('ve-stage-msg').classList.contains('hidden') &&
        document.querySelectorAll('#ve-filmstrip .ve-thumb').length > 0 &&
        !!opsHint && opsHint.textContent && opsHint.textContent !== 'veOpsEmpty';
    }, 300);
    if (document.getElementById('ve-tab-edit').textContent.trim() === 'Edit') {
      errs.push('the German boot still shows English labels');
    }
    // The volume sliders' screen-reader value is set before the texts load; it must be
    // redone once they arrive instead of keeping the raw key.
    for (const id of ['ve-vol-sys', 've-vol-mic']) {
      const vt = document.getElementById(id).getAttribute('aria-valuetext') || '';
      if (!/Prozent/.test(vt)) errs.push(id + ' aria-valuetext is not translated: ' + vt);
    }
    // 934: the tool row groups its buttons so none wraps alone, Fit is an icon
    // and Save frame sits in the transport row beside the frame number.
    {
      const tools = document.querySelector('.ve-tools');
      const groups = [...tools.querySelectorAll('.ve-tool-group')];
      if (groups.length !== 3) errs.push('934: expected 3 tool groups, found ' + groups.length);
      // Side by side the tool row only has the width left of the side panel and may wrap
      // between its groups (checked below); in the stacked layout it has the full width.
      if (window.innerWidth >= 880 && window.innerWidth <= 900 && tools.getBoundingClientRect().height > 46) {
        errs.push('934: the tool row wraps onto a second line (' + tools.getBoundingClientRect().height.toFixed(0) + 'px)');
      }
      for (const g of groups) {
        const mids = [...g.children].map((c) => c.getBoundingClientRect()).filter((r) => r.height > 0).map((r) => r.top + r.height / 2);
        if (Math.max(...mids) - Math.min(...mids) > 2) errs.push('934: a tool group breaks across lines');
      }
      if (!document.querySelector('.ve-transport #ve-still')) errs.push('934: Save frame is not in the transport row');
      const trimStartDe = document.querySelector('span[data-i18n="veTrimStart"]');
      const trimEndDe = document.querySelector('span[data-i18n="veTrimEnd"]');
      if (!trimStartDe || trimStartDe.textContent !== 'Videoanfang') errs.push('934: the German trim start label reads ' + JSON.stringify(trimStartDe && trimStartDe.textContent));
      if (!trimEndDe || trimEndDe.textContent !== 'Videoende') errs.push('934: the German trim end label reads ' + JSON.stringify(trimEndDe && trimEndDe.textContent));
      const fit = document.getElementById('ve-zoom-fit');
      if (!fit.classList.contains('icon-btn') || fit.textContent.trim() !== '') errs.push('934: Fit is not an icon-only button');
      document.getElementById('ve-zoom-in').click();
      await sleep(60);
      if (document.getElementById('ve-zoom-val').textContent === '100%') errs.push('934: zooming in did not change the zoom value');
      fit.click();
      await sleep(60);
      if (document.getElementById('ve-zoom-val').textContent !== '100%') {
        errs.push('934: Fit did not return the zoom to 100% (' + document.getElementById('ve-zoom-val').textContent + ')');
      }
      // gfzoom: a clip so long that Fit lands below one pixel per second still reads 100% at Fit
      {
        const { VE: veZ } = await import('./videoCore.js');
        const keptDur = veZ.dur;
        veZ.dur = 20 * 60 * 1000;
        fit.click();
        await sleep(60);
        const longFit = document.getElementById('ve-zoom-val').textContent;
        veZ.dur = keptDur;
        fit.click();
        await sleep(60);
        if (longFit !== '100%') errs.push('gfzoom: Fit on a 20 minute clip reads ' + longFit + ', expected 100%');
      }
    }
    // 936: the clip start and end fields are compact and sit on one line.
    {
      const a = document.getElementById('ve-trim-start-val').getBoundingClientRect();
      const b = document.getElementById('ve-trim-end-val').getBoundingClientRect();
      if (a.width > 160) errs.push('936: the clip start field is ' + a.width.toFixed(0) + 'px wide');
      if (Math.abs(a.top - b.top) > 2) errs.push('936: the clip start and end fields are not on one line');
    }
    // 994-de: no page or main-area scroll at the side-by-side minimum in German either.
    if (window.innerWidth > 900) {
      const doc = document.documentElement;
      const main = document.querySelector('.ve-main');
      if (doc.scrollHeight !== window.innerHeight) errs.push('994: the German page scrolls (' + doc.scrollHeight + ' vs ' + window.innerHeight + ')');
      if (main.scrollHeight !== main.clientHeight) errs.push('994: the German main area scrolls (' + main.scrollHeight + ' vs ' + main.clientHeight + ')');
    }
    if (window.innerWidth > 920) errs.push('the German boot did not get its exact window size: ' + window.innerWidth);
    // 940: once the theme colour transitions are settled, the editor shows its
    // real theme at the narrow size (no faded surface): the body takes the theme
    // background and an inactive tab keeps a readable text contrast. A headless
    // boot freezes those transitions part way, so they are switched off first.
    {
      const noFade = document.createElement('style');
      noFade.textContent = '*, *::before, *::after { transition: none !important; animation: none !important; }';
      document.head.appendChild(noFade);
      await sleep(50);
      const nums = (c) => c.match(/[0-9.]+/g).map(Number);
      const lum = (rgb) => { const v = rgb.map((x) => { x /= 255; return x <= 0.03928 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4); }); return 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]; };
      const over = (fg, bg) => { const a = fg.length > 3 ? fg[3] : 1; return [0, 1, 2].map((i) => fg[i] * a + bg[i] * (1 - a)); };
      const probeEl = document.createElement('div');
      probeEl.style.background = 'var(--bg)';
      document.body.appendChild(probeEl);
      const token = getComputedStyle(probeEl).backgroundColor;
      probeEl.remove();
      const bodyBg = getComputedStyle(document.body).backgroundColor;
      if (bodyBg !== token) errs.push('940: the body background ' + bodyBg + ' is not the theme background ' + token);
      const tab = document.getElementById('ve-tab-overlays');
      const tcs = getComputedStyle(tab);
      const bg = over(nums(tcs.backgroundColor), nums(bodyBg));
      const text = over(nums(tcs.color), bg);
      const hi = Math.max(lum(bg), lum(text)), lo = Math.min(lum(bg), lum(text));
      const ratio = (hi + 0.05) / (lo + 0.05);
      if (ratio < 4.5) errs.push('940: the inactive Overlays tab text has a contrast of only ' + ratio.toFixed(2));
    }
    // DE-PROBES
  } catch (e) { errs.push('probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# The video editor probe, joined from the three pieces (one script, split at statement boundaries).
VIDEO_PROBE = VIDEO_PROBE_BOOT + VIDEO_PROBE_EDIT + VIDEO_PROBE_EXPORT


# 385: the remembered-unfinished-edit restore dialog, both answers. A saved
# edit_state fixture (two ops: trim + fade, matching the exact shapes
# loadRecording's own trim/fade handlers push) is planted before boot, so
# checkEditState() finds it on the very first load and opens the dialog --
# same "own boot each time" reasoning as SEAL_PROBE, since the dialog only
# ever opens during the initial loadRecording() pass.
EDIT_STATE_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const action = window.__EDIT_STATE_RESTORE_ACTION__;
  const which = action + ': ';
  const until = async (fn, tries) => {
    for (let i = 0; i < (tries || 100) && !fn(); i++) await sleep(50);
    return fn();
  };
  try {
    const overlay = document.getElementById('confirm-modal');
    // The dialog only opens once loadRecording's own probe/mux/texts-ready
    // chain has fully settled -- generous relative to the default 5s used
    // elsewhere in this file (still well inside the page's 30s virtual-time
    // budget), since a shorter budget here measurably flaked under load.
    const shown = await until(() => overlay && !overlay.classList.contains('hidden'), 300);
    if (!shown) {
      errs.push(which + 'the restore dialog never opened although a saved edit state was planted');
    } else {
      const title = document.getElementById('confirm-title').textContent.trim();
      const msg = document.getElementById('confirm-msg').textContent.trim();
      if (!title || /^editStateRestore/.test(title)) errs.push(which + 'the dialog title is empty or a raw i18n key: ' + title);
      if (!msg.includes('(3)')) errs.push(which + 'the dialog message does not count the saved ops and audio: ' + msg);
      const okBtn = document.getElementById('confirm-ok');
      const cancelBtn = document.getElementById('confirm-cancel');
      const altBtn = document.getElementById('confirm-alt');
      if (!okBtn.textContent.trim() || !cancelBtn.textContent.trim() || altBtn.classList.contains('hidden') || !altBtn.textContent.trim()) {
        errs.push(which + 'the dialog buttons carry no label');
      }
      // "discard" is the explicit start-fresh button; "later" is a click on the dimmed background,
      // which must keep the saved state (a stray click beside the dialog is not an answer).
      if (action === 'continue') okBtn.click();
      else if (action === 'discard') document.getElementById('confirm-alt').click();
      else overlay.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
      await sleep(200);
      if (!overlay.classList.contains('hidden')) errs.push(which + 'the dialog did not close after the answer');
      const opRows = document.querySelectorAll('#ve-ops-list .ve-op-row').length;
      const micMuted = document.getElementById('ve-mute-mic').getAttribute('aria-pressed');
      if (micMuted !== (action === 'continue' ? 'false' : 'true')) errs.push(which + 'the microphone is muted=' + micMuted + ' after the answer');
      if (action === 'continue') {
        if (opRows !== 2) errs.push(which + 'continuing did not restore the saved ops onto the timeline: ' + opRows + ' rows');
        if (window.__EDIT_STATE_DISCARDED__) errs.push(which + 'continuing must not also discard the saved edit state');
      } else if (action === 'later') {
        if (opRows !== 0) errs.push(which + 'dismissing left restored ops on the timeline: ' + opRows + ' rows');
        if (window.__EDIT_STATE_DISCARDED__) errs.push(which + 'a dismissed restore question discarded the saved edit state');
      } else {
        if (opRows !== 0) errs.push(which + 'starting fresh left restored ops on the timeline: ' + opRows + ' rows');
        const d = window.__EDIT_STATE_DISCARDED__;
        if (!d || d.kind !== 'video' || !d.target) errs.push(which + 'starting fresh did not tell the backend to discard the saved edit state');
      }
    }
  } catch (e) { errs.push(which + 'probe: ' + e.message); }
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 873: closing the editor and choosing Discard must not write the discarded ops as the
# recording's remembered edit state (and must drop one an earlier autosave left behind);
# answering Keep editing instead leaves the remembered state exactly as it is, and Save (the
# default button) stores the draft for the next open.
CLOSE_STATE_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn, tries) => { for (let i = 0; i < (tries || 100) && !fn(); i++) await sleep(50); return fn(); };
  const mode = window.__CLOSE_MODE__;
  const which = mode + ': ';
  const overlay = document.getElementById('confirm-modal');
  const shown = () => !overlay.classList.contains('hidden');
  try {
    if (mode === 'kept') {
      // The planted edit state is offered at load: continue with it, which leaves the editor clean.
      await until(shown, 300);
      document.getElementById('confirm-ok').click();
    }
    await until(() => document.getElementById('ve-stage-msg').classList.contains('hidden') &&
      document.querySelectorAll('#ve-filmstrip .ve-thumb').length > 0, 300);
    await sleep(300);
    if (mode === 'discard' || mode === 'save') {
      const fade = document.getElementById('ve-fade-on');
      fade.checked = true;
      fade.dispatchEvent(new Event('change', { bubbles: true }));
      await sleep(100);
      if (!document.querySelectorAll('#ve-ops-list .ve-op-row').length) errs.push(which + 'fixture: the fade left no operation');
    }
    window.__EDIT_STATE_SAVED__ = undefined;
    window.__EDIT_STATE_DISCARDED__ = undefined;
    document.getElementById('ve-close').click();
    await until(shown, 40);
    if (!shown()) errs.push(which + 'closing with unsaved edits did not ask');
    else {
      const labels = Array.from(document.querySelectorAll('#confirm-ok, #confirm-alt, #confirm-cancel')).filter(b => !b.classList.contains('hidden')).map(b => b.id);
      if (labels.slice().sort().join() !== 'confirm-alt,confirm-cancel,confirm-ok') errs.push(which + 'the question does not offer three buttons: ' + labels.join());
      document.getElementById(mode === 'discard' ? 'confirm-alt' : mode === 'save' ? 'confirm-ok' : 'confirm-cancel').click();
    }
    await sleep(500);
    const saved = window.__EDIT_STATE_SAVED__;
    const dropped = window.__EDIT_STATE_DISCARDED__;
    if (mode === 'discard') {
      if (saved) errs.push(which + 'the discarded edits were saved as the remembered edit state: ' + String(saved.ops).slice(0, 80));
      if (!dropped || dropped.kind !== 'video' || !dropped.target) errs.push(which + 'the remembered edit state was not cleared');
    } else if (mode === 'save') {
      if (!saved || !saved.ops || !saved.ops.length) errs.push(which + 'Save did not store the edit state');
      if (dropped) errs.push(which + 'Save cleared the remembered edit state');
    } else {
      if (saved) errs.push(which + 'Keep editing saved the edit state on the way');
      if (dropped) errs.push(which + 'Keep editing cleared the remembered edit state');
    }
  } catch (e) { errs.push(which + 'probe: ' + e.message); }
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 874: a recording with a mic sidecar is muxed BEFORE the video element opens the file (Windows
# refuses to replace a file another handle holds open), so the element has no source until the
# mux and the second probe are done.
MIC_MUX_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn, tries) => { for (let i = 0; i < (tries || 100) && !fn(); i++) await sleep(50); return fn(); };
  try {
    const v = document.getElementById('ve-video');
    let early = 0, samples = 0;
    const timer = setInterval(() => {
      samples++;
      if (!window.__MUX_DONE__ && v.getAttribute('src')) early++;
    }, 10);
    await until(() => window.__MUX_DONE__ && v.getAttribute('src'), 200);
    clearInterval(timer);
    if (!window.__MUX_DONE__) errs.push('874: the mic track was never muxed');
    if (!v.getAttribute('src')) errs.push('874: the video element never got its source after the mux');
    if (early) errs.push('874: the video element had a source while the mux was still running (' + early + ' of ' + samples + ' samples)');
    await until(() => document.getElementById('ve-stage-msg').classList.contains('hidden'), 100);
    if (!document.getElementById('ve-stage-msg').classList.contains('hidden')) errs.push('874: the stage never left its loading state');
  } catch (e) { errs.push('874: probe: ' + e.message); }
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# A 1280x720 source (a small region recording): the fixed-height presets may
# enlarge. 1080p sets a 1920x1080 scale op and shows the "scaled up" hint, the
# export filter scales with lanczos; 720p equals the source height, sets no op,
# selects "keep original" and shows no hint.
SCALE_UP_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn, tries) => {
    for (let i = 0; i < (tries || 100) && !fn(); i++) await sleep(50);
    return fn();
  };
  try {
    const cur = document.getElementById('ve-scale-current');
    const loaded = await until(() => /1280/.test(cur.textContent) && document.querySelectorAll('#ve-scale-presets button').length > 3, 300);
    if (!loaded) errs.push('the 1280x720 source never loaded: ' + cur.textContent);
    else {
      const btn = (k) => [...document.querySelectorAll('#ve-scale-presets button')].find((b) => b.dataset.key === k);
      const hint = document.getElementById('ve-scale-uphint');
      const wField = document.getElementById('ve-scale-w');
      const hField = document.getElementById('ve-scale-h');
      if (!hint) errs.push('there is no scale-up hint element');
      else {
        if (!hint.classList.contains('hidden')) errs.push('the hint shows before any preset is picked');
        btn('1080').click();
        await sleep(60);
        if (wField.value !== '1920' || hField.value !== '1080') errs.push('1080p on a 720 source did not set 1920x1080, got ' + wField.value + 'x' + hField.value);
        if (hint.classList.contains('hidden')) errs.push('no scale-up hint while 1080p is selected on a 720 source');
        if (!btn('1080').classList.contains('sel')) errs.push('the 1080p button is not marked selected');
        if (!hint.textContent.trim() || /^veScaleUpHint/.test(hint.textContent.trim())) errs.push('the hint carries no text: ' + hint.textContent);
        document.getElementById('ve-export-start').click();
        await sleep(300);
        const call = (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'export_video').pop();
        const req = call?.[1]?.req;
        const scale = req?.ops?.find((op) => op.type === 'scale');
        if (scale?.w !== 1920 || scale?.h !== 1080 || req?.source?.width !== 1280 || req?.source?.height !== 720) {
          errs.push('the export did not receive the source and target sizes: ' + JSON.stringify([scale, req?.source]));
        }
        btn('720').click();
        await sleep(60);
        if (!hint.classList.contains('hidden')) errs.push('the hint shows for the preset equal to the source height');
        if (!btn('').classList.contains('sel')) errs.push('the source-height preset did not select keep original');
        if (document.querySelectorAll('#ve-ops-list .ve-op-row').length !== 0) errs.push('the source-height preset left a scale op behind');
        btn('480').click();
        await sleep(60);
        if (!hint.classList.contains('hidden')) errs.push('the hint shows for a smaller preset');
        if (wField.value !== '854' || hField.value !== '480') errs.push('480p on a 720 source did not set 854x480, got ' + wField.value + 'x' + hField.value);
      }
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# A second recording arriving (the "video-editor-load" event of a reused window)
# while the restore dialog of the first is still open: the first load must
# settle instead of waiting forever on a dialog nobody can answer any more, and
# the new source must get its own working dialog. The first load finishing is
# seen through the render loop the boot code starts only after it: a
# requestAnimationFrame(tick) call planted before the module runs.
EDIT_STATE_SUPERSEDE_PROBE = """
<script>
window.__TICK_STARTED__ = false;
const realRaf = window.requestAnimationFrame.bind(window);
window.requestAnimationFrame = (fn) => {
  if (fn && fn.name === 'tick') window.__TICK_STARTED__ = true;
  return realRaf(fn);
};
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn, tries) => {
    for (let i = 0; i < (tries || 100) && !fn(); i++) await sleep(50);
    return fn();
  };
  try {
    const overlay = document.getElementById('confirm-modal');
    const shown = await until(() => overlay && !overlay.classList.contains('hidden'), 300);
    if (!shown) errs.push('the first restore dialog never opened');
    else {
      window.__FIRE__('video-editor-load', { path: 'C:\\\\Recordings\\\\ps-second-recording.mp4', origin_dir: '' });
      // Long enough for the second load to get through its probe and reopen
      // the dialog for its own saved state.
      await sleep(1500);
      if (!window.__TICK_STARTED__) errs.push('the first load never settled after a second recording superseded its restore dialog');
      if (window.__EDIT_STATE_DISCARDED__) errs.push('a superseded dialog must not discard the saved edit state');
      const reopened = await until(() => !overlay.classList.contains('hidden'), 100);
      if (!reopened) errs.push('the second recording got no restore dialog of its own');
      else {
        document.getElementById('confirm-ok').click();
        await sleep(200);
        const rows = document.querySelectorAll('#ve-ops-list .ve-op-row').length;
        if (rows !== 2) errs.push('answering the second dialog did not restore the saved ops: ' + rows + ' rows');
        if (!overlay.classList.contains('hidden')) errs.push('the second dialog did not close after the answer');
      }
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


def run(browser, tmp):
    failed = 0
    # The video editor keeps its own window config (1100x720 default, 920x600
    # minimum -- both well above the ~500px floor the generic loop above never
    # has to think about) rather than the single fixed size every other
    # secondary window uses, so it gets its own multi-size run instead of a slot
    # in that tuple list: the file is injected once, then run at each
    # --window-size, same as the sealed/unsealed index.html pair below.
    video_side = tmp / "ui" / "video.html"
    # The tiny decodable clip the zoomed pan check loads into the preview (see VIDEO_PROBE_EDIT).
    shutil.copy(REPO / "tests" / "fixtures" / "pan_probe.webm", tmp / "ui" / "pan_probe.webm")
    video_side.write_text(
        video_side.read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", VIDEO_PROBE + "</body>"),
        encoding="utf-8")
    # 760x520 is below the window minimum on purpose: it is the one stacked-layout run, standing
    # for a scaled UI where the same CSS width is reached in a bigger window.
    for w, h in ((1100, 720), (920, 600), (760, 520)):
        # 16 and 95 px are what headless Chrome keeps for its own frame, so the page sees
        # exactly w x h. A larger offset makes the min-size runs test a bigger window than
        # the one this feature ships with.
        proc = run_chrome(browser, tmp / ('profile-video-%dx%d' % (w, h)), f"{w + 16},{h + 95}", 30000, video_side.as_uri() + f"#{w}x{h}", 180)
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- video.html {w}x{h}")
        for e in errs:
            print(f"   FAIL JS error: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")

    # The same page in German at the minimum size (label length decides the wrapping).
    video_de = tmp / "ui" / "video-de.html"
    video_de.write_text(
        (REPO / "ui" / "video.html").read_text(encoding="utf-8")
        .replace("<script",
                 '<script>window.__SEED_SETTINGS__ = { language: "de" };</script>\n'
                 '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", VIDEO_DE_PROBE + "</body>"),
        encoding="utf-8")
    for w, h in ((920, 600),):
        # 16 and 95 px are what headless Chrome keeps for its own frame, so the page sees exactly w x h.
        proc = run_chrome(browser, tmp / ('profile-video-de-%dx%d' % (w, h)), f"{w + 16},{h + 95}", 30000, video_de.as_uri(), 180)
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- video.html German {w}x{h}")
        for e in errs:
            print(f"   FAIL JS error: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")

    # 385: the remembered-unfinished-edit restore dialog, both answers --
    # its own boot each time, same reasoning as the seal/write-fail pairs below.
    edit_state_fixture = json.dumps(json.dumps({
        "v": 1,
        "ops": [
            {"tool": "trim", "startMs": 0, "endMs": 2000},
            {"tool": "fade", "inMs": 100, "outMs": 200},
        ],
        "audio": {"sys": {"mute": False, "vol": 100}, "mic": {"mute": False, "vol": 100}},
    }))
    for action in ("continue", "discard", "later"):
        side = tmp / "ui" / f"video-restore-{action}.html"
        side.write_text(
            (REPO / "ui" / "video.html").read_text(encoding="utf-8")
            .replace("<script",
                     f'<script>window.__EDIT_STATE_FIXTURE__ = {edit_state_fixture};'
                     f'window.__EDIT_STATE_RESTORE_ACTION__ = "{action}";</script>\n'
                     '<script src="tauri_stub.js"></script>\n<script', 1)
            .replace("</body>", EDIT_STATE_PROBE + "</body>"),
            encoding="utf-8")
        proc = run_chrome(browser, tmp / ('profile-video-restore-%s' % action), "1130,860", 30000, side.as_uri(), 180)
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- video.html restore dialog ({action})")
        for e in errs:
            print(f"   FAIL: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")

    # 873: closing with Discard, and answering Keep editing with restored operations.
    for mode in ("discard", "save", "kept"):
        side = tmp / "ui" / f"video-close-{mode}.html"
        fixture = f'window.__EDIT_STATE_FIXTURE__ = {edit_state_fixture};' if mode == "kept" else ""
        side.write_text(
            (REPO / "ui" / "video.html").read_text(encoding="utf-8")
            .replace("<script",
                     f'<script>{fixture}window.__CLOSE_MODE__ = "{mode}";</script>\n'
                     '<script src="tauri_stub.js"></script>\n<script', 1)
            .replace("</body>", CLOSE_STATE_PROBE + "</body>"),
            encoding="utf-8")
        proc = run_chrome(browser, tmp / ('profile-video-close-%s' % mode), "1130,860", 30000, side.as_uri(), 180)
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- video.html close ({mode})")
        for e in errs:
            print(f"   FAIL: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")

    # 874: the mux of a mic sidecar finishes before the video element opens the file.
    side = tmp / "ui" / "video-mic-mux.html"
    side.write_text(
        (REPO / "ui" / "video.html").read_text(encoding="utf-8")
        .replace("<script",
                 '<script>window.__MIC_SIDECAR__ = true; window.__MUX_MS__ = 600;</script>\n'
                 '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", MIC_MUX_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-video-mic-mux', "1130,860", 30000, side.as_uri(), 180)
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- video.html mic sidecar mux order")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # A 1280x720 source: the fixed-height presets may enlarge.
    side = tmp / "ui" / "video-scale-up.html"
    side.write_text(
        (REPO / "ui" / "video.html").read_text(encoding="utf-8")
        .replace("<script",
                 '<script>window.__PROBE_W__ = 1280; window.__PROBE_H__ = 720;</script>\n'
                 '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", SCALE_UP_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-video-scale-up', "1130,860", 30000, side.as_uri(), 180)
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- video.html scale presets on a 720p source")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # A second recording arriving while the first one's restore dialog is open.
    side = tmp / "ui" / "video-restore-superseded.html"
    side.write_text(
        (REPO / "ui" / "video.html").read_text(encoding="utf-8")
        .replace("<script",
                 f'<script>window.__EDIT_STATE_FIXTURE__ = {edit_state_fixture};</script>\n'
                 '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", EDIT_STATE_SUPERSEDE_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-video-restore-superseded', "1130,860", 30000, side.as_uri(), 180)
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- video.html restore dialog (superseded by a second recording)")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")
    return failed


def run_expert(browser, tmp):
    failed = 0
    # Video editor values the editor remembers (last export choice, last overlay values)
    # next to the fixed defaults that no setting changes any more.
    # The stub is seeded before video.html loads, so the boot-time settings
    # read is what gets exercised (the backend never sends a live settings
    # event to this window). Its own boot, same reasoning as the runs above.
    video_expert_probe = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn, tries) => {
    for (let i = 0; i < (tries || 100) && !fn(); i++) await sleep(50);
    return fn();
  };
  const fieldOf = (label) => {
    const row = [...document.querySelectorAll('#ve-ov-editor label.field')]
      .find((l) => l.firstElementChild && l.firstElementChild.textContent === label);
    return row ? row.querySelector('input,select') : null;
  };
  const exportCalls = () => (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'export_video');
  const overlayRows = () => document.querySelectorAll('#ve-ov-list .ve-ov-row').length;
  try {
    await until(() => document.getElementById('ve-stage-msg').classList.contains('hidden') &&
      document.querySelectorAll('#ve-filmstrip .ve-thumb').length > 0, 300);
    await until(() => document.getElementById('ve-scale-w').value === '1280', 100);

    // The editor opens on the Edit tab; format, quality and scale preset open on the remembered export choice.
    if (!document.getElementById('ve-tab-edit').classList.contains('active')) {
      errs.push('537: the editor did not open on the Edit tab');
    }
    if (document.getElementById('ve-export-format').value !== 'webm') {
      errs.push('537: the remembered export format webm was ignored, got ' + document.getElementById('ve-export-format').value);
    }
    if (document.getElementById('ve-export-quality').value !== 'small') {
      errs.push('537: the remembered export quality small was ignored, got ' + document.getElementById('ve-export-quality').value);
    }
    const sw = document.getElementById('ve-scale-w').value, sh = document.getElementById('ve-scale-h').value;
    if (sw !== '1280' || sh !== '720') {
      errs.push('537: the remembered export scale 720 was ignored, got ' + sw + 'x' + sh);
    }
    // The initial fade fields hold the fixed 500 ms.
    if (document.getElementById('ve-fade-in').value !== '500' || document.getElementById('ve-fade-out').value !== '500') {
      errs.push('537: the fade fields did not start at 500 ms, got ' + document.getElementById('ve-fade-in').value + '/' + document.getElementById('ve-fade-out').value);
    }

    // Export state: bitrate of the small tier scaled to 720p of a 1080p source
    // (4000 * 720 / 1080), then the high tier (12000 * 720 / 1080), with the fade.
    document.getElementById('ve-fade-on').click();
    await sleep(80);
    document.getElementById('ve-export-start').click();
    await until(() => exportCalls().length > 0, 100);
    let last = exportCalls().pop();
    let req = last && last[1] && last[1].req;
    if (!req) errs.push('537: no export request was made');
    else {
      if (req.format !== 'webm') errs.push('537: the export format was ' + req.format + ', expected the remembered webm');
      if (req.video_kbps !== 2667) errs.push('537: the small-tier bitrate was ' + req.video_kbps + ', expected 4000 scaled to 2667');
      const fade = req.ops?.find((op) => op.type === 'fade');
      if (fade?.inMs !== 500) errs.push('537: the export fade-in did not use the fixed 500 ms: ' + JSON.stringify(fade));
    }
    await until(() => !document.getElementById('ve-export-start').disabled, 100);
    const before = exportCalls().length;
    const q = document.getElementById('ve-export-quality');
    q.value = 'high';
    q.dispatchEvent(new Event('change', { bubbles: true }));
    await sleep(80);
    document.getElementById('ve-export-start').click();
    await until(() => exportCalls().length > before, 100);
    last = exportCalls().pop();
    req = last && last[1] && last[1].req;
    if (!req || req.video_kbps !== 8000) {
      errs.push('537: the high-tier bitrate was ' + (req && req.video_kbps) + ', expected 12000 scaled to 8000');
    }

    // 742: "Add to a tile after saving" opens on its remembered choice, files the finished export
    // as a tile, tells a full grid, and stays quiet once switched off.
    const tileBox = document.getElementById('ve-export-tile');
    const addTileCalls = () => (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'video_editor_add_tile');
    const toastText = () => document.getElementById('ve-toast').textContent;
    const exportOnce = async () => {
      const n = exportCalls().length;
      document.getElementById('ve-export-start').click();
      await until(() => exportCalls().length > n, 100);
      await until(() => !document.getElementById('ve-export-start').disabled, 100);
      await sleep(120);
    };
    if (!tileBox || !tileBox.checked) errs.push('742: the remembered tile checkbox was not on');
    const tilesBefore = addTileCalls().length;
    await exportOnce();
    const added = addTileCalls().slice(tilesBefore);
    if (added.length !== 1 || !added[0][1] || !/[.]webm$/.test(String(added[0][1].path))) {
      errs.push('742: the export did not file one tile for the exported file: ' + JSON.stringify(added));
    }
    if (toastText() !== 'Added to a tile.') errs.push('742: the tile toast was ' + toastText());
    window.__TILE_FULL__ = true;
    await exportOnce();
    if (toastText() !== 'The grid is full. Drag onto a tile to swap.') errs.push('742: a full grid was not told, toast: ' + toastText());
    window.__TILE_FULL__ = false;
    tileBox.checked = false;
    tileBox.dispatchEvent(new Event('change', { bubbles: true }));
    await sleep(80);
    const saved = (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'set_ui_value' && c[1].key === 'veExportTile').pop();
    if (!saved || saved[1].value !== 0) errs.push('742: switching the tile box off was not remembered: ' + JSON.stringify(saved));
    const callsBefore = addTileCalls().length;
    await exportOnce();
    if (addTileCalls().length !== callsBefore) errs.push('742: a tile was filed with the box off');

    // 743: the quality options read Small, High, Lossless with High still the default.
    {
      const q = document.getElementById('ve-export-quality');
      const order = [...q.options].map((o) => o.value).join(',');
      if (order !== 'small,high,lossless') errs.push('743: the quality order is ' + order);
    }
    // 744: a cancelled export hides the progress row and keeps the message.
    {
      const destField = document.getElementById('ve-export-dest');
      destField.value = 'C:/Custom/CANCELLED-clip.mp4';
      destField.dispatchEvent(new Event('change', { bubbles: true }));
      await sleep(40);
      const n = exportCalls().length;
      document.getElementById('ve-export-start').click();
      await until(() => exportCalls().length > n, 100);
      await until(() => !document.getElementById('ve-export-start').disabled, 100);
      await sleep(80);
      if (!document.getElementById('ve-export-progress-row').classList.contains('hidden')) errs.push('744: the progress row stayed visible after a cancel');
      if (document.getElementById('ve-export-status').textContent !== 'Export canceled.') errs.push('744: the cancel message was ' + document.getElementById('ve-export-status').textContent);
    }
    // 745: a typed ".mp4" on an mp4 export is not doubled, in any letter case.
    {
      const f = document.getElementById('ve-export-format');
      f.value = 'mp4';
      f.dispatchEvent(new Event('change', { bubbles: true }));
      const nm = document.getElementById('ve-export-name');
      nm.value = 'clip.MP4';
      nm.dispatchEvent(new Event('input', { bubbles: true }));
      nm.dispatchEvent(new Event('change', { bubbles: true }));
      await sleep(40);
      if (nm.value !== 'clip') errs.push('745: the name field kept the extension: ' + nm.value);
      const n = exportCalls().length;
      document.getElementById('ve-export-start').click();
      await until(() => exportCalls().length > n, 100);
      const req2 = exportCalls().pop()[1].req;
      if (!/[\\\\/]clip[.]mp4$/.test(String(req2.dest_path))) errs.push('745: the export path was ' + req2.dest_path);
      await until(() => !document.getElementById('ve-export-start').disabled, 100);
    }

    // A new overlay of each kind starts from the remembered values, or the fixed defaults.
    document.getElementById('ve-tab-overlays').click();
    await sleep(60);
    document.getElementById('ve-ov-add-pixelate').click();
    await until(() => overlayRows() === 1, 60);
    const block = fieldOf('Block size (px)');
    if (!block || block.value !== '24') errs.push('537: a new pixelate overlay did not use the remembered block size 24, got ' + (block && block.value));
    const rectX = fieldOf('X');
    const x0 = rectX ? Number(rectX.value) : NaN;
    // Duplicate through the row context menu: shifted by the fixed offset.
    document.querySelector('#ve-ov-list .ve-ov-row').dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 200, clientY: 200 }));
    await sleep(60);
    const dupBtn = [...document.querySelectorAll('body > .ctx[role=menu] button')].find((b) => !b.classList.contains('danger'));
    if (!dupBtn) errs.push('537: the overlay context menu had no duplicate button');
    else {
      // The menu is still open while the overlay is edited and nudged: the copy follows the
      // overlay as it is when Duplicate is pressed, and the menu swallows the arrow keys.
      rectX.value = String(x0 + 30);
      rectX.dispatchEvent(new Event('change', { bubbles: true }));
      await sleep(40);
      const x1 = Number(fieldOf('X').value);
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', code: 'ArrowRight', bubbles: true, cancelable: true }));
      await sleep(40);
      if (Number(fieldOf('X').value) !== x1) errs.push('F-ctx: an arrow key moved the overlay while its menu was open');
      dupBtn.click();
      await until(() => overlayRows() === 2, 60);
      const dx = fieldOf('X') ? Number(fieldOf('X').value) - x0 : NaN;
      if (dx !== 46) errs.push('537: the duplicated overlay moved by ' + dx + ' px, expected 46 (edited 30 + offset 16)');
    }
    document.getElementById('ve-ov-add-spotlight').click();
    await until(() => overlayRows() === 3, 60);
    const dim = fieldOf('Darkening (%)');
    if (!dim || dim.value !== '70') errs.push('537: a new spotlight did not use the remembered darkening 70, got ' + (dim && dim.value));
    document.getElementById('ve-ov-add-text').click();
    await until(() => overlayRows() === 4, 60);
    const font = fieldOf('Font');
    if (!font || font.value !== 'segoeui') errs.push('537: a new text overlay did not start with the fixed font segoeui, got ' + (font && font.value));
    const sel = document.querySelector('#ve-ov-editor .color-dot');
    if (!sel || sel.style.background !== 'rgb(239, 68, 68)') errs.push('537: a new text overlay did not use the remembered colour #ef4444, got ' + (sel && sel.style.background));
    document.getElementById('ve-ov-add-image').click();
    await until(() => overlayRows() === 5, 60);
    const opac = fieldOf('Opacity (%)');
    if (!opac || opac.value !== '40') errs.push('537: a new image overlay did not use the remembered opacity 40, got ' + (opac && opac.value));
  } catch (e) { errs.push('537: probe threw: ' + e); }
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""
    seed = (
        '<script>window.__SEED_UI_VALUES__ = {"veExportTile": 1, "veOvLastPixelateBlock": 24, "veOvLastSpotlightDim": 70, '
        '"veOvLastImageOpacity": 40};'
        'window.__SEED_UI_TEXTS__ = {"videoExportFormat": "webm", "videoExportQuality": "small", '
        '"videoExportScale": "720", "veOvLastTextColor": "#ef4444"};</script>\n')
    side = tmp / "ui" / "video-expert-seeded.html"
    side.write_text(
        (REPO / "ui" / "video.html").read_text(encoding="utf-8")
        .replace("<script", seed + '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", video_expert_probe + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-video-expert-seeded', "1130,860", 30000, side.as_uri(), 180)
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- video.html remembered values and fixed defaults")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")
    return failed

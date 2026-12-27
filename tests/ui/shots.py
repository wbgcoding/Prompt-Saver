"""Full-resolution screenshots of the real UI against the test stub, for a visual review.

    python tests/ui/shots.py [--size 880x600] [--lang de] [--theme dark] [--scale 1] [--text-scale 1] [--out .tmp/shots] [--forced] [surface ...]

--size, --lang, --theme, --scale and --text-scale take a comma list and shoot every combination;
`--lang all` and `--theme all` mean every UI language and every built-in theme.
`--forced` shoots with the forced-colors media feature emulated (Windows high contrast; the
file names get a `_forced` suffix).
One browser takes every shot, `--tabs` at a time, over the DevTools protocol (`cdp_shot.js`).

A surface is `main`, `settings`, `settings_end`, `themeedit`, `expert`, `library`, `history`,
`library_pins`, `gs_recent`, `tilemenu`, `editor`, `editor_long`, `editor_tags`, `editor_adv`, `folder`, `folders_mix`, `folders_mix_small`, `help`, `help_capture`, `backup`, `backup_retention`, `backup_gfs`, `backup_list`, `backup_list_more`, `backup_list_closed`, `backup_empty`, `tagmgr`, `ocrlangs`, `ocrlangs_elev`, `recresult`, `recbar.html:recbar_1080` (also `_1440`, `_4k`, `_small`, `_warn`), `snipedit`, `snipdraw`, `snipsel`, `snipcrop`, `snip_edit_ocr`, `sniptext`, `sniptextsel`, or another
page such as `video.html` (`video.html:vehelp_cut` shoots the help dialog at one section).
A group (`@settings`, `@library`, `@tiles`, `@recording`, `@snip`) shoots its surfaces.
Without a surface every one is shot. Not a test: it never fails on what it sees.
"""
import argparse
import http.server
import itertools
import json
import re
import shutil
import subprocess
import sys
import tempfile
import threading
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import harness  # noqa: E402,F401  (puts tests/ on the path)
from browser_path import find_browser  # noqa: E402

REPO = Path(__file__).resolve().parents[2]
UI = REPO / "ui"
STUB = Path(__file__).resolve().parent / "tauri_stub.js"

# Runs once the page is up: answers the first-run take-over question, then opens a surface.
PRE = """
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const $ = (id) => document.getElementById(id);
// The main window and the manager have started once their grid is drawn; on a busy computer that
// takes seconds.
const emptyHint = $('grid-empty') || $('mm-empty');
if (emptyHint) {
  let left = 200;
  while (!document.querySelector('#grid .tile, #mm-grid .mm-tile') && emptyHint.classList.contains('hidden')) {
    if (!left--) throw new Error('the window never drew its grid');
    await sleep(100);
  }
}
for (let i = 0; i < 40; i++) {
  await sleep(100);
  const b = document.querySelector('#confirm-modal:not(.hidden) #confirm-cancel');
  if (b) { b.click(); break; }
}
await sleep(300);
"""
# A graphics card with 8 GiB: three big programs, two small ones, and the model either not loaded
# (hatched "would use" segment) or loaded (inside this app's own entry). The processor and main
# memory get the same: 16 GiB, five programs, the model needing 1.2 GiB.
GIB_DECL = "const G = 1073741824; "
GPU_FAKE = (
    "window.__WHISPER_SNAPSHOT__ = { adapter: 'NVIDIA GeForce RTX 3060', total_bytes: 8 * G, used_bytes: 5.5 * G, "
    "model_bytes: { small: 0.6 * G, turbo: 1.7 * G }, loaded_model: LOADED, other_bytes: 0.1 * G, "
    "top: [ { name: 'Browser', bytes: 1.6 * G }, { name: 'Game', bytes: 2.0 * G }, { name: 'Explorer', bytes: 0.3 * G }, { name: 'Prompt Saver', bytes: OWN } ] }; "
)
HOST_FAKE = (
    "window.__WHISPER_HOST__ = { cpu_name: 'AMD Ryzen 7 5800X 8-Core Processor', cpu_load_pct: 23, ram_total_bytes: 16 * G, ram_used_bytes: 9 * G, "
    "model_ram_bytes: { small: 1.2 * G, turbo: 2.6 * G }, loaded_model: LOADED, ram_other_bytes: 0.3 * G, "
    "ram_top: [ { name: 'Browser', bytes: 3 * G }, { name: 'Game', bytes: 2.5 * G }, { name: 'Editor', bytes: 1 * G }, { name: 'Chat', bytes: 0.8 * G }, { name: 'Prompt Saver', bytes: RAMOWN } ] }; "
)
HOST_COLD = HOST_FAKE.replace("LOADED", "null").replace("RAMOWN", "0.4 * G")
HOST_WARM = HOST_FAKE.replace("LOADED", "'small'").replace("RAMOWN", "1.6 * G")
GPU_COLD = GIB_DECL + GPU_FAKE.replace("LOADED", "null").replace("OWN", "0.2 * G") + HOST_COLD
GPU_WARM = GIB_DECL + GPU_FAKE.replace("LOADED", "'small'").replace("OWN", "0.8 * G") + HOST_WARM
OPEN_WHISPER = (
    "$('gear').click(); await sleep(300); $('expert-open').click(); await sleep(400); "
    "const find = () => document.querySelector(\".expert-action[data-action='whisper-models-open']\"); let wb = find(); "
    "for (const tab of document.querySelectorAll('#expert-tabs-bar .expert-tab')) { if (wb) break; tab.click(); await sleep(150); wb = find(); } "
    "wb.click(); await sleep(600);"
)
TILE_MENU = """
const t = document.querySelector('#grid .tile[data-id]'); const r = t.getBoundingClientRect();
t.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left + 30, clientY: r.top + 30 }));
await sleep(300);
"""
# Opens the screenshot editor on a 1400x800 white canvas with lines of small text,
# the same way a real capture arrives.
SNIP_OPEN = """
const cv = document.createElement('canvas'); cv.width = 1400; cv.height = 800;
const c = cv.getContext('2d'); c.fillStyle = '#fff'; c.fillRect(0, 0, 1400, 800);
c.fillStyle = '#222'; c.font = '16px Segoe UI';
for (let i = 0; i < 30; i++) c.fillText('Sample text line ' + i + ' 0123456789', 20, 30 + i * 25);
window.__FIRE__('snip-captured', { data_url: cv.toDataURL('image/png'), path: '', name: 'x.png' });
await sleep(800);
"""
# The text recognition crop view: an image file picked with a right-click on the OCR button.
SNIP_OCR_OPEN = """
const cv = document.createElement('canvas'); cv.width = 1400; cv.height = 800;
const c = cv.getContext('2d'); c.fillStyle = '#fff'; c.fillRect(0, 0, 1400, 800);
c.fillStyle = '#222'; c.font = '16px Segoe UI';
for (let i = 0; i < 30; i++) c.fillText('Sample text line ' + i + ' 0123456789', 20, 30 + i * 25);
window.__OPEN_EDIT_RESULT__ = { kind: 'image', data_url: cv.toDataURL('image/png') };
$('ocr-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
await sleep(300);
$('ocr-menu-file').click();
await sleep(900);
"""
EDITOR_TAGS = (
    "const core = await import('./core.js'); const extra = Array.from({ length: 14 }, (_, i) => 'Tag ' + String.fromCharCode(65 + i) + ' sample');"
    "core.prompts[core.prompts.length - 1].tags = [...(core.prompts[core.prompts.length - 1].tags || []), ...extra];"
    + TILE_MENU + "document.querySelector('#ctx [data-act=\"edit\"]')?.click(); await sleep(500);"
    "$('modal-advanced-head').click(); await sleep(400); for (let e = $('modal-tag-quickadd').parentElement; e; e = e.parentElement) e.scrollTop = 1e6; await sleep(200);"
)

# Four folders of 2, 3, 6 and 12 members over a mix of coloured, plain and image prompts, drawn on
# the home grid after boot. `small` also shrinks the tiles to the densest grid used in practice.
def _folders_mix(small):
    grid = "view.cols = 8; view.rows = 6; view.layouts = {}; const cells = [[0, 0], [2, 0], [4, 0], [6, 0]];" if small else "const cells = [[0, 1], [2, 1], [0, 2], [2, 2]];"
    return (
        "const core = await import('./core.js'); const views = await import('./views.js');"
        "const view = core.settings.views.find((v) => v.id === core.settings.active_view);"
        + grid +
        "const names = ['Cold email draft', 'Bug report', 'Meeting notes', 'Translate', 'Release checklist', 'Standup', 'Idea', 'Weekly review', 'SQL helper', 'Code review', 'Refactor plan', 'Thank you note', 'Summary', 'Pitch'];"
        "const cols = ['#3b82f6', '', '#ef4444', '#10b981', '', '#f59e0b'];"
        "const svg = (c) => 'data:image/svg+xml;utf8,' + encodeURIComponent('<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"40\"><rect width=\"40\" height=\"40\" fill=\"' + c + '\"/><circle cx=\"20\" cy=\"20\" r=\"10\" fill=\"#fff\"/></svg>');"
        "const mk = (i) => ({ id: 'fx' + i, name: names[i % names.length], text: 'Body ' + i, color: cols[i % cols.length], tags: [], notes: '', hotkey: '', file_path: '', variants: [], image: i === 4 ? svg('#8b5cf6') : '' });"
        "const ids = Array.from({ length: 23 }, (_, i) => mk(i)).map((p) => { core.prompts.push(p); return p.id; });"
        "core.settings.tile_folders = [2, 3, 6, 12].map((n, k) => ({ id: 'fm' + k, name: 'Folder ' + n, color: k === 3 ? '#8b5cf6' : '', view_id: view.id, cell: cells[k], members: ids.splice(0, n) }));"
        "await views.renderGrid(true); await sleep(400);"
    )


def _recbar_act(avail_height, warnings):
    """Act for the recording bar page: the audio buttons on, the size readout shown, optional warnings."""
    status = "{ audio_system: true, audio_mic: true, target_switch_enabled: true, show_size: true, bytes: 600000000 }"
    if warnings:
        status = "{ audio_system: true, audio_mic: true, target_switch_enabled: true, show_size: true, bytes: 600000000, stop_hotkey_ok: false, pause_hotkey_ok: true, disk_low: [900, 4] }"
    return (f"window.__REC_STATUS_OVERRIDE__ = {status};"
            f"Object.defineProperty(screen, 'availHeight', {{ get: () => {avail_height}, configurable: true }});"
            "window.dispatchEvent(new Event('resize')); await sleep(900);")


ACTS = {
    "main": "",
    # The media manager window (`manager.html:recs`, `manager.html:shots`): the recordings grid it
    # opens on, the screenshots after the main window switched it over, and the screenshots empty
    # state with saving to a folder off.
    "recs": "await sleep(1200);",
    "recs_sel": "await sleep(1000); const tiles = document.querySelectorAll('#mm-grid .mm-tile'); tiles[1]?.dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true })); tiles[3]?.dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true })); await sleep(500);",
    "shots": "window.__FIRE__('manager-kind', 'screenshots'); await sleep(1200);",
    "recs_view": "await sleep(1000); document.querySelectorAll('#mm-grid .mm-tile')[2]?.click(); await sleep(800);",
    "shots_view": "window.__FIRE__('manager-kind', 'screenshots'); await sleep(1200); document.querySelectorAll('#mm-grid .mm-tile')[1]?.click(); await sleep(800);",
    "shots_view_zoom": "window.__FIRE__('manager-kind', 'screenshots'); await sleep(1200); document.querySelectorAll('#mm-grid .mm-tile')[1]?.click(); for (let i = 0; i < 20 && !document.querySelector('#mm-view-stage img'); i++) await sleep(50); const zi = document.querySelector('#mm-view-stage img'); if (zi) { const zr = zi.getBoundingClientRect(); zi.dispatchEvent(new WheelEvent('wheel', { deltaY: -700, clientX: zr.left + zr.width * 0.7, clientY: zr.top + zr.height * 0.4, bubbles: true, cancelable: true })); } await sleep(200);",
    "shots_off": "window.__MM_FILES__ = []; SETTINGS.ui_flags.screenshotSave = false; window.__FIRE__('manager-kind', 'screenshots'); await sleep(1000);",
    # The video editor help dialog, one section per surface (`video.html:vehelp_cut`).
    **{f"vehelp_{k}": "await sleep(600); document.getElementById('ve-shortcuts').click(); await sleep(150); document.querySelector(\"#ve-help-nav .ve-help-tab[data-help='" + k + "']\").click(); await sleep(200);" for k in ("nav", "cut", "edit", "ov", "export", "keys")},
    # The video editor toolbar without and with the Original badge (`video.html:veorig_off` / `veorig_on`).
    "veorig_off": "await sleep(700);",
    "veorig_on": "await sleep(700); document.getElementById('ve-original').click(); await sleep(300);",
    # The overlay editor of a new focus area (shape select, darkening).
    "veovspot": "await sleep(600); document.getElementById('ve-tab-overlays').click(); await sleep(150); document.getElementById('ve-ov-add-spotlight').click(); await sleep(400); document.getElementById('ve-ov-editor').scrollIntoView({ block: 'center' }); await sleep(200);",
    # The export tab right after a file export: status line with the folder/file buttons under it.
    "veexportdone": "await sleep(600); document.getElementById('ve-tab-export').click(); await sleep(150); document.getElementById('ve-export-status').textContent = 'Exported: C:\\\\Users\\\\name\\\\Videos\\\\My clips\\\\recording-2026-11-07.mp4'; document.getElementById('ve-export-done-row').classList.remove('hidden'); document.getElementById('ve-export-saveas').classList.remove('hidden'); document.getElementById('ve-export-start').scrollIntoView({ block: 'end' }); await sleep(150);",
    # Toasts with an action button: the long resize-crop notice, a short one (the undo shape) and
    # the update card, each held open long enough to be shot.
    "toast_crop": "const core = await import('./core.js'); core.toast(core.t('recCropNoticeMsg').replace('{s}','12'), { label: core.t('recCropNoticeSwitch'), onClick(){} }, '', null, 60000); await sleep(400);",
    "toast_short": "const core = await import('./core.js'); core.toast('Prompt deleted', { label: core.t('undo'), onClick(){} }, '', null, 60000); await sleep(400);",
    "settings": "$('gear').click(); await sleep(300);",
    "settings_end": "$('gear').click(); await sleep(300); $('settings-main').lastElementChild.scrollIntoView(); await sleep(100);",
    "expert": "$('gear').click(); await sleep(300); $('expert-open').click(); await sleep(400);",
    # Prints the height of the settings list into the shot: the scroll content of the dialog and
    # what is visible of it, so a compaction of the dialog can be compared as numbers.
    "settings_probe": "$('gear').click(); await sleep(300); const sm = $('settings-main'); const pr = document.createElement('pre'); pr.style.cssText = 'position:fixed;left:8px;top:8px;z-index:99999;background:#fff;color:#000;font:700 22px monospace;padding:8px'; pr.textContent = 'scrollHeight=' + sm.scrollHeight + ' clientHeight=' + sm.clientHeight + ' width=' + $('settings').querySelector('.modal').clientWidth; document.body.appendChild(pr);",
    "tour1": "const tr = await import('./tour.js'); await tr.openTour(); tr.tourGoto(0); await sleep(400);",
    "tour2": "const tr = await import('./tour.js'); await tr.openTour(); tr.tourGoto(1); await sleep(400);",
    "tour3": "const tr = await import('./tour.js'); await tr.openTour(); tr.tourGoto(2); await sleep(400);",
    # The dictation group of the expert menu with the local engine picked (microphone row shown),
    # and the Whisper model manager: nothing downloaded yet, then one model installed and another
    # coming in (the download is held open so the progress row is on screen).
    "expert_dictation": "const core = await import('./core.js'); core.settings.ui_flags.voice = true; core.settings.ui_texts = { ...core.settings.ui_texts, voiceEngine: 'whisper' }; $('gear').click(); await sleep(300); $('expert-open').click(); await sleep(400); const find = () => document.querySelector(\".expert-action[data-action='whisper-models-open']\"); let wb = find(); for (const tab of document.querySelectorAll('#expert-tabs-bar .expert-tab')) { if (wb) break; tab.click(); await sleep(150); wb = find(); } document.querySelector('[data-setting-row=\"voice\"]').closest('.expert-group').scrollIntoView({ block: 'start' }); await sleep(200);",
    "expert_whisper": "const core = await import('./core.js'); core.settings.ui_flags.voice = true; core.settings.ui_texts = { ...core.settings.ui_texts, voiceEngine: 'whisper' }; $('gear').click(); await sleep(300); $('expert-open').click(); await sleep(400); const find = () => document.querySelector(\".expert-action[data-action='whisper-models-open']\"); let wb = find(); for (const tab of document.querySelectorAll('#expert-tabs-bar .expert-tab')) { if (wb) break; tab.click(); await sleep(150); wb = find(); } document.querySelector('[data-setting-row=\"whisperKeepMin\"]').closest('.expert-group').scrollIntoView({ block: 'start' }); await sleep(200);",
    "whisper_models": "SETTINGS.ui_flags.voice = true; window.__WHISPER_HAVE__ = ['small']; " + GPU_COLD + OPEN_WHISPER,
    "whisper_models_moved": "SETTINGS.ui_flags.voice = true; window.__WHISPER_HAVE__ = ['small']; window.__WHISPER_DIR__ = 'D:\\\\Sprachmodelle\\\\Whisper\\\\Modelle'; " + GPU_COLD + OPEN_WHISPER,
    "whisper_models_loaded": "SETTINGS.ui_flags.voice = true; window.__WHISPER_HAVE__ = ['small']; " + GPU_WARM + OPEN_WHISPER,
    "whisper_models_nogpu": "SETTINGS.ui_flags.voice = true; " + GIB_DECL + "window.__WHISPER_SNAPSHOT__ = {}; " + HOST_COLD + OPEN_WHISPER,
    "whisper_models_dl": "SETTINGS.ui_flags.voice = true; window.__WHISPER_HAVE__ = ['small']; window.__WHISPER_GATE__ = []; " + GPU_WARM + OPEN_WHISPER + " [...document.querySelectorAll('#whisper-models-body .whisper-card')].find((c) => c.dataset.model === 'turbo').querySelector('.whisper-card-actions button').click(); await sleep(300); $('confirm-ok').click(); await sleep(500);",
    # The line of downloads: one model running, two waiting, plus an own model file and one that is gone.
    "whisper_models_queue": "SETTINGS.ui_flags.voice = true; window.__WHISPER_HAVE__ = ['small']; window.__WHISPER_GATE__ = []; "
                            "window.__WHISPER_CUSTOM__ = [ { id: 'custom:00000001', path: 'D:\\\\models\\\\my-ggml.bin', name: 'my-ggml', bytes: 1624555275 }, { id: 'custom:00000002', path: 'D:\\\\models\\\\gone.bin', name: 'gone', bytes: 1000000000, missing: true } ]; "
                            + GPU_WARM + OPEN_WHISPER + "const dl = async (id) => { [...document.querySelectorAll('#whisper-models-body .whisper-card')].find((c) => c.dataset.model === id).querySelector('.whisper-card-actions button').click(); await sleep(300); $('confirm-ok').click(); await sleep(400); }; await dl('turbo'); await dl('turbo-q8'); await dl('turbo-f16'); document.querySelector('#whisper-models-body .whisper-progress').scrollIntoView({ block: 'center' }); await sleep(200);",
    "whisper_models_nocpu": "SETTINGS.ui_flags.voice = true; window.__WHISPER_SUPPORTED__ = false; " + OPEN_WHISPER,
    "expert_system": "$('gear').click(); await sleep(300); $('expert-open').click(); await sleep(400); [...document.querySelectorAll('#expert-tabs-bar .expert-tab')].at(-1).click(); await sleep(300); $('expert-flags').scrollTop = 1e6; await sleep(200);",
    "themeedit": "$('gear').click(); await sleep(300); const tsel = $('theme-select'); tsel.value = '__theme-editor'; tsel.dispatchEvent(new Event('change', { bubbles: true })); await sleep(500);",
    "expert_end": "$('gear').click(); await sleep(300); $('expert-open').click(); await sleep(400); $('expert-flags').scrollTop = 1e6; await sleep(200);",
    **{f"expert_t{i}": "$('gear').click(); await sleep(300); $('expert-open').click(); await sleep(400); [...document.querySelectorAll('#expert-tabs-bar .expert-tab')][" + str(i) + "].click(); await sleep(300);" for i in range(6)},
    "library": "$('library-btn').click(); await sleep(400);",
    "history": "$('library-btn').click(); await sleep(400); $('library-tab-history').click(); await sleep(400);",
    "history_used": "$('library-btn').click(); await sleep(400); $('library-tab-history').click(); await sleep(400); const s = $('journal-sort'); s.value = 'used'; s.dispatchEvent(new Event('change')); await sleep(400);",
    # The first library row with keyboard focus on its edit icon: the row shows its actions (a hovered row looks the same).
    "library_row_actions": "$('library-btn').click(); await sleep(400); document.querySelector('#library-list .lib-item .lib-edit')?.focus(); await sleep(400);",
    # The library search dropdown with two pinned searches (one with tags) over three recent terms.
    "library_pins": "const core = await import('./core.js'); core.settings.state = { ...core.settings.state, recentSearches: JSON.stringify(['Invoice', 'Weekly report', 'Beta']), pinnedSearches: JSON.stringify([{ query: 'meeting notes', tags: ['work', 'weekly', 'team'], sort: '' }, { query: '', tags: ['private'], sort: '' }]) };"
                      "$('library-btn').click(); await sleep(400); $('library-q').dispatchEvent(new Event('pointerdown')); await sleep(300);",
    # Global search with two pinned searches (one with tags) over three recent terms.
    "gs_recent": "const core = await import('./core.js'); core.settings.state = { ...core.settings.state, recentSearches: JSON.stringify(['Invoice', 'Weekly report', 'Beta']), pinnedSearches: JSON.stringify([{ query: 'meeting notes', tags: ['work', 'weekly', 'team'], sort: '' }, { query: 'Budget', tags: [], sort: '' }]) };"
                 "document.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true })); await sleep(400);",
    # Global search with hits, over all kinds, inside one kind and with nothing in it.
    "gs_hits": "document.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true })); await sleep(400);"
               "const q = $('gs-input'); q.value = 'the'; q.dispatchEvent(new Event('input')); await sleep(400);",
    "gs_scoped": "document.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true })); await sleep(400);"
                 "const q = $('gs-input'); q.value = 'the'; q.dispatchEvent(new Event('input')); await sleep(400);"
                 "document.querySelector('#gs-scopes [data-scope=settings]').click(); await sleep(300);",
    "gs_none": "document.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true })); await sleep(400);"
               "const q = $('gs-input'); q.value = 'theme'; q.dispatchEvent(new Event('input')); await sleep(400);"
               "document.querySelector('#gs-scopes [data-scope=views]').click(); await sleep(300);",
    "tilemenu": TILE_MENU,
    "movefolder": TILE_MENU + "document.querySelector('#ctx [data-act=\"moveTo\"]').click(); await sleep(300);",
    "folderpick": TILE_MENU + "document.querySelector('#ctx [data-act=\"moveTo\"]').click(); await sleep(300);"
                  "document.querySelector('.move-pop .move-folder-row').click(); await sleep(300);"
                  "$('confirm-ok').click(); await sleep(400);",
    "editor": TILE_MENU + "document.querySelector('#ctx [data-act=\"edit\"]')?.click(); await sleep(500);",
    # A prompt without a note: only the "+ Note" button shows and the text field takes the room.
    # The three-answer "discard changes?" question (Keep editing, Discard, Save) over the editor.
    "editor_discard": TILE_MENU + "document.querySelector('#ctx [data-act=\"edit\"]')?.click(); await sleep(500); const dlg = await import('./dialog.js'); const i18n = await import('./core.js'); dlg.confirmDialog({ title: i18n.t('discardTitle'), message: i18n.t('discardMsg'), confirmLabel: i18n.t('save'), altLabel: i18n.t('discardConfirm'), altDanger: true, cancelLabel: i18n.t('keepEditing'), danger: false }); await sleep(400);",
    "editor_conflict": TILE_MENU + "document.querySelector('#ctx [data-act=\"edit\"]')?.click(); await sleep(500); const core = await import('./core.js'); $('modal-text').value = 'Mine'; window.__STUB_RESULTS__.update_prompt({ id: core.modalState.id, text: 'Theirs' }); $('modal-confirm').click(); await sleep(500);",
    "editor_nonote": TILE_MENU.replace("document.querySelector('#grid .tile[data-id]')", "document.querySelectorAll('#grid .tile[data-id]')[1]") + "document.querySelector('#ctx [data-act=\"edit\"]')?.click(); await sleep(500);",
    # The colour dot beside the name: the editor with the palette popover open, and the view dialog
    # with its own dot (closed, then open).
    "editor_color": TILE_MENU + "document.querySelector('#ctx [data-act=\"edit\"]')?.click(); await sleep(500); $('modal-color-dot').click(); await sleep(300);",
    "view_dialog": "(document.querySelector('.view-add-top') || document.querySelector('#views .view-btn')).click(); await sleep(400);",
    "view_dialog_color": "(document.querySelector('.view-add-top') || document.querySelector('#views .view-btn')).click(); await sleep(400); $('view-color-dot').click(); await sleep(300);",
    "editor_long": TILE_MENU + "document.querySelector('#ctx [data-act=\"edit\"]')?.click(); await sleep(500);"
                   "const ta = $('modal-text'); ta.value = Array.from({ length: 60 }, (_, i) => 'Line ' + (i + 1) + ' of a long prompt').join(String.fromCharCode(10));"
                   "ta.dispatchEvent(new Event('input', { bubbles: true })); await sleep(400);",
    # The prompt editor over a library with many unassigned tags: 12 chips plus the "+N more" chip,
    # and the same editor after the chip expanded the rest.
    "editor_tags": EDITOR_TAGS + "await sleep(200);",
    "editor_tags_all": EDITOR_TAGS + "document.querySelector('.tag-quickadd-more')?.click(); await sleep(300);",
    "editor_adv": TILE_MENU + "document.querySelector('#ctx [data-act=\"edit\"]')?.click(); await sleep(500);"
                  "$('modal-advanced-head').click(); await sleep(400);",
    "editor_rotate": TILE_MENU + "document.querySelector('#ctx [data-act=\"edit\"]')?.click(); await sleep(500);"
                     "$('modal-advanced-head').click(); await sleep(300); $('modal-rotate-switch').click(); await sleep(300);"
                     "$('modal-rotate-add').click(); await sleep(200); $('modal-advanced-head').click(); await sleep(400);",
    "folder": ("const t = document.querySelector('#grid .folder-tile');"
               "t.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: 5, clientY: 5 }));"
               "window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, clientX: 5, clientY: 5 }));"
               "await sleep(600);"),
    # Four folders of 2, 3, 6 and 12 members on the grid (`folders_mix_small` on a denser grid).
    "folders_mix": _folders_mix(False),
    "folders_mix_small": _folders_mix(True),
    "help": "$('gear').click(); await sleep(300); $('help-open').click(); await sleep(500);",
    "help_capture": "$('gear').click(); await sleep(300); $('help-open').click(); await sleep(500);"
                    "document.querySelectorAll('#help-tabs-bar .expert-tab')[2].click(); await sleep(400);"
                    "const hb = $('help-body'); const gt = [...hb.querySelectorAll('.expert-group-title')].find((e) => /Screen recording|Bildschirmaufnahme/.test(e.textContent));"
                    "if (gt) hb.scrollTop = gt.offsetTop - hb.offsetTop; await sleep(300);",
    "backup": "$('gear').click(); await sleep(300); $('settings-backup-btn').click(); await sleep(600);",
    "backup_retention": "$('gear').click(); await sleep(300); $('settings-backup-btn').click(); await sleep(600); $('retention-panel').scrollIntoView({ block: 'nearest' }); await sleep(200);",
    # The same page with the per-period keeping switched on (the tier steppers and the longer summary).
    "backup_gfs": "const core = await import('./core.js'); core.settings.ui_flags = { ...core.settings.ui_flags, backupGfs: true };"
                  "$('gear').click(); await sleep(300); $('settings-backup-btn').click(); await sleep(600);",
    # The page at the snapshot list, over a long list
    # that spans several months and years (grouped under month headers).
    "backup_list": "const core = await import('./core.js');"
                   "const mk = (d, h, mi, size, prompts) => ({ name: d + '_' + String(h).padStart(2, '0') + '-' + String(mi).padStart(2, '0') + '-00', size, prompts, items: [] });"
                   "const now = new Date(); const day = (n) => { const x = new Date(now.getTime() - n * 86400000); return x.getFullYear() + '-' + String(x.getMonth() + 1).padStart(2, '0') + '-' + String(x.getDate()).padStart(2, '0'); };"
                   "window.__BACKUPS_TEST__ = [mk(day(0), 8, 5, 812345, 12), mk(day(1), 22, 30, 810000, 12), mk(day(2), 9, 15, 790000, 11), mk(day(3), 9, 0, 780000, 11), mk(day(5), 16, 40, 760000, 11), mk(day(9), 18, 0, 700000, 10), mk(day(33), 12, 10, 654321, null),"
                   "mk(day(35), 6, 45, 640000, 9), mk(day(70), 17, 20, 410000, 7), mk(day(190), 11, 0, 99000, 3), mk(day(420), 14, 25, 1536000000, 2)];"
                   "window.__BACKUPS_TEST__[0].items = [{ name: 'Draft reply', chars: 214, kind: 'text' }];"
                   "$('gear').click(); await sleep(300); $('settings-backup-btn').click(); await sleep(700);"
                   "document.querySelector('#backup-list-host').scrollIntoView({ block: 'start' }); await sleep(300);",
    # The backup page with no snapshot at all: the list's empty state.
    "backup_empty": "window.__BACKUPS_TEST__ = [];"
                    "$('gear').click(); await sleep(300); $('settings-backup-btn').click(); await sleep(700);"
                    "document.querySelector('#backup-list-host').scrollIntoView({ block: 'start' }); await sleep(300);",
    # The tag manager with the stub's tags plus a few more, one of them long.
    "tagmgr": "const core = await import('./core.js'); const names = ['Work', 'Draft', 'Ideas', 'Customer support', 'A rather long tag name for wrapping', 'Code'];"
              "core.prompts.forEach((p, i) => { p.tags = [names[i % names.length], ...(i % 4 === 0 ? ['Ideas'] : [])]; });"
              "const tg = await import('./tags.js'); tg.openTagManager(); await sleep(500);",
    # The language pack dialog of text recognition: installed, missing and one being installed.
    "ocrlangs": "window.__OCR_CAPS_TEST__ = ["
                "{ name: 'Language.OCR~~~en-US~0.0.1.0', tag: 'en-US', label: 'English (United States)', state: 'Installed', version: '0.0.1.0', download_size: 1200000, install_size: 3400000 },"
                "{ name: 'Language.OCR~~~de-DE~0.0.1.0', tag: 'de-DE', label: 'German (Germany)', state: 'Installed', version: '0.0.1.0', download_size: 1100000, install_size: 3300000 },"
                "{ name: 'Language.OCR~~~fr-FR~0.0.1.0', tag: 'fr-FR', label: 'French (France)', state: 'NotPresent', version: '0.0.1.0', download_size: 1150000, install_size: null },"
                "{ name: 'Language.OCR~~~ja-JP~0.0.1.0', tag: 'ja-JP', label: 'Japanese (Japan)', state: 'NotPresent', version: '0.0.1.0', download_size: 9800000, install_size: null },"
                "{ name: 'Language.OCR~~~zh-CN~0.0.1.0', tag: 'zh-CN', label: 'Chinese (Simplified, China)', state: 'NotPresent', version: '0.0.1.0', download_size: 12500000, install_size: null }];"
                "const dc = await import('./dictation.js'); dc.openOcrLangsModal(); await sleep(800);",
    # The same dialog when Windows refuses the listing without administrator rights.
    "ocrlangs_elev": "window.__OCR_CAPS_ELEV__ = true; const dc = await import('./dictation.js'); dc.openOcrLangsModal(); await sleep(800);",
    "voicepop": "$('voice-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })); await sleep(400);",
    "voicepop_whisper": "const core = await import('./core.js'); core.settings.ui_texts = { ...core.settings.ui_texts, voiceEngine: 'whisper' }; core.settings.ui_flags.voiceAutoStop = true; $('voice-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })); await sleep(400);",
    "voicepop_changed": "const core = await import('./core.js'); core.settings.ui_values = { ...core.settings.ui_values, voiceAutoStopSec: 90 }; core.settings.ui_flags.voiceAutoStop = true; $('voice-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })); await sleep(400);",
    "voicedot": "const el = $('input'); el.value = 'Please summarise the notes from'; el.dispatchEvent(new Event('input', { bubbles: true })); el.setSelectionRange(el.value.length, el.value.length);"
                "$('voice-btn').click(); await sleep(200); window.__FIRE__('voice-partial', { id: 1, token: 1, text: '' }); window.__FIRE__('voice-phrase-end', { id: 1, token: 1 }); await sleep(300);",
    "voiceloading": "$('voice-btn').click(); await sleep(200); window.__FIRE__('voice-partial', { id: 1, token: 1, text: '' }); window.__FIRE__('voice-loading', { id: 1, token: 1, stage: 'load', pct: 42 }); await sleep(300);",
    "voicetoast": "const dict = await import('./dictation.js'); dict.routeVoiceError({ code: 'voice-nothing-heard', mic: 'Microphone Array (Realtek High Definition Audio)' }); await sleep(500);",
    "stats": "$('gear').click(); await sleep(300); $('settings-stats-btn').click(); await sleep(600);",
    # The statistics dialog on each period pill (the default, 30 days, is "stats").
    **{f"stats_{k}": "$('gear').click(); await sleep(300); $('settings-stats-btn').click(); await sleep(600);"
                  f"document.querySelector('#stats-panel [data-period=\"{k}\"]').click(); await sleep(600);" for k in ("7", "365", "all")},
    "stats_off": "$('gear').click(); await sleep(300); $('expert-open').click(); await sleep(400);"
                 "const sw = () => document.querySelector('#settings-expert [data-setting-row=usageStats] input');"
                 "for (const tab of document.querySelectorAll('#expert-tabs-bar .expert-tab')) { if (sw()) break; tab.click(); await sleep(150); }"
                 "sw().click(); await sleep(300);"
                 "$('expert-back').click(); await sleep(300); $('settings-stats-btn').click(); await sleep(600);",
    "recresult": "window.__FIRE__('recording-captured', { path: 'C:/fake/raw.mp4' }); await sleep(900);",
    # The recording control bar (recbar.html) as it looks on a screen with the given work area
    # height in logical px: 1040 is a 1080p screen at 100 %, 1400 a 4K one at 150 %, 2120 a 4K one at 100 %.
    # The page reads screen.availHeight, so the act replaces it and fires the resize the window would get.
    **{f"recbar_{k}": _recbar_act(h, k == "warn") for k, h in (("1080", 1040), ("1440", 1400), ("4k", 2120), ("small", 720), ("warn", 1040))},
    "snipedit": SNIP_OPEN,
    "snip_edit_ocr": SNIP_OCR_OPEN,
    "snipdraw": SNIP_OPEN + "document.querySelector('#snip-edit-tools [data-tool=\"rect\"]')?.click(); await sleep(300);"
                "const dv = $('snip-edit-live'); const dr = dv.getBoundingClientRect();"
                "const dp = (t, x, y, el) => (el || window).dispatchEvent(new PointerEvent(t, { bubbles: true, button: 0, pointerId: 1, clientX: dr.left + x, clientY: dr.top + y }));"
                "dp('pointerdown', 120, 80, dv); dp('pointermove', 260, 150, dv); dp('pointerup', 260, 150); await sleep(300);",
    # A drawn rectangle selected again by a click on its border: the handles around it.
    "snipsel": SNIP_OPEN + "document.querySelector('#snip-edit-tools [data-tool=\"rect\"]')?.click(); await sleep(300);"
               "const sv = $('snip-edit-live'); const sr = sv.getBoundingClientRect();"
               "const sp = (t, x, y, el) => (el || window).dispatchEvent(new PointerEvent(t, { bubbles: true, button: 0, pointerId: 1, clientX: sr.left + x, clientY: sr.top + y }));"
               "sp('pointerdown', 120, 80, sv); sp('pointermove', 260, 150, sv); sp('pointerup', 260, 150); await sleep(200);"
               "sp('pointerdown', 120, 110, sv); sp('pointerup', 120, 110); await sleep(300);",
    "snipcrop": SNIP_OPEN + "document.querySelector('#snip-edit-tools [data-tool=\"crop\"]')?.click(); await sleep(400);",
    "sniptext": SNIP_OPEN + "document.querySelector('#snip-edit-tools [data-tool=\"text\"]')?.click(); await sleep(300);"
                "const lv = $('snip-edit-live'); const lr = lv.getBoundingClientRect();"
                "lv.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, pointerId: 1, clientX: lr.left + 200, clientY: lr.top + 120 }));"
                "window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, pointerId: 1, clientX: lr.left + 200, clientY: lr.top + 120 }));"
                "await sleep(200); const ti = $('snip-edit-text-input'); ti.value = 'Hi'; ti.dispatchEvent(new Event('input', { bubbles: true })); await sleep(200);",
    # A placed text, committed with Enter: selected, with a frame around it and its values in the open panel.
    "sniptextsel": SNIP_OPEN + "document.querySelector('#snip-edit-tools [data-tool=\"text\"]')?.click(); await sleep(300);"
                   "const xv = $('snip-edit-live'); const xr = xv.getBoundingClientRect();"
                   "xv.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, pointerId: 1, clientX: xr.left + 200, clientY: xr.top + 120 }));"
                   "window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, pointerId: 1, clientX: xr.left + 200, clientY: xr.top + 120 }));"
                   "await sleep(200); const xi = $('snip-edit-text-input'); xi.value = 'Hi there'; xi.dispatchEvent(new Event('input', { bubbles: true }));"
                   "xi.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); await sleep(200);"
                   "document.querySelector('#snip-edit-tools [data-tool=\"text\"]')?.click(); await sleep(300);",
    # The composer with a 12 line prompt typed in: the tool buttons stack into rows beside the tall box.
    "composer_tall": "const core = await import('./core.js'); core.inputEl.value = Array.from({ length: 12 }, (_, i) => 'Line ' + (i + 1) + ' of a long prompt').join('\\n');"
                    "core.autoGrow(core.inputEl); await sleep(300);",
    # A prompt past the maximum box height: the input scrolls and shows its thin scrollbar.
    # Twenty views: the tabs that do not fit move behind the "More views" button, the active one stays.
    "views_many": "const core = await import('./core.js'); const vw = await import('./views.js');"
                  "core.settings.views = Array.from({ length: 20 }, (_, i) => ({ id: 'v' + i, name: 'View number ' + (i + 1), cols: 4, rows: 3, layouts: {}, color: i % 5 === 2 ? '#ef4444' : '', members: [] }));"
                  "core.settings.active_view = 'v12'; vw.renderViews(); await sleep(300);",
    "views_many_menu": "const core = await import('./core.js'); const vw = await import('./views.js');"
                  "core.settings.views = Array.from({ length: 20 }, (_, i) => ({ id: 'v' + i, name: 'View number ' + (i + 1), cols: 4, rows: 3, layouts: {}, color: i % 5 === 2 ? '#ef4444' : '', members: [] }));"
                  "core.settings.active_view = 'v12'; vw.renderViews(); await sleep(300); document.querySelector('#views .view-more').click(); await sleep(300);",
    "composer_long": "const core = await import('./core.js'); core.inputEl.value = Array.from({ length: 40 }, (_, i) => 'Line ' + (i + 1) + ' of a very long prompt').join('\\n');"
                     "core.autoGrow(core.inputEl); core.inputEl.scrollTop = 0; await sleep(300);",
}
# The same list with the newest month shown in full, and with every month folded away.
ACTS["backup_list_more"] = ACTS["backup_list"] + "document.querySelector('.backup-more')?.click(); await sleep(600);"
ACTS["backup_list_closed"] = ACTS["backup_list"] + ("for (const h of document.querySelectorAll('.backup-group-head.open')) { h.click(); await sleep(400); }"
                                                    "document.querySelector('#backup-list-host .backup-split').scrollIntoView({ block: 'start' }); await sleep(400);")
# Area groups, so a review of one area shoots only its surfaces.
GROUPS = {
    "@settings": ["settings", "settings_end", "themeedit", "expert", "expert_end", "expert_system", "expert_t0", "expert_t1", "expert_t2", "expert_t3", "expert_t4", "expert_t5", "help", "help_capture", "stats", "stats_7", "stats_365", "stats_all", "stats_off", "backup", "backup_retention", "backup_gfs", "backup_list", "backup_list_more", "backup_list_closed", "backup_empty"],
    "@library": ["library", "library_row_actions", "library_pins", "history", "history_used", "tagmgr"],
    "@tiles": ["main", "tilemenu", "movefolder", "folderpick", "editor", "editor_discard", "editor_conflict", "editor_long", "editor_tags", "editor_tags_all", "editor_adv", "editor_rotate", "folder", "folders_mix", "folders_mix_small", "voicepop", "voicepop_changed", "voicedot", "voiceloading"],
    "@recording": ["recresult", "recbar.html:recbar_1080", "recbar.html:recbar_1440", "recbar.html:recbar_4k", "recbar.html:recbar_small", "recbar.html:recbar_warn"],
    "@manager": ["manager.html:recs", "manager.html:recs_sel", "manager.html:shots", "manager.html:shots_off", "manager.html:recs_view", "manager.html:shots_view", "manager.html:shots_view_zoom"],
    "manager_shots": ["manager.html:shots"],
    "@snip": ["snipedit", "snip_edit_ocr", "snipdraw", "snipsel", "snipcrop", "sniptext", "sniptextsel"],
    "@composer": ["main", "composer_tall", "composer_long"],
}


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **k):
        super().__init__(*a, directory=str(UI), **k)

    def do_GET(self):
        path, _, query = self.path.partition("?")
        q = dict(p.split("=", 1) for p in query.split("&") if "=" in p)
        if path == "/tauri_stub.js":
            return self._send(STUB.read_bytes(), "text/javascript")
        if path == "/__frame.html":
            # The page runs in an iframe of exactly the shot size. A headless window is
            # smaller than its screenshot while the page loads, so a script that measures
            # the viewport (a menu placed at a point, a text fitted to its box) would
            # otherwise work on the wrong size.
            w, h = int(q.get("w", 880)), int(q.get("h", 600))
            src = q.get("src", "index.html").replace("%3F", "?").replace("%26", "&").replace("%3D", "=")
            page = (f'<!doctype html><meta charset="utf-8"><style>html,body{{margin:0;overflow:hidden;background:#000}}'
                    f'iframe{{border:0;display:block;width:{w}px;height:{h}px}}</style><iframe src="/{src}"></iframe>')
            return self._send(page.encode("utf-8"), "text/html; charset=utf-8")
        page = UI / path.lstrip("/")
        if path.endswith(".html") and page.exists():
            lang = q.get("lang", "")
            head = '<script src="tauri_stub.js"></script>\n'
            if lang.isalpha():
                head += f'<script>SETTINGS.language = "{lang}";</script>\n'
            theme = q.get("theme", "")
            if theme.isalpha():
                head += f'<script>SETTINGS.theme = "{theme}"; window.__SHOT_THEME__ = "{theme}";</script>\n'
            # A headless shot freezes colour transitions part way (the theme fades in from the
            # light default), which paints the whole page washed out; shoot the settled state.
            ts = q.get("ts", "")
            if ts.replace(".", "", 1).isdigit():
                # The Windows text size as the app hands it to a page (a root property).
                head += f'<style>:root {{ --text-scale: {ts}; }}</style>\n'
            head += '<style>*, *::before, *::after { transition: none !important; animation: none !important; } #help, #settings { --condense: 0px !important; }</style>\n'
            html = page.read_text(encoding="utf-8").replace("<script", head + "<script", 1)
            act = ACTS.get(q.get("act", ""), "")
            # cdp_shot.js waits for this mark; a surface script that throws names itself instead.
            html = html.replace("</body>", f"<script type=module>try {{ {PRE}{act}\nawait document.fonts.ready; await sleep(300); window.__SHOT_DONE__ = 'ok'; }}"
                                " catch (e) { window.__SHOT_DONE__ = String(e); }</script></body>")
            return self._send(html.encode("utf-8"), "text/html; charset=utf-8")
        return super().do_GET()

    def _send(self, body, ctype):
        self.send_response(200)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *a):
        pass


def every_surface():
    # The acts of the other windows only work on their own page.
    paged = {s.split(":", 1)[1]: s for group in GROUPS.values() for s in group if ":" in s}
    paged.update({a: f"video.html:{a}" for a in ACTS if a.startswith("ve")})
    return [paged.get(a, a) for a in ACTS if a not in GROUPS]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--size", default="880x600")
    ap.add_argument("--lang", default="de")
    ap.add_argument("--theme", default="dark")
    ap.add_argument("--scale", default="1")
    ap.add_argument("--out", default=str(REPO / ".tmp" / "shots"))
    ap.add_argument("--text-scale", default="1", help="Windows text size factors to shoot, e.g. 1,1.5")
    ap.add_argument("--forced", action="store_true", help="emulate forced colors (Windows high contrast)")
    ap.add_argument("--tabs", default="3", help="shots taken at the same time")
    ap.add_argument("surfaces", nargs="*")
    args = ap.parse_args()
    sizes = args.size.split(",")
    langs = sorted(f.stem for f in (UI / "i18n").glob("*.js") if f.stem != "float") if args.lang == "all" else args.lang.split(",")
    themes = (re.search(r"BUILTIN_THEMES = \[([^\]]*)\]", (UI / "theme.js").read_text(encoding="utf-8"))
              .group(1).replace('"', "").replace(" ", "").split(",")) if args.theme == "all" else args.theme.split(",")
    scales = args.scale.split(",")
    text_scales = args.text_scale.split(",")
    chrome = find_browser()
    if not chrome:
        print("no browser found, see tests/browser_path.py")
        return 1
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    port = server.server_address[1]
    out = Path(args.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    picked = [x for s in args.surfaces for x in GROUPS.get(s, [s])] if args.surfaces else every_surface()
    jobs = []
    for s, size, lang, theme, scale, ts in itertools.product(dict.fromkeys(picked), sizes, langs, themes, scales, text_scales):
        w, h = size.split("x")
        if ":" in s and s.split(":", 1)[0].endswith(".html"):
            page, act = s.split(":", 1)
        else:
            page, act = (s, "main") if s.endswith(".html") else ("index.html", s)
        # The default theme and scale keep the short file name the tool always wrote.
        extra = ("" if theme == "dark" else f"_{theme}") + ("" if scale == "1" else f"_x{scale}") + ("" if ts == "1" else f"_ts{ts}") + ("_forced" if args.forced else "")
        png = out / f"{Path(page).stem}_{act}_{lang}_{w}x{h}{extra}.png"
        url = f"http://127.0.0.1:{port}/__frame.html?w={w}&h={h}&src={page}%3Flang%3D{lang}%26theme%3D{theme}%26act%3D{act}%26ts%3D{ts}"
        png.unlink(missing_ok=True)
        jobs.append({"url": url, "out": str(png), "width": int(w), "height": int(h), "scale": float(scale), "forced": args.forced})
    # A fresh profile per run: a profile a killed browser still holds blocks the next start.
    work = Path(tempfile.mkdtemp(prefix="shots_"))
    try:
        (work / "jobs.json").write_text(json.dumps(jobs), encoding="utf-8")
        run = subprocess.run(["node", str(Path(__file__).resolve().parent / "cdp_shot.js"), chrome, str(work / "jobs.json"),
                              str(work / "profile"), args.tabs], timeout=90 + 45 * len(jobs), creationflags=0x08000000)
        if run.returncode:
            print("some shots failed")
    except subprocess.TimeoutExpired:
        print("FAILED: timeout")
    finally:
        shutil.rmtree(work, ignore_errors=True)
    server.shutdown()
    return 0


if __name__ == "__main__":
    sys.exit(main())

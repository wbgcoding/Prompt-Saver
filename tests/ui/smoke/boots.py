"""Single-boot suite: one fresh boot of a page per probe, for the checks that only show up during
startup or need their own seeded store."""
import json
import re

from .harness import REPO, unescape, run_chrome
from .arprobe import make_ar_probe
from .boots_startup import (
    SEAL_PROBE, TOUR_FIRSTRUN_PROBE, WRITE_FAIL_PROBE, UPDATE_CONSENT_PROBE,
    DATA_DIR_READONLY_PROBE, DATA_DIR_UNREACHABLE_PROBE, UPDATE_INTERVAL_PROBE,
)
from .boots_vault import (
    SECRET_PROBE, SECRET_RECOVERY_PROBE, EDITOR_DRAFT_PROBE, COMPOSER_DRAFT_PROBE, CHAIN_LOCK_PROBE,
    SECRET_VIEWS_PROBE,
)
from .boots_grid import (
    DRAG_VIEW_PROBE, ONE_VIEW_PROBE, TILE_HOTKEY_BADGE_PROBE, DEMO_PROBE, FOLDER_WORDING_PROBE, PILL_WORDING_PROBE,
    FOLDER_DRAGOUT_PROBE, FLOAT_SCALE_RACE_PROBE, PARKED_BADGE_PROBE, FLOAT_RECALL_PROBE,
    CAP_NEEDS_ADMIN_PROBE,
)
from .boots_dialogs import (
    WHATS_NEW_PROBE, LICENSES_PROBE, EXTRA_CLIPS_MAX_PROBE, RETENTION_PANEL_PROBE,
)


def run(browser, tmp):
    failed = 0
    # 420: dragging a grid tile onto a view tab. Its own boot, same reasoning
    # as the restore-dialog and store-sealing runs below: window.__DRAG_VIEW_TEST__
    # shrinks "work" to its own single cell so the probe can fill and exhaust
    # it cheaply, a shape the main sweep above never sets up.
    side = tmp / "ui" / "drag-view.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script",
                 '<script>window.__DRAG_VIEW_TEST__ = true; window.__SEED_SETTINGS__ = { ui_flags: { multiViewPrompt: true } };</script>\n'
                 '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", DRAG_VIEW_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-drag-view', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- drag a tile onto a view tab")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    ar_probe = make_ar_probe(browser, tmp)
    failed += ar_probe('v1', 'one view per prompt: Ctrl drop and "Add to view" move while multiple views are off', 'index', '1000x780', '', ONE_VIEW_PROBE)
    if not errs:
        print("   ok")

    # The store-sealing warning, both ways round. Its own boot each time: the
    # dialog only ever opens during startup, so it cannot be reached by walking
    # an already-running page. Wide enough that the settings dialog is not also
    # fighting for room; the small-window layout is the main sweep's job.
    for sealed in (False, True):
        tag = "sealed" if sealed else "unsealed"
        side = tmp / "ui" / f"seal-{tag}.html"
        side.write_text(
            (REPO / "ui" / "index.html").read_text(encoding="utf-8")
            .replace("<script",
                     f'<script>window.__STORE_SEALED__ = {str(sealed).lower()};</script>\n'
                     '<script src="tauri_stub.js"></script>\n<script', 1)
            .replace("</body>", SEAL_PROBE + "</body>"),
            encoding="utf-8")
        proc = run_chrome(browser, tmp / ('profile-seal-%s' % tag), "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- store sealing ({tag} store)")
        for e in errs:
            print(f"   FAIL: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")

    # 390/455: the first-run tour, both ways out (Finish and Skip write nothing but tourSeen).
    # Its own boot each time, same reasoning as the store-sealing pair above.
    for mode in ("finish", "skip"):
        side = tmp / "ui" / f"tour-firstrun-{mode}.html"
        side.write_text(
            (REPO / "ui" / "index.html").read_text(encoding="utf-8")
            .replace("<script",
                     f'<script>window.__TOUR_FIRSTRUN_TEST__ = true; window.__TOUR_FIRSTRUN_MODE__ = "{mode}";</script>\n'
                     '<script src="tauri_stub.js"></script>\n<script', 1)
            .replace("</body>", TOUR_FIRSTRUN_PROBE + "</body>"),
            encoding="utf-8")
        proc = run_chrome(browser, tmp / ('profile-tour-firstrun-%s' % mode), "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- first-run tour closes without writing settings ({mode})")
        for e in errs:
            print(f"   FAIL: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")

    # 458: a confidential entry, locked then unlocked -- its own boot, same
    # reasoning as the store-sealing pair above (the fixture needs its own
    # dedicated prompt and a vault state the main sweep never sets up).
    side = tmp / "ui" / "secret.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script",
                 '<script>window.__SECRET_TEST__ = true; window.__SECRET_PRECONFIGURED__ = true;'
                 ' window.__SECRET_EXPIRES_MS__ = 3000;</script>\n'
                 '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", SECRET_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-secret', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- confidential prompt: locked bar, password prompt, unlock")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # The vault timing out under an open editor or compare view.
    for scenario in ("clean", "dirty", "compare"):
        side = tmp / "ui" / f"secret-views-{scenario}.html"
        side.write_text(
            (REPO / "ui" / "index.html").read_text(encoding="utf-8")
            .replace("<script",
                     '<script>window.__SECRET_TEST__ = true; window.__SECRET_PRECONFIGURED__ = true;'
                     ' window.__SECRET_EXPIRES_MS__ = 3000;</script>\n'
                     '<script src="tauri_stub.js"></script>\n<script', 1)
            .replace("</body>", SECRET_VIEWS_PROBE.replace("__SCENARIO__", scenario) + "</body>"),
            encoding="utf-8")
        proc = run_chrome(browser, tmp / f"profile-secret-views-{scenario}", "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- vault locks under an open view ({scenario})")
        for e in errs:
            print(f"   FAIL: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")

    # A chain holding a confidential step when the vault locks again.
    side = tmp / "ui" / "chain-lock.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script",
                 '<script>window.__SECRET_TEST__ = true; window.__SECRET_PRECONFIGURED__ = true;'
                 ' window.__SECRET_EXPIRES_MS__ = 3000;</script>\n'
                 '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", CHAIN_LOCK_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-chain-lock', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- chain with a confidential step: locked vault asks before writing")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # Recovery file scenarios: own boots with the stub's vault in a given state.
    for scenario, flags in (
        ("offer", "window.__SECRET_PRECONFIGURED__ = true; window.__SECRET_NOT_OFFERED__ = true;"),
        ("setup", ""),
        ("card", "window.__SECRET_PRECONFIGURED__ = true; window.__SECRET_NOT_OFFERED__ = true;"),
        ("file", "window.__SECRET_PRECONFIGURED__ = true; window.__SECRET_HAS_RECOVERY__ = true;"),
        ("wrongfile", "window.__SECRET_PRECONFIGURED__ = true; window.__SECRET_HAS_RECOVERY__ = true;"
                      " window.__RECOVERY_FAIL__ = 'wrong-recovery';"),
    ):
        side = tmp / "ui" / f"secret-recovery-{scenario}.html"
        side.write_text(
            (REPO / "ui" / "index.html").read_text(encoding="utf-8")
            .replace("<script",
                     f'<script>window.__SECRET_TEST__ = true; {flags}</script>\n'
                     '<script src="tauri_stub.js"></script>\n<script', 1)
            .replace("</body>", SECRET_RECOVERY_PROBE.replace("__SCENARIO__", scenario) + "</body>"),
            encoding="utf-8")
        proc = run_chrome(browser, tmp / f'profile-secret-recovery-{scenario}', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- confidential recovery file: {scenario}")
        for e in errs:
            print(f"   FAIL: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")

    # 276: the settings-write-failure notice, both ways round -- same reasoning
    # as the store-sealing pair above (its own boot, since the startup dialog
    # only ever opens during startup).
    for wfailed in (True, False):
        tag = "failed" if wfailed else "ok"
        side = tmp / "ui" / f"writefail-{tag}.html"
        side.write_text(
            (REPO / "ui" / "index.html").read_text(encoding="utf-8")
            .replace("<script",
                     f'<script>window.__SETTINGS_WRITE_FAILED__ = {str(wfailed).lower()};</script>\n'
                     '<script src="tauri_stub.js"></script>\n<script', 1)
            .replace("</body>", WRITE_FAIL_PROBE + "</body>"),
            encoding="utf-8")
        proc = run_chrome(browser, tmp / ('profile-writefail-%s' % tag), "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- settings write ({tag})")
        for e in errs:
            print(f"   FAIL: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")

    # 838: the first-launch update question, one boot per answer (No, Yes, Escape).
    for mode in ("no", "yes", "escape"):
        side = tmp / "ui" / f"update-consent-{mode}.html"
        side.write_text(
            (REPO / "ui" / "index.html").read_text(encoding="utf-8")
            .replace("<script",
                     f'<script>window.__UPDATE_CONSENT_TEST__ = true; window.__UPDATE_CONSENT_MODE__ = "{mode}";</script>\n'
                     '<script src="tauri_stub.js"></script>\n<script', 1)
            .replace("</body>", UPDATE_CONSENT_PROBE + "</body>"),
            encoding="utf-8")
        proc = run_chrome(browser, tmp / ('profile-update-consent-%s' % mode), "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- update consent question ({mode})")
        for e in errs:
            print(f"   FAIL: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")

    # The data-folder lock: a fresh foreign lock opens the store read-only
    # and says so in a persistent line, same two-boot shape as the pair above.
    for ro in (True, False):
        tag = "read-only" if ro else "writable"
        side = tmp / "ui" / f"ddlock-{tag}.html"
        extra = (
            f'<script>window.__DATA_DIR_READONLY__ = {str(ro).lower()};'
            f'window.__DATA_DIR_OTHER_HOST__ = "OTHER-PC";</script>\n'
            '<script src="tauri_stub.js"></script>\n<script'
        )
        side.write_text(
            (REPO / "ui" / "index.html").read_text(encoding="utf-8")
            .replace("<script", extra, 1)
            .replace("</body>", DATA_DIR_READONLY_PROBE + "</body>"),
            encoding="utf-8")
        proc = run_chrome(browser, tmp / ('profile-ddlock-%s' % tag), "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- data folder lock ({tag})")
        for e in errs:
            print(f"   FAIL: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")

    # A custom data folder that could not be reached at start: the session runs on the
    # default folder and a persistent banner names the folder that was skipped.
    for dead in (True, False):
        tag = "unreachable" if dead else "reached"
        side = tmp / "ui" / f"ddun-{tag}.html"
        extra = (
            (f'<script>window.__DATA_DIR_UNREACHABLE__ = "Z:\\\\Backup Stick\\\\Prompts";</script>\n' if dead else '')
            + '<script src="tauri_stub.js"></script>\n<script'
        )
        side.write_text(
            (REPO / "ui" / "index.html").read_text(encoding="utf-8")
            .replace("<script", extra, 1)
            .replace("</body>", DATA_DIR_UNREACHABLE_PROBE + "</body>"),
            encoding="utf-8")
        proc = run_chrome(browser, tmp / ('profile-ddun-%s' % tag), "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- data folder unreachable ({tag})")
        for e in errs:
            print(f"   FAIL: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")

    # 375/483: the grid-folder and pill-folder "ungroup" menu
    # entries must all read and look the same -- two separate boots (the
    # pill is its own window, same reasoning as the FOLDER_PROBE run
    # above), then the pill's reading is checked against the grid
    # folder's here in Python since the two never share a page.
    side = tmp / "ui" / "folder-wording.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", FOLDER_WORDING_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-folder-wording', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\{.*?\})</pre>', proc.stdout, re.S)
    result = json.loads(unescape(m.group(1))) if m else {"errs": ["no probe result"], "gridDissolve": None}
    errs = list(result.get("errs") or [])
    grid_dissolve = result.get("gridDissolve")

    # Written as "folder.html" itself, not a differently-named copy: the
    # window reads its own filename off location.pathname to decide it is
    # the folder window (same as the FOLDER_PROBE boot above), so a
    # renamed file would load the wrong fixture.
    side = tmp / "ui" / "folder.html"
    side.write_text(
        (REPO / "ui" / "folder.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", PILL_WORDING_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-pill-wording', "520,420", 15000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\{.*?\})</pre>', proc.stdout, re.S)
    pill_result = json.loads(unescape(m.group(1))) if m else {"errs": ["no probe result"], "pillDissolve": None}
    errs.extend(pill_result.get("errs") or [])
    pill_dissolve = pill_result.get("pillDissolve")

    if grid_dissolve and pill_dissolve:
        if grid_dissolve.get("label") != pill_dissolve.get("label"):
            errs.append(
                '483: the pill folder and grid folder ungroup entries read differently ("' +
                str(pill_dissolve.get("label")) + '" vs "' + str(grid_dissolve.get("label")) + '")'
            )
        if not pill_dissolve.get("icon") or pill_dissolve.get("icon") != grid_dissolve.get("icon"):
            errs.append("483: the pill folder and grid folder ungroup entries do not share the same icon markup")

    print("-- folder ungroup wording")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # 376: the tile hotkey badge, its wording and the live flag toggle.
    side = tmp / "ui" / "tile-hotkey-badge.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", TILE_HOTKEY_BADGE_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-tile-hotkey-badge', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- tile hotkey badge")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # 459: demo mode's marker banner, and that the window offers no switch for it.
    side = tmp / "ui" / "demo-mode.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script",
                 '<script>window.__DEMO_TEST__ = true;</script>\n'
                 '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", DEMO_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-demo-mode', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- demo mode")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # 378: an elevation attempt refused because the account can never
    # elevate gets its own message and no retry button; a real transient
    # refusal keeps its retry button.
    side = tmp / "ui" / "cap-needs-admin.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", CAP_NEEDS_ADMIN_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-cap-needs-admin', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- OCR/voice elevation: no admin rights vs transient failure")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # 404: whats-new toast, window, About-dialog entry and GitHub refresh.
    side = tmp / "ui" / "whats-new.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", WHATS_NEW_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-whats-new', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- whats new: toast, window, About entry, GitHub button")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # 451: third-party license list in the About window.
    side = tmp / "ui" / "licenses.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", LICENSES_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-licenses', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- third-party license list in the About window")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # 411: the parked marker, once on the pill and once on the folder icon --
    # both windows read the same window.__FLOAT_PARKED__ fixture off the
    # stub, so one probe body covers both boots.
    for name, size in (("floating.html", (240, 60)), ("folder.html", (520, 420))):
        w, h = size
        side = tmp / "ui" / f"parked-{name}"
        side.write_text(
            (REPO / "ui" / name).read_text(encoding="utf-8")
            .replace("<script",
                     '<script>window.__FLOAT_PARKED__ = true;</script>\n'
                     '<script src="tauri_stub.js"></script>\n<script', 1)
            .replace("</body>", PARKED_BADGE_PROBE + "</body>"),
            encoding="utf-8")
        proc = run_chrome(browser, tmp / ('profile-parked-%s' % name), f"{w},{h}", 15000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- parked marker ({name})")
        for e in errs:
            print(f"   FAIL: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")

    # 411: the float-recall expert action.
    side = tmp / "ui" / "float-recall.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", FLOAT_RECALL_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-float-recall', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- float-recall expert action")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # 475: the video editor's extra-source limit reads its own expert value
    # instead of a fixed constant. Its own boot, same reasoning as the
    # restore-dialog and float-recall runs above.
    side = tmp / "ui" / "extra-clips-max.html"
    side.write_text(
        (REPO / "ui" / "video.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", EXTRA_CLIPS_MAX_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-extra-clips-max', "1130,860", 30000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- video editor extra-source limit as an expert value")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # 413: the retention overview in the statistics/backups window -- row
    # order, amount wording, jump-to-setting and a cleanup button's round
    # trip. Its own boot, same reasoning as the other backups-dialog runs.
    side = tmp / "ui" / "retention-panel.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", RETENTION_PANEL_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-retention-panel', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- retention overview in the statistics/backups window")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # 443: editor draft autosave -- a crash draft found at boot, the
    # one-time recovery question, declining it, and a later ordinary
    # editor open never re-asking.
    side = tmp / "ui" / "editor-draft.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", EDITOR_DRAFT_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-editor-draft', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- editor draft: crash recovery offered once, decline discards it")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # The bottom composer field keeps its text across a crash or restart.
    side = tmp / "ui" / "composer-draft.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", COMPOSER_DRAFT_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-composer-draft', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- composer draft: restored at boot, saved while typing, removed when cleared")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # 646: the Auto update switch is the one way to turn checks off and nothing
    # here asks the backend to check for an update.
    side = tmp / "ui" / "update-interval.html"
    side.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", UPDATE_INTERVAL_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-update-interval', "1000,780", 45000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- auto update switch")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")

    # Folder window with drag-out on: a modifier-click without movement copies.
    side = tmp / "ui" / "folder-dragout.html"
    side.write_text(
        (REPO / "ui" / "folder.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", FOLDER_DRAGOUT_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-folder-dragout', "520,420", 15000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- folder window: modifier-click without movement copies")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")
    # Pill window: Escape during an in-flight size change throws nothing.
    side = tmp / "ui" / "floating-scale-race.html"
    side.write_text(
        (REPO / "ui" / "floating.html").read_text(encoding="utf-8")
        .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
        .replace("</body>", FLOAT_SCALE_RACE_PROBE + "</body>"),
        encoding="utf-8")
    proc = run_chrome(browser, tmp / 'profile-float-scale-race', "240,60", 15000, side.as_uri(), 180, done_marker='<pre id="SMOKE">')
    m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
    errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
    print("-- pill window: closing the menu during a size change")
    for e in errs:
        print(f"   FAIL: {e}")
    failed += len(errs)
    if not errs:
        print("   ok")
    return failed

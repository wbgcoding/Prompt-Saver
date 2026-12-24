"""Side-window suite: floating pill, snip, folder, vars, launcher, tray, recorder bar and camera windows,
each booted on its own with a probe injected."""
import json
import re
import shutil
import subprocess

from .harness import REPO, unescape, run_chrome
from .side_windows_pill import FLOAT_PROBE, FLOAT_VARS_PROBE, FOLDER_PROBE, VARS_PROBE
from .side_windows_snip import PICK_PROBE, REGION_PROBE
from .side_windows_launcher import (
    LAUNCHER_PROBE, LAUNCHER_PREFILL_PROBE, LAUNCHER_MD_STUB, LAUNCHER_MD_PROBE, TRAY_PROBE,
    RECBAR_PROBE,
)
from .side_windows_camera import (
    CAMERA_STUB, CAMERA_PROBE, CAMERA_DIRFAIL_STUB, CAMERA_DIRFAIL_PROBE, CAMERA_REC_STUB,
    CAMERA_REC_PROBE,
)


# Real capture devices (the browser's fake ones) need real time, so this one is a node driver.
def camera_fake_devices(browser):
    proc = subprocess.run(["node", str(REPO / "tests" / "ui" / "smoke" / "camera_mic.js"), str(browser)],
                          capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=150,
                          creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    lines = proc.stdout.strip().splitlines()
    errs = json.loads(lines[-1]) if lines else ["no probe result"]
    print("-- camera window with fake devices")
    for e in errs:
        print(f"   FAIL: {e}")
    if not errs:
        print("   ok")
    return len(errs)


def run(browser, tmp):
    failed = 0
    # Each secondary window carries the only coverage its own UI can get: the
    # pill drag/merge, the colour picker and the whole folder window live here
    # and nowhere else.
    for name, size, probe, budget in (
            ("floating.html", (240, 60), FLOAT_PROBE, 15000),
            ("floating_vars.html", (240, 60), FLOAT_VARS_PROBE, 15000),
            ("floating_plain.html", (240, 60), FLOAT_VARS_PROBE, 15000),
            ("snip.html", (1280, 800), PICK_PROBE + REGION_PROBE, 28000),
            ("folder.html", (520, 420), FOLDER_PROBE, 15000),
            ("vars.html", (340, 250), VARS_PROBE, 15000),
            ("launcher.html", (560, 420), LAUNCHER_PROBE, 15000),
            ("launcher_prefill.html", (560, 420), LAUNCHER_PREFILL_PROBE, 15000),
            ("launcher_md.html", (560, 420), LAUNCHER_MD_STUB + LAUNCHER_MD_PROBE, 15000),
            ("tray.html", (240, 370), TRAY_PROBE, 15000),  # 271 px of content (the backend sizes the window the same way) plus the headless frame
            ("recbar.html", (320, 56), RECBAR_PROBE, 15000),
            ("camera.html", (420, 620), CAMERA_STUB + CAMERA_PROBE, 15000),
            ("camera_dirfail.html", (420, 620), CAMERA_STUB + CAMERA_DIRFAIL_STUB + CAMERA_DIRFAIL_PROBE, 15000),
            ("camera_rec.html", (420, 620), CAMERA_REC_STUB + CAMERA_REC_PROBE, 30000)):
        if name in ("camera_rec.html", "camera_dirfail.html"):
            shutil.copyfile(REPO / "ui" / "camera.html", tmp / "ui" / name)
        if name in ("floating_vars.html", "floating_plain.html"):
            pid = "p1" if name == "floating_vars.html" else "p0"
            (tmp / "ui" / name).write_text(
                (REPO / "ui" / "floating.html").read_text(encoding="utf-8")
                .replace("<script", '<script>window.__FLOAT_PROMPT_ID__ = "%s";</script>\n<script' % pid, 1),
                encoding="utf-8")
        if name in ("launcher_prefill.html", "launcher_md.html"):
            shutil.copyfile(REPO / "ui" / "launcher.html", tmp / "ui" / name)
        side = tmp / "ui" / name
        side.write_text(
            side.read_text(encoding="utf-8")
            .replace("<script", '<script src="tauri_stub.js"></script>\n<script', 1)
            .replace("</body>", probe + "</body>"),
            encoding="utf-8")
        proc = run_chrome(browser, tmp / ('profile-%s' % name), f"{size[0]},{size[1]}", budget, side.as_uri(), 180,
                           done_marker='<pre id="SMOKE">')
        m = re.search(r'<pre id="SMOKE">(\[.*?\])</pre>', proc.stdout, re.S)
        errs = json.loads(unescape(m.group(1))) if m else ["no probe result"]
        print(f"-- {name}")
        for e in errs:
            print(f"   FAIL JS error: {e}")
        failed += len(errs)
        if not errs:
            print("   ok")
    failed += camera_fake_devices(browser)
    return failed

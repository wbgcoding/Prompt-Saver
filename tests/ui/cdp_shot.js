// One screenshot of a page in headless Chrome/Edge with a CSS media feature emulated over the
// DevTools protocol (the command line has no switch for forced colours).
// Run:  node tests/ui/cdp_shot.js <browser.exe> <url> <out.png> <width> <height> <scale> <profile-dir> [feature=value ...]
// Used by tests/ui/shots.py --forced.  Exit: 0 = file written, 1 = failed.
const { spawn, execFileSync } = require("child_process");
const fs = require("fs");

const [browser, url, out, width, height, scale, profile, ...features] = process.argv.slice(2);
const emulated = (features.length ? features : ["forced-colors=active"]).map((f) => {
  const [name, value] = f.split("=");
  return { name, value };
});
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
process.exitCode = 1; // a run that never reaches its end (silent browser, empty event loop) fails
const port = 9300 + Math.floor(Math.random() * 600);
let child = null;

// The browser keeps helper processes that hold the profile folder: end the whole tree.
function killBrowser() {
  if (!child) return;
  try { execFileSync("taskkill", ["/PID", String(child.pid), "/T", "/F"], { stdio: "ignore", windowsHide: true }); } catch { /* already gone */ }
}

async function main() {
  child = spawn(browser, [
    "--headless=new", "--disable-gpu", `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
    "--no-first-run", "about:blank",
  ], { stdio: "ignore", windowsHide: true });
  try {
    let info = null;
    for (let i = 0; i < 100 && !info; i++) {
      await sleep(150);
      try { info = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json(); } catch { /* not up yet */ }
    }
    if (!info) throw new Error("the browser did not open its debugging port");
    const ws = new WebSocket(info.webSocketDebuggerUrl);
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error("websocket")); });
    let next = 0;
    const pending = new Map();
    const waiters = [];
    ws.onmessage = (ev) => {
      const msg = JSON.parse(ev.data);
      if (msg.id && pending.has(msg.id)) {
        const { res, rej } = pending.get(msg.id);
        pending.delete(msg.id);
        msg.error ? rej(new Error(msg.error.message)) : res(msg.result);
      } else if (msg.method) {
        waiters.forEach((w) => w(msg));
      }
    };
    // A browser that died or went silent rejects every open command, so the finally below ends its tree.
    ws.onclose = () => {
      for (const { rej } of pending.values()) rej(new Error("devtools socket closed"));
      pending.clear();
    };
    const send = (method, params = {}, sessionId) => new Promise((res, rej) => {
      const id = ++next;
      const timer = setTimeout(() => { pending.delete(id); rej(new Error(`devtools ${method} timed out`)); }, 30000);
      pending.set(id, { res: (v) => { clearTimeout(timer); res(v); }, rej: (e) => { clearTimeout(timer); rej(e); } });
      ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
    });
    const { targetId } = await send("Target.createTarget", { url: "about:blank" });
    const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
    const page = (method, params) => send(method, params, sessionId);
    await page("Page.enable");
    await page("Emulation.setEmulatedMedia", { features: emulated });
    await page("Emulation.setDeviceMetricsOverride", {
      width: Number(width), height: Number(height), deviceScaleFactor: Number(scale), mobile: false,
    });
    const loaded = new Promise((res) => waiters.push((m) => { if (m.method === "Page.loadEventFired") res(); }));
    await page("Page.navigate", { url });
    await Promise.race([loaded, sleep(15000)]);
    await sleep(3500); // the surface scripts of shots.py open their dialogs after short waits
    const shot = await page("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(out, Buffer.from(shot.data, "base64"));
    ws.close();
  } finally {
    killBrowser();
  }
}

// An overall deadline below the 120 s the caller allows, so the browser tree never outlives node.
setTimeout(() => { console.error("deadline exceeded"); killBrowser(); process.exit(1); }, 100000);

main().then(() => process.exit(0)).catch((e) => { console.error(String(e)); process.exit(1); });

// Screenshots of many pages in one headless browser over the DevTools protocol, each in its
// own tab. The page says when its surface is open (window.__SHOT_DONE__, set by shots.py).
// Run:  node tests/ui/cdp_shot.js <browser.exe> <jobs.json> <profile-dir> [tabs]
// A job is { url, out, width, height, scale, forced }.  Prints one line per file.
// Used by tests/ui/shots.py.  Exit: 0 = every file written, 1 = at least one failed.
const { spawn, execFileSync } = require("child_process");
const fs = require("fs");
const { headlessArgs } = require("../browser_path");

const [browser, jobFile, profile, tabs = "3"] = process.argv.slice(2);
const jobs = JSON.parse(fs.readFileSync(jobFile, "utf8"));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const SHOT_LIMIT_MS = 45000;
process.exitCode = 1; // a run that never reaches its end (silent browser, empty event loop) fails
const port = 9300 + Math.floor(Math.random() * 600);
let child = null;

// The browser keeps helper processes that hold the profile folder: end the whole tree.
function killBrowser() {
  if (!child) return;
  try { execFileSync("taskkill", ["/PID", String(child.pid), "/T", "/F"], { stdio: "ignore", windowsHide: true }); } catch { /* already gone */ }
}

async function connect() {
  child = spawn(browser, [
    ...headlessArgs(browser), "--disable-gpu", `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
    "--no-first-run", "--disable-background-timer-throttling", "--disable-renderer-backgrounding",
    "--disable-backgrounding-occluded-windows", "about:blank",
  ], { stdio: "ignore", windowsHide: true });
  let info = null;
  for (let i = 0; i < 200 && !info; i++) {
    await sleep(150);
    try { info = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json(); } catch { /* not up yet */ }
  }
  if (!info) throw new Error("the browser did not open its debugging port");
  const ws = new WebSocket(info.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error("websocket")); });
  let next = 0;
  const pending = new Map();
  ws.onmessage = (ev) => {
    const msg = JSON.parse(ev.data);
    const open = msg.id && pending.get(msg.id);
    if (!open) return;
    pending.delete(msg.id);
    if (msg.error) open.rej(new Error(msg.error.message));
    else open.res(msg.result);
  };
  // A browser that died or went silent rejects every open command, so the run ends with its tree.
  ws.onclose = () => {
    for (const { rej } of pending.values()) rej(new Error("devtools socket closed"));
    pending.clear();
  };
  return (method, params = {}, sessionId) => new Promise((res, rej) => {
    const id = ++next;
    const timer = setTimeout(() => { pending.delete(id); rej(new Error(`devtools ${method} timed out`)); }, 30000);
    pending.set(id, { res: (v) => { clearTimeout(timer); res(v); }, rej: (e) => { clearTimeout(timer); rej(e); } });
    ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
  });
}

async function shoot(send, job) {
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  try {
    const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
    const page = (method, params) => send(method, params, sessionId);
    await page("Page.enable");
    // Every tab counts as the focused one, so focus rings and carets show as in the real window.
    await page("Emulation.setFocusEmulationEnabled", { enabled: true });
    // Without motion a picture never catches a dialog or a banner halfway in.
    const features = [{ name: "prefers-reduced-motion", value: "reduce" }];
    if (job.forced) features.push({ name: "forced-colors", value: "active" });
    await page("Emulation.setEmulatedMedia", { features });
    await page("Emulation.setDeviceMetricsOverride", {
      width: job.width, height: job.height, deviceScaleFactor: job.scale, mobile: false,
    });
    await page("Page.navigate", { url: job.url });
    const end = Date.now() + SHOT_LIMIT_MS;
    let done = false;
    while (!done) {
      if (Date.now() > end) throw new Error("the surface never opened");
      await sleep(150);
      const { result } = await page("Runtime.evaluate", { expression: "document.querySelector('iframe')?.contentWindow.__SHOT_DONE__ || ''" }).catch(() => ({ result: {} }));
      done = result.value;
    }
    if (done !== "ok") throw new Error(done);
    const shot = await page("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(job.out, Buffer.from(shot.data, "base64"));
  } finally {
    await send("Target.closeTarget", { targetId }).catch(() => {});
  }
}

async function main() {
  let failed = 0;
  try {
    const send = await connect();
    const queue = [...jobs];
    const lane = async () => {
      for (let job = queue.shift(); job; job = queue.shift()) {
        try {
          await shoot(send, job);
          console.log(job.out);
        } catch (e) {
          failed++;
          console.log(`FAILED ${job.out}: ${e.message}`);
        }
      }
    };
    await Promise.all(Array.from({ length: Math.max(1, Number(tabs)) }, lane));
  } finally {
    killBrowser();
  }
  return failed;
}

// An overall deadline below the one shots.py sets, so the browser tree never outlives node.
setTimeout(() => { console.error("deadline exceeded"); killBrowser(); process.exit(1); }, 60000 + jobs.length * SHOT_LIMIT_MS);

main().then((failed) => process.exit(failed ? 1 : 0)).catch((e) => { console.error(String(e)); process.exit(1); });

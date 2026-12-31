// The camera window in a real browser with fake capture devices and no prior grant: access is
// given only when the page asks for it, as the app's permission handler does. Picking the
// microphone has to yield an audio track, and the list shows names afterwards.
// Virtual time does not drive capture, so this runs over the DevTools protocol.
// Run:  node tests/ui/smoke/camera_mic.js <browser.exe>    Exit: 0 = clean, 1 = problems.
const { spawn, execFileSync } = require("child_process");
const fs = require("fs");
const http = require("http");
const os = require("os");
const path = require("path");
const { headlessArgs, isShell } = require("../../browser_path");

const browser = process.argv[2];
const ui = path.join(__dirname, "..", "..", "..", "ui");
const stub = path.join(__dirname, "..", "tauri_stub.js");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };

// Every request for capture first asks the driver for the permission of exactly those devices.
const ASK_FIRST = `
  const real = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
  navigator.mediaDevices.getUserMedia = async (c) => {
    await new Promise((done) => { window.__granted = done; window.askPermission(JSON.stringify(!!c.audio)); });
    return real(c);
  };`;

const PROBE = `(async () => {
  const errs = [];
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (fn) => { for (let i = 0; i < 100 && !(await fn()); i++) await sleep(50); return fn(); };
  const select = document.getElementById("cam-audio-select");
  const preview = document.getElementById("cam-preview");
  const cameras = [];
  window.__TAURI__.event.emit = async (name, payload) => { if (name === "camera-devices") cameras.push(payload); };
  await until(() => document.getElementById("cam-start-btn").textContent.trim());
  window.__FIRE__("camera-permission-ready", null);
  if (!(await until(() => preview.srcObject && select.options.length > 1))) return ["no preview or no microphone entry"];
  select.value = select.options[1].value;
  select.dispatchEvent(new Event("change"));
  if (!(await until(() => preview.srcObject && preview.srcObject.getAudioTracks().length === 1)))
    errs.push("picking the microphone gave no audio track (value '" + select.value + "')");
  const named = () => [...select.options].slice(1).every((o) => o.value && o.value !== "any-mic" && /Fake/.test(o.textContent));
  if (!(await until(named))) errs.push("microphone names are missing: " + [...select.options].map((o) => o.textContent).join(", "));
  if (select.selectedIndex < 1) errs.push("no microphone is selected after the grant");
  const stored = async () => (await window.__TAURI__.core.invoke("get_settings")).ui_texts || {};
  if (!(await until(async () => { const s = await stored(); return s.cameraMic && /Fake/.test(s.cameraMicName || ""); })))
    errs.push("the picked microphone is not remembered: " + JSON.stringify(await stored()));
  if (!(await until(() => cameras.length && cameras.at(-1).every((c) => c.id && c.name)))) errs.push("no camera list was reported");
  return errs;
})()`;

// The only files the page may ask for, by their address.
const FILES = new Map(fs.readdirSync(ui, { recursive: true, withFileTypes: true }).filter((e) => e.isFile())
  .map((e) => path.join(e.parentPath || e.path, e.name))
  .map((file) => [path.relative(ui, file).split(path.sep).join("/"), file]));
FILES.set("tauri_stub.js", stub);

async function main() {
  const server = http.createServer((req, res) => {
    const name = decodeURIComponent(req.url.split("?")[0]).slice(1);
    const file = FILES.get(name);
    if (!file) { res.statusCode = 404; res.end(); return; }
    let body = fs.readFileSync(file);
    if (name === "camera.html") body = body.toString().replace("<script", '<script src="tauri_stub.js"></script>\n<script');
    res.setHeader("content-type", TYPES[path.extname(file)] || "application/octet-stream");
    res.end(body);
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const origin = `http://127.0.0.1:${server.address().port}`;
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), "ps-smoke-cam-"));
  const child = spawn(browser, [
    ...headlessArgs(browser), "--disable-gpu", "--no-first-run", "--remote-debugging-port=0",
    `--user-data-dir=${profile}`, "--use-fake-device-for-media-stream",
    // A headless shell answers a granted capture with NotSupportedError unless its own media
    // prompt is stood in for, so there the grant alone does not gate the access.
    ...(isShell(browser) ? ["--use-fake-ui-for-media-stream"] : []), "about:blank",
  ], { stdio: "ignore", windowsHide: true });
  try {
    let address = null;
    for (let i = 0; i < 100 && !address; i++) {
      await sleep(150);
      try {
        const [port, route] = fs.readFileSync(path.join(profile, "DevToolsActivePort"), "utf8").split("\n");
        if (route) address = `ws://127.0.0.1:${port}${route}`;
      } catch { /* not written yet */ }
    }
    if (!address) throw new Error("the browser did not open its debugging port");
    const ws = new WebSocket(address);
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error("websocket")); });
    let next = 0;
    let session = null;
    const pending = new Map();
    const send = (method, params = {}, sessionId = session) => new Promise((res, rej) => {
      const id = ++next;
      pending.set(id, { res, rej });
      ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
    });
    const granted = new Set();
    ws.onmessage = async (event) => {
      const msg = JSON.parse(event.data);
      if (pending.has(msg.id)) {
        const { res, rej } = pending.get(msg.id);
        pending.delete(msg.id);
        msg.error ? rej(new Error(msg.error.message)) : res(msg.result);
      } else if (msg.method === "Runtime.bindingCalled") {
        granted.add("videoCapture");
        if (JSON.parse(msg.params.payload)) granted.add("audioCapture");
        await send("Browser.grantPermissions", { origin, permissions: [...granted] }, null);
        await send("Runtime.evaluate", { expression: "window.__granted()" });
      }
    };
    const { targetId } = await send("Target.createTarget", { url: "about:blank" });
    ({ sessionId: session } = await send("Target.attachToTarget", { targetId, flatten: true }));
    await send("Runtime.enable");
    await send("Runtime.addBinding", { name: "askPermission" });
    await send("Page.enable");
    await send("Page.addScriptToEvaluateOnNewDocument", { source: ASK_FIRST });
    await send("Page.navigate", { url: `${origin}/camera.html` });
    // A busy machine needs longer than any fixed pause to load the page and its stub.
    const ready = "typeof LISTENERS === 'object' && !!LISTENERS['camera-permission-ready']";
    for (let i = 0; i < 200 && !(await send("Runtime.evaluate", { expression: ready, returnByValue: true })).result.value; i++) await sleep(100);
    const answer = await send("Runtime.evaluate", { expression: PROBE, awaitPromise: true, returnByValue: true });
    ws.close();
    // A thrown Error serialises to {}, which would pass for an empty problem list.
    const failed = answer.exceptionDetails;
    return failed ? [`probe failed: ${failed.exception?.description || failed.exception?.value}`] : answer.result.value;
  } finally {
    // The browser keeps helper processes that hold the profile folder: end the whole tree.
    try { execFileSync("taskkill", ["/PID", String(child.pid), "/T", "/F"], { stdio: "ignore", windowsHide: true }); } catch { /* already gone */ }
    server.close();
    await sleep(500);
    try { fs.rmSync(profile, { recursive: true, force: true }); } catch { /* still locked */ }
  }
}

setTimeout(() => { console.log(JSON.stringify(["deadline exceeded"])); process.exit(1); }, 90000).unref();
main()
  .then((errs) => { console.log(JSON.stringify(errs)); process.exit(errs.length ? 1 : 0); })
  .catch((e) => { console.log(JSON.stringify([String(e)])); process.exit(1); });

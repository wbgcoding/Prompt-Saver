// Minimal window.__TAURI__ stub so the real UI can boot in a plain browser.
// Every backend call is answered with plausible, empty-ish data; anything not
// listed resolves to null. Used by smoke_test.py.
window.__SMOKE_ERRORS__ = [];
window.addEventListener("error", (e) => window.__SMOKE_ERRORS__.push("error: " + (e.error && e.error.stack || e.message)));
window.addEventListener("unhandledrejection", (e) =>
  window.__SMOKE_ERRORS__.push("rejection: " + (e.reason && (e.reason.stack || e.reason.message) || e.reason)));

// Under --virtual-time-budget a native async completion (the canvas PNG encode of toBlob, the
// FileReader read) does not hold the virtual clock, so a probe's sleep can expire before the
// callback arrives. The shim encodes synchronously and answers on a timer, which the virtual
// clock does follow. Only canvas.toBlob + FileReader.readAsDataURL are touched.
(() => {
  // The editor encodes through a worker when createImageBitmap exists; its answer would not hold
  // the virtual clock either, so the page falls back to the shimmed toBlob below. A probe that
  // wants the real route puts the natives back (window.__NATIVE__).
  window.__NATIVE__ = { toBlob: HTMLCanvasElement.prototype.toBlob, createImageBitmap: window.createImageBitmap };
  window.createImageBitmap = undefined;
  HTMLCanvasElement.prototype.toBlob = function (cb, type, quality) {
    const url = this.toDataURL(type, quality);
    const bytes = () => Uint8Array.from(atob(url.slice(url.indexOf(",") + 1)), (c) => c.charCodeAt(0));
    setTimeout(() => cb({ stubDataUrl: url, type: type || "image/png", size: url.length, arrayBuffer: async () => bytes().buffer }), 0);
  };
  const nativeRead = FileReader.prototype.readAsDataURL;
  FileReader.prototype.readAsDataURL = function (blob) {
    if (!blob || !blob.stubDataUrl) return nativeRead.call(this, blob);
    setTimeout(() => {
      Object.defineProperty(this, "result", { value: blob.stubDataUrl, configurable: true });
      if (this.onload) this.onload();
    }, 0);
  };
})();

// F14/F15: one prompt carries every Markdown construct, a fenced block per supported
// language, and the injection attempts the preview must render as literal text.
const MD_SAMPLE = [
  "# Heading one",
  "## Heading two",
  "",
  "Plain text with **bold**, *italic*, `inline code` and a [link](https://example.invalid).",
  "",
  "- first bullet",
  "- second bullet",
  "",
  "1. first step",
  "2. second step",
  "",
  "> quoted line",
  "",
  "---",
  "",
  "```js",
  "// comment",
  "const greet = (name) => `hi ${name}`;",
  "greet(\"world\");",
  "```",
  "",
  "```python",
  "# comment",
  "def greet(name):",
  "    return 'hi'",
  "```",
  "",
  "```html",
  "<!-- comment -->",
  "<a class=\"x\">link</a>",
  "```",
  "",
  "```css",
  "/* comment */",
  ".tile { color: #ff0000; }",
  "```",
  "",
  "```json",
  "{ \"name\": \"demo\", \"ok\": true }",
  "```",
  "",
  "```sql",
  "-- comment",
  "SELECT name FROM prompts;",
  "```",
  "",
  "```bash",
  "# comment",
  "for f in *.txt; do echo ok; done",
  "```",
  "",
  "```rust",
  "// comment",
  "fn main() { let n = 42; }",
  "```",
  "",
  "```",
  "no language tag, stays plain",
  "```",
  "",
  "<script>window.xssRan = 1;</script>",
  "<img src=x onerror=window.xssRan=1>",
  "<b onmouseover=alert(1)>raw html</b>",
  "[click me](javascript:alert(1))",
  "Bare javascript:alert(1) stays text.",
].join("\n");

const PROMPTS = Array.from({ length: 12 }, (_, i) => ({
  id: "p" + i,
  name: "Prompt " + (i + 1),
  // One prompt carries a placeholder so the fill-in dialog gets exercised too;
  // p3 is dynamic-only (must NOT ask) and p5 mixes a choice with a text variable.
  // Text has a default (Hello) so the fill-in dialog's prefill can be checked;
  // Language has none, so the same check also covers the plain, empty case.
  text: i === 1
    ? "Translate {?Text=Hello} into {?Language}."
    : i === 3
      ? "Meeting on {?@date} at {?@time}, {?@weekday} (week {?@week} of {?@month} {?@year}), " +
        "yesterday {?@yesterday}, tomorrow {?@tomorrow}, stamp {?@timestamp}, epoch {?@epoch}, " +
        "by {?@username} ref {?@random} no {?@counter}: {?@clipboard}"
      : i === 5
        ? "Write a {?tone=casual|formal,casual,witty} note about {?Topic}."
        : i === 7
          ? MD_SAMPLE
          : "Example prompt body number " + (i + 1) + ".",
  color: ["#3b82f6", "#ef4444", "#10b981", "#f59e0b"][i % 4],
  favorite: i % 5 === 0,
  // Two shared tags plus untagged prompts, so a filter chip visibly narrows the list.
  tags: i % 3 === 0 ? ["Work"] : i % 3 === 1 ? ["Draft", "Work"] : [],
  // F17: exactly one prompt carries a private note, so the tooltip section and the
  // library search can be checked against a prompt that has none. "Moonshot" appears
  // in no name or body, so a search hit can only have come from the note.
  notes: i === 0 ? "Moonshot idea: ask legal first.\nRewrite the ending." : "",
  // F20: one prompt ships with a bound accelerator so the editor row has something
  // to display; the rest are free, so a capture can be checked against them.
  hotkey: i === 0 ? "CommandOrControl+Shift+9" : "",
  // F22: one prompt points at a file, so a drag-out can be checked against the path
  // payload and its file URI instead of the prompt body. The same prompt that
  // carries the stored preview image below also gets a file here, so there is one
  // fixture where both sit side by side and the preview/attachment hint can fire.
  file_path: i === 9 || i === 11 ? "C:\\Notes\\brief.txt" : "",
  // 400: a video attachment (icon_path, never file_path -- see the Prompt struct
  // comment) with its duration/resolution/size already measured, the way a real
  // attach stores them once. Lets the library/history badge + tooltip probe run
  // without depending on the backfill round trip through a real ffprobe.
  icon_path: i === 2 ? "C:\\Recordings\\ps-smoke-clip.mp4" : "",
  media_duration_ms: i === 2 ? 75000 : 0,
  media_width: i === 2 ? 1280 : 0,
  media_height: i === 2 ? 720 : 0,
  media_size_bytes: i === 2 ? 5242880 : 0,
  // 79: one rotating prompt, so the version-history probe can open an editor that
  // actually has more than one entry (list_versions below gives it real snapshots).
  variants: i === 10 ? ["Example prompt body number 11, second entry.", "Example prompt body number 11, third entry."] : [],
  rotate_mode: "",
  // That same prompt has Auto switched on, so a probe can check that copying it
  // hands the prompt id to copy_text: the thing the backend needs to open an
  // auto-advance session at all.
  rotate_auto: i === 10,
  // One prompt carries a stored image, and carries it the way get_state really
  // hands it over: the FACT plus a revision, never the base64 bytes. The picture
  // itself is fetched per prompt through prompt_image below, so a fixture entry
  // growing an `image` field again would be a regression, not a convenience.
  has_image: i === 11,
  image_rev: i === 11 ? 4242 : 0,
  show_image: i === 11,
}));

// 458: one confidential fixture, added only for the dedicated secret-vault probe
// so every other case keeps seeing exactly the twelve plain prompts above.
// SECRET_REAL_TEXT is what get_state/get_prompt hand back once unlocked; while
// locked they show "" the same way the real backend's slim_prompts blanks it.
const SECRET_REAL_TEXT = "REAL_TEXT_MARKER";
let SECRET_UNLOCKED = false;
let SECRET_CONFIGURED = false;
let SECRET_PASSWORD = null;
// A recovery file was saved / the one-time offer to save one was shown. A vault set up in an
// earlier session counts as offered, unless a page asks for the offer (__SECRET_NOT_OFFERED__).
let SECRET_RECOVERY = false;
let SECRET_RECOVERY_AT = null;
let SECRET_OFFERED = false;
let SECRET_EXPIRES_AT = 0;
// Opening the vault starts the idle timeout when the page asks for one.
function secretOpened() {
  SECRET_UNLOCKED = true;
  const ms = Number(window.__SECRET_EXPIRES_MS__) || 0;
  if (!ms) return;
  SECRET_EXPIRES_AT = Date.now() + ms;
  setTimeout(() => { SECRET_UNLOCKED = false; SECRET_EXPIRES_AT = 0; }, ms);
}
if (window.__SECRET_TEST__) {
  PROMPTS.push({
    id: "psecret", name: "Confidential prompt", text: SECRET_REAL_TEXT, color: "#a855f7",
    favorite: false, tags: [], notes: "", hotkey: "", hotkey_paste: "", file_path: "",
    pdf_page: 0, icon_path: "", caption: "", caption_size: 0, font: "", font_size: 0,
    media_duration_ms: 0, media_width: 0, media_height: 0, media_size_bytes: 0,
    variants: [], rotate_mode: "", rotate_auto: false, has_image: false, image_rev: 0,
    show_image: false, secret: true,
  });
  // Simulates a vault set up in an earlier session: the probe can then exercise
  // the plain unlock dialog (and a wrong password) instead of first-time setup.
  if (window.__SECRET_PRECONFIGURED__) {
    SECRET_CONFIGURED = true;
    SECRET_PASSWORD = "right";
    SECRET_OFFERED = !window.__SECRET_NOT_OFFERED__;
    SECRET_RECOVERY = !!window.__SECRET_HAS_RECOVERY__;
  }
}
// Presents a prompt the way the real backend's slim_prompts does: blanked
// text/variants and locked:true with no session key, the real values once the
// vault has been unlocked. Returns non-secret prompts unchanged.
function presentPrompt(p) {
  if (!p.secret) return p;
  const locked = !SECRET_UNLOCKED;
  return { ...p, text: locked ? "" : p.text, variants: locked ? [] : (p.variants || []), locked };
}

// A valid 1x1 PNG: enough for an <img> to accept and for a probe to compare.
const STUB_IMAGE = "data:image/png;base64," +
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
window.__STUB_IMAGE__ = STUB_IMAGE;
// Where the bytes live in this fixture: id -> data URL, exactly like the backend
// keeping them in the store and handing out one at a time.
const STUB_IMAGES = new Map([["p11", STUB_IMAGE]]);
// Counted so a probe can prove the window asks once per image and then reuses it.
window.__PROMPT_IMAGE_CALLS__ = 0;

const LAYOUT = {};
PROMPTS.forEach((p, i) => { LAYOUT[p.id] = [i % 4, Math.floor(i / 4)]; });

// 32: mirrors Settings.rotate_pos: order-mode pointer per rotating prompt id.
const ROTATE_POS = new Map();

// 91: trash: three items so restore, single purge and empty-all each get their own
// target; t2 is anonymous, exercising the libLabel() fallback.
const TRASH = [
  { id: "t1", name: "Deleted idea", text: "Body of the deleted prompt.", trashed_at: 1750000000, color: "", tags: [], notes: "", hotkey: "", file_path: "" },
  { id: "t2", name: "", text: "Second trashed prompt.", trashed_at: 1750000100, color: "", tags: [], notes: "", hotkey: "", file_path: "" },
  { id: "t3", name: "Third trashed prompt", text: "Body three.", trashed_at: 1750000200, color: "", tags: [], notes: "", hotkey: "", file_path: "" },
];

// 439: recent-messages ring buffer, newest first (mirrors the real backend's
// insert-at-front, filled only through the log_error stub below).
const ERROR_LOG = [];

const SETTINGS = {
  theme: "dark", language: "en", floating: {}, float_scale: {}, video_prefs: {},
  window: null, minimize_to_tray: false, autostart: false, start_minimized: false,
  // F20: the app hotkey is set, so a prompt trying to claim it must be refused.
  always_on_top: false, hotkey: "CommandOrControl+Shift+P", voice_hotkey: "",
  // 343: a real value on each so the "All hotkeys" modal has something to render
  // and format for both of the moved expert-menu rows.
  rec_stop_hotkey: "CommandOrControl+Shift+8", rec_pause_hotkey: "CommandOrControl+Shift+7",
  auto_update: true, skipped_versions: [],
  // The first-launch update question: existing walks see no dialog, the consent
  // boot sets the flag to start from an unanswered profile.
  update_consent: window.__UPDATE_CONSENT_TEST__ ? "unasked" : "yes",
  // Tags, custom themes, view groups and private notes ship off; the stub turns them
  // on so the smoke run covers that UI too. The Markdown preview is deliberately NOT
  // listed; it ships on, and the run proves that.
  // F25 is on too, so the expert menu renders its gated sliders and the folder
  // window has something to draw.
  // F26 is on too, so the pipette shows in the composer bar and its gated expert
  // rows (notation, magnifier zoom) actually render.
  // state.tourSeen: true -- this fixture models an existing, already-onboarded install
  // (a non-empty library, real settings), so the first-run tour must not pop
  // open under every later check the way it would for a genuinely fresh one.
  // snipTextPlate: false models the same kind of existing install, from before
  // the text tool's background became a three-way choice -- its old boolean
  // setting must convert to "none" on read without the user touching anything.
  ui_flags: {
    tags: true, customThemes: true, promptNotes: true, folders: true,
    // The statistics checks read a dashboard that is switched on; a fresh install starts
    // with it off (the dedicated probe seeds that case).
    usageStats: true,
    // An existing install keeps the auto-paste it had; a new one starts with it off.
    autoPaste: true,
    colorPicker: true, snipTextPlate: false, archiveTag: true,
    // 458: off by default like the real flag -- the dedicated secret-vault probe
    // turns it on to reach the editor's confidential toggle. It also turns
    // autoPaste off there: two clicks close together on the same still-locked
    // tile must each open the password dialog, not be read as the unrelated
    // copy-then-paste double-click gesture.
    secretPrompts: !!window.__SECRET_TEST__,
    ...(window.__SECRET_TEST__ ? { autoPaste: false } : {}),
    // 459: models booting straight into an already-active demo session (what a
    // real restart into the sample library looks like from the window's side).
    demoMode: !!window.__DEMO_TEST__,
  },
  // A probe that needs non-default expert values seeds them before this file
  // loads (window.__SEED_UI_VALUES__ / __SEED_UI_TEXTS__); every other run
  // keeps the empty defaults.
  ui_values: { ...(window.__SEED_UI_VALUES__ || {}) }, ui_texts: { ...(window.__SEED_UI_TEXTS__ || {}) },
  // 455/390: the dedicated first-run-tour probe boots with tourSeen unset so maybeOpenFirstRunTour
  // actually opens the draft-buffered path -- every other boot keeps it true, same reasoning as
  // secretPrompts/demoMode above. The app's own memory lives apart from the settings.
  state: { tourSeen: !window.__TOUR_FIRSTRUN_TEST__ },
  dup_ignored: [],
  // 428: p1 also has a canned entry in last_edited_map below, so it is the one
  // fixture with BOTH a copy and an edit timestamp; p2 (untouched) has neither.
  usage: { p1: 3 }, last_used: { p1: 1700000000 },
  example_prompt_ids: [], example_prompt_seeds: {},
  custom_themes: [{ id: "ct1", name: "Neon", base: "dark", vars: { accent: "#ff00aa" } }],
  tile_font: "system", tile_size: 0,
  // Point 419: membership lives in `members`, never derived from `layouts` any
  // more - home carries every prompt (matches the fully-packed 4x3 LAYOUT plus
  // the folder members below), the other three views start empty.
  views: [
    // 458: the secret-vault probe's extra "psecret" fixture needs a 13th cell,
    // so its own boot alone grows the fully-packed grid by one row rather than
    // disturbing the 4x3 fixture every other probe relies on.
    (() => {
      const rows = window.__SECRET_TEST__ ? 4 : 3;
      return { id: "home", name: "Home", cols: 4, rows, layouts: { [`4x${rows}`]: LAYOUT }, color: "", members: PROMPTS.map((p) => p.id) };
    })(),
    { id: "work", name: "Work", cols: 4, rows: 3, layouts: {}, color: "#ef4444", members: [] },
    { id: "notes", name: "Notes", cols: 4, rows: 3, layouts: {}, color: "", members: [] },
    { id: "archive", name: "Archive", cols: 4, rows: 3, layouts: {}, color: "", members: [] },
  ],
  // F27: one grid folder on the home view, so the folder cell and its popover are
  // walked on every run. Its members are drawn by the folder, not as tiles. Five
  // members on purpose: the open popover is then taller than a small window leaves,
  // which is the case the popover placement has to get right.
  tile_folders: [{ id: "tf1", name: "Drafts", color: "", view_id: "home", cell: [0, 1],
    members: ["p4", "p6", "p8", "p10", "p11"] }],
  active_view: "home",
};
// A member has no cell of its own while it sits in a folder (mirrors the backend
// dropping it on join); without this, dissolve would look like it worked even with
// a stub that never restored one, because the stale index-based cell was still there.
for (const f of SETTINGS.tile_folders) for (const m of f.members) delete LAYOUT[m];

// A probe that needs a non-default setting at boot (a window that reads its
// values once, like the video editor) sets window.__SEED_SETTINGS__ before this
// file loads; each of its ui_flags / ui_values / ui_texts / state maps is merged in.
if (window.__SEED_SETTINGS__) {
  for (const k of ["ui_flags", "ui_values", "ui_texts", "state"]) {
    Object.assign(SETTINGS[k], window.__SEED_SETTINGS__[k] || {});
  }
  if (window.__SEED_SETTINGS__.language) SETTINGS.language = window.__SEED_SETTINGS__.language;
}

// 420: the drag-to-view probe needs one view it can fill with a single tile, to
// prove a genuinely full target refuses the whole drop -- shrinking "work" to
// its one and only cell is far cheaper than padding it with eleven throwaway
// placements first. Off by default, so every other run keeps "work" empty.
if (window.__DRAG_VIEW_TEST__) {
  const work = SETTINGS.views.find((v) => v.id === "work");
  if (work) { work.cols = 1; work.rows = 1; }
}

const clone = () => JSON.parse(JSON.stringify(SETTINGS));

const clipInboxSeed = () => [
  { id: 1, ts: 1750000000, text: "Smoke clip inbox item" },
  { id: 2, ts: 1750000100, text: "Second copy from another app" },
];
let CLIP_INBOX = clipInboxSeed();
window.__resetClipInbox = () => { CLIP_INBOX = clipInboxSeed(); };

// Mirrors the backend's first_free_cell_excluding: row-major scan of the view's own
// layout, also skipping any cell in `extra` (another grid folder's own cell, which
// lives outside view.layouts).
function firstFreeCell(view, extra) {
  const key = view.cols + "x" + view.rows;
  const layout = view.layouts[key] || (view.layouts[key] = {});
  const taken = new Set(Object.values(layout).map((c) => c[0] + "," + c[1]));
  for (const c of extra || []) taken.add(c[0] + "," + c[1]);
  for (let row = 0; row < view.rows; row++) {
    for (let col = 0; col < view.cols; col++) {
      if (!taken.has(col + "," + row)) return { layout, cell: [col, row] };
    }
  }
  return { layout, cell: null };
}

// Mirrors the backend's examples_still_pristine: an id with no seed on record
// (or whose prompt already vanished) counts as unchanged; a seed present and no
// longer matching the prompt's current name+text means the user made it their own.
function examplePristineIds() {
  return SETTINGS.example_prompt_ids.filter((id) => {
    const seed = SETTINGS.example_prompt_seeds[id];
    if (seed === undefined) return true;
    const p = PROMPTS.find((x) => x.id === id);
    return !p || seed === p.name + " " + p.text;
  });
}

// Files the media manager lists: a month of recordings in mixed formats, or screenshots with
// and without a source-app label. Names follow the app's own patterns.
function mmFixture(kind) {
  const day = 86400000;
  const now = Date.now();
  const out = [];
  if (kind === "screenshots") {
    const apps = ["Notepad", "Visual-Studio-Code", "", "Microsoft-Edge", "", "Explorer"];
    for (let i = 0; i < 14; i++) {
      const stamp = `2026-05-${String(2 + (i % 20)).padStart(2, "0")}_1${i % 10}-2${i % 6}-0${i % 9}`;
      const name = `Screenshot-${apps[i % apps.length] ? apps[i % apps.length] + "-" : ""}${stamp}.png`;
      out.push({ name, path: "C:\\Screenshots\\" + name, size: 180000 + i * 91000, modified_ms: now - i * 2.3 * day, ext: "png",
        app: apps[i % apps.length] ? apps[i % apps.length].replace(/-/g, " ") : null });
    }
    return out;
  }
  const exts = ["mp4", "mp4", "mkv", "webm", "mp4", "avi", "mp4", "gif", "mkv", "mp4", "webm", "mp4"];
  for (let i = 0; i < 12; i++) {
    const name = `Recording-2026-05-${String(1 + i).padStart(2, "0")}_10-${String(10 + i).padStart(2, "0")}-00.${exts[i]}`;
    out.push({ name, path: "C:\\Recordings\\" + name, size: (3 + i * 17) * 1048576, modified_ms: now - i * 6.5 * day, ext: exts[i] });
  }
  return out;
}

// A drawn stand-in for a poster picture, colour from the name so tiles differ.
function mmPosterSvg(name) {
  let h = 0;
  for (const ch of name) h = (h * 31 + ch.charCodeAt(0)) % 360;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl(${h},55%,42%)"/><stop offset="1" stop-color="hsl(${(h + 50) % 360},60%,22%)"/></linearGradient></defs><rect width="320" height="180" fill="url(#g)"/><rect x="24" y="24" width="150" height="14" rx="4" fill="rgba(255,255,255,.35)"/><rect x="24" y="48" width="220" height="10" rx="4" fill="rgba(255,255,255,.2)"/></svg>`;
  return "data:image/svg+xml;utf8," + encodeURIComponent(svg);
}

// The Whisper models the stub offers: id, file, bytes, label key suffix, minimum memory in GB.
const WHISPER_STUB_MODELS = [
  ["base", "ggml-base-q5_1.bin", 59707625, "Base", 2], ["small", "ggml-small-q5_1.bin", 190085487, "Small", 2],
  ["turbo", "ggml-large-v3-turbo-q5_0.bin", 574041195, "Turbo", 2], ["turbo-q8", "ggml-large-v3-turbo-q8_0.bin", 874188075, "TurboQ8", 3],
  ["turbo-f16", "ggml-large-v3-turbo.bin", 1624555275, "TurboF16", 3], ["large-q5", "ggml-large-v3-q5_0.bin", 1081140203, "LargeQ5", 3],
  ["large-f16", "ggml-large-v3.bin", 3095033483, "LargeF16", 5],
];
const whisperQueue = () => (window.__WHISPER_QUEUE__ = window.__WHISPER_QUEUE__ || { current: null, queued: [] });
const whisperQueueEmit = () => window.__FIRE__("whisper-queue", { current: whisperQueue().current, queued: [...whisperQueue().queued] });
// Starts the next waiting model: progress at a third, then the end through the gate (or at once).
function whisperQueueNext() {
  const q = whisperQueue();
  if (q.current || !q.queued.length) return;
  const model = (q.current = q.queued.shift());
  const total = WHISPER_STUB_MODELS.find((m) => m[0] === model)[2];
  const end = (error) => {
    const first = !error && !(window.__WHISPER_HAVE__ || []).length;
    if (!error) window.__WHISPER_HAVE__ = [...(window.__WHISPER_HAVE__ || []), model];
    if (first) SETTINGS.ui_texts = { ...SETTINGS.ui_texts, voiceEngine: "whisper" };
    q.current = null;
    window.__FIRE__("whisper-download-result", { model, error: error || null, engine_set: first });
    whisperQueueEmit();
    whisperQueueNext();
  };
  whisperQueueEmit();
  window.__FIRE__("whisper-download-progress", { model, done: Math.floor(total / 3), total });
  if (window.__WHISPER_GATE__) window.__WHISPER_GATE__.push({ model, finish: () => end(null), reject: (e) => end(e) });
  else setTimeout(() => end(window.__WHISPER_FAIL__ || null), 50);
}

const RESULTS = {
  // Expert writes have to land in the stored blob: every later settings read (and
  // every window that re-reads them) must see the switch the user just flipped.
  set_ui_flag: ({ key, enabled }) => {
    if (window.__FLAG_WRITE_FAIL__) throw "flag write failed";
    if (key === "minimizeOnClose") SETTINGS.minimize_to_tray = enabled;
    else SETTINGS.ui_flags[key] = enabled;
    return null;
  },
  set_ui_value: (a) => { SETTINGS.ui_values[a.key] = a.value; return null; },
  set_ui_text: (a) => { SETTINGS.ui_texts[a.key] = a.value; return null; },
  set_state: (a) => { SETTINGS.state[a.key] = a.value; return null; },
  set_dir: ({ kind, path }) => {
    if (!["screenshot", "videoExport", "recording"].includes(kind)) throw new Error("unknown folder kind");
    SETTINGS.ui_texts[kind + "Dir"] = path;
    return null;
  },
  get_settings: () => JSON.parse(JSON.stringify(SETTINGS)),
  double_click_time: () => 400,
  // The invoke wrapper already logs the args to __SMOKE_ARGS__; this keeps the
  // stored answer in step so a later get_settings reads it back.
  set_update_consent: (a) => {
    SETTINGS.auto_update = !!(a && a.enabled);
    SETTINGS.update_consent = SETTINGS.auto_update ? "yes" : "no";
    return null;
  },
  get_state: () => ({ prompts: PROMPTS.map(presentPrompt), settings: JSON.parse(JSON.stringify(SETTINGS)) }),
  get_prompts_by_ids: ({ ids }) => PROMPTS.filter((p) => ids.includes(p.id)).map(presentPrompt),
  // 458: the single in-memory session key model -- unlock/lock/status only,
  // never a real Argon2/AES round trip (that is the Rust unit tests' job).
  // remaining_secs mirrors the backend: null until the vault is open with a timeout,
  // else the seconds left (window.__SECRET_EXPIRES_MS__ is that timeout; the stub
  // locks itself when it runs out, like the lazily expiring real key).
  secret_vault_status: () => ({
    unlocked: SECRET_UNLOCKED,
    configured: SECRET_CONFIGURED,
    remaining_secs: SECRET_UNLOCKED && SECRET_EXPIRES_AT
      ? Math.max(0, Math.ceil((SECRET_EXPIRES_AT - Date.now()) / 1000))
      : null,
    recovery: SECRET_RECOVERY,
    recovery_offered: SECRET_OFFERED,
    recovery_at: SECRET_RECOVERY ? SECRET_RECOVERY_AT : null,
  }),
  // The recovery commands only model the answers (the file dialogs and the crypto are the
  // backend's): __RECOVERY_CANCEL__ stands for a dismissed file dialog, __RECOVERY_FAIL__
  // for the error the unlock with a file ends in.
  secret_recovery_save: (a) => {
    if (!SECRET_UNLOCKED) throw "locked";
    if (!a || a.password !== SECRET_PASSWORD) throw "wrong-password";
    if (window.__RECOVERY_CANCEL__) throw "canceled";
    SECRET_RECOVERY = true;
    SECRET_RECOVERY_AT = Math.floor(Date.now() / 1000);
    SECRET_OFFERED = true;
    return null;
  },
  // Renewing: the password is asked again, a password under the minimum cannot be kept for the
  // renewed vault, and the session ends afterwards (the real command re-seals the data).
  secret_vault_renew: (a) => {
    if (!SECRET_UNLOCKED) throw "locked";
    if (!a || a.password !== SECRET_PASSWORD) throw "wrong-password";
    const chosen = a.newPassword || a.password;
    if ([...chosen].length < 15) throw "password-too-short";
    if (window.__RECOVERY_CANCEL__) throw "canceled";
    SECRET_PASSWORD = chosen;
    SECRET_RECOVERY = true;
    SECRET_RECOVERY_AT = Math.floor(Date.now() / 1000);
    SECRET_OFFERED = true;
    SECRET_UNLOCKED = false;
    SECRET_EXPIRES_AT = 0;
    return null;
  },
  secret_recovery_offered: () => { SECRET_OFFERED = true; return null; },
  secret_recovery_unlock: (a) => {
    if (!a || !a.newPassword) throw "invalid-password";
    if ([...a.newPassword].length < 15) throw "password-too-short";
    if (window.__RECOVERY_CANCEL__) throw "canceled";
    if (window.__RECOVERY_FAIL__) throw window.__RECOVERY_FAIL__;
    SECRET_PASSWORD = a.newPassword;
    secretOpened();
    return null;
  },
  secret_vault_unlock: (a) => {
    const pw = a && a.password;
    if (!pw) throw new Error("password-required");
    if (!SECRET_CONFIGURED) {
      if ([...pw].length < 15) throw "password-too-short";
      SECRET_PASSWORD = pw;
      SECRET_CONFIGURED = true;
      secretOpened();
      return null;
    }
    if (pw !== SECRET_PASSWORD) throw "wrong-password";
    secretOpened();
    return null;
  },
  set_prompt_secret: (a) => {
    const p = PROMPTS.find((x) => x.id === (a && a.id));
    if (!p) throw new Error("not-found");
    if (a.secret && !SECRET_UNLOCKED) throw "secret-locked";
    p.secret = !!a.secret;
    return null;
  },
  prompt_image: (a) => {
    window.__PROMPT_IMAGE_CALLS__++;
    return STUB_IMAGES.get(a && a.id) || "";
  },
  launcher_items: () => ({
    prompts: PROMPTS.map((p) => ({ id: p.id, name: p.name, text: p.text, color: p.color || "" })),
    language: SETTINGS.language || "",
    usage: JSON.parse(JSON.stringify(SETTINGS.usage || {})),
    last_used: JSON.parse(JSON.stringify(SETTINGS.last_used || {})),
    prefill: window.__LAUNCHER_PREFILL__ || "",
  }),
  current_theme: () => window.__SHOT_THEME__ || "dark",
  theme_vars: () => themeVarsOf(),
  // A probe sets window.__ATTACH_TEXT_FIXTURES__[path] to {text, truncated,
  // readable} before opening the attachment; an unlisted path reads as
  // unreadable, same as a real missing/binary file would.
  attachment_text_preview: (a) => {
    const fixtures = window.__ATTACH_TEXT_FIXTURES__ || {};
    return fixtures[a && a.path] || { text: "", truncated: false, readable: false };
  },
  // Off by default (every existing pill/folder probe boots unparked);
  // window.__FLOAT_PARKED__ lets a probe flip a specific boot to true.
  is_float_parked: () => window.__FLOAT_PARKED__ === true,
  float_recall: () => null,
  // Recording control bar's poll target -- a fixed fixture so the probe can
  // assert the timer/size labels render from it.
  // show_size/size_eta_secs mirror what rec_bar_size_state would compute
  // server side; __REC_STATUS_OVERRIDE__ lets a probe swap in a different
  // reading (e.g. past the size ceiling) between polls.
  // The main window starts idle like the real backend (no session, no status), so shots
  // never show a glowing record button; a probe turns the session on with
  // window.__REC_ACTIVE__. The recording bar page always gets the fixture.
  recording_status: () => (/[/]index[.]html$/.test(location.pathname) && window.__REC_ACTIVE__ !== true ? null : Object.assign(
    { paused: false, elapsed_ms: 65000, bytes: 600000000, show_size: true, size_eta_secs: null, target_switch_enabled: false },
    window.__REC_STATUS_OVERRIDE__ || {},
  )),
  pause_recording: () => { window.__REC_PAUSED__ = true; return null; },
  resume_recording: () => { window.__REC_PAUSED__ = false; return null; },
  stop_recording: () => { window.__REC_STOPPED__ = true; return null; },
  cancel_recording: () => { window.__REC_CANCELLED__ = true; return null; },
  hide_rec_bar: () => { window.__REC_BAR_HIDDEN__ = true; return null; },
  show_rec_bar: () => { if (window.__SHOW_REC_BAR_FAIL__) throw "rec bar failed 835"; return null; },
  open_recorder_switch: () => null,
  switch_recording_target: () => null,
  finish_and_continue_recording: () => {
    window.__REC_CONTINUED__ = true;
    return {
      finished_part_path: "C:\\Recordings\\ps-smoke-recording.mp4",
      finished_part_dropped_frames: 0,
      finished_part_encode_error: null,
      new_path: "C:\\Recordings\\ps-smoke-recording_part2.mp4",
      part_number: 2,
      gap_ms: 140,
    };
  },
  // Video editor: a fixed 10-minute 1080p30 recording with both a system and a
  // mic audio track -- real enough to exercise the filmstrip/waveform rendering
  // the same way an actual capture would, and shared by the UI smoke test and
  // the perf hot-path timing (both want the same non-degenerate fixture).
  // mic_sidecar stays empty unless a probe sets window.__MIC_SIDECAR__, which makes the
  // first probe report a sidecar until mux_mic_track (slowed by window.__MUX_MS__) is done.
  video_editor_source: () => ({ path: "C:\\Recordings\\ps-smoke-recording.mp4", origin_dir: "" }),
  // 334: the image-overlay "Add" button picks a file before it can add its
  // op -- a fixed fake path is enough to exercise the add flow and the live
  // preview's <img> element; the path never actually needs to resolve.
  pick_file_path: () => window.__PICK_FILE_PATH__ || "C:\\Pictures\\ps-smoke-badge.png",
  pick_whisper_model_files: () => window.__PICK_WHISPER_FILES__ || [],
  // Right-click the screenshot/record button (or a library attachment) to
  // open an existing file in whichever editor its content calls for.
  // window.__OPEN_EDIT_PICK__ lets a probe steer which path the "pick a
  // file" dialog answers with; window.__OPEN_EDIT_RESULT__ lets a probe
  // steer open_file_in_editor's own answer (image vs video vs a rejection).
  pick_media_file_path: () => window.__OPEN_EDIT_PICK__ || "C:\\Pictures\\ps-smoke-openedit.mp4",
  open_file_in_editor: () => {
    if (window.__OPEN_EDIT_RESULT__) return window.__OPEN_EDIT_RESULT__;
    return {
      kind: "video",
      copied_path: "C:\\Temp\\ps-smoke-openedit-copy.mp4",
      origin_dir: "C:\\Pictures",
      name: "ps-smoke-openedit",
    };
  },
  open_video_editor: () => null,
  // 335: export-destination pickers for the video editor's export row.
  // A probe that needs the picker to answer with a specific folder sets
  // window.__PICK_FOLDER__ first; everything else gets the export folder.
  pick_folder: () => window.__PICK_FOLDER__ || "C:\\Videos\\Exports",
  // The export-only folder picker (video editor "choose folder", the
  // batch-export dialog's "choose destination") -- same fixture as
  // pick_folder above, since a probe driving either flow sets the same
  // window.__PICK_FOLDER__ before clicking the button.
  pick_export_folder: () => window.__PICK_FOLDER__ || "C:\\Videos\\Exports",
  // 336: "Copy to clipboard" export -- a temp path plus a clipboard write the
  // probe can observe without a real OS clipboard.
  clip_export_path: (a) => "C:\\Temp\\ps-clipexport-test." + ((a && a.ext) || "mp4"),
  // 340: recordingDir's folder-size readout, a fixed fixture for the stats line.
  video_folder_stats: () => [2, 5242880],
  // The media manager window: a fixed set of files per kind (window.__MM_FILES__ replaces it),
  // an empty holding folder unless window.__MM_DISCARDED__ says otherwise, and posters that
  // come back as "POSTER:<name>" paths which convertFileSrc turns into a drawn picture.
  open_media_manager: () => null,
  list_media: (a) => window.__MM_FILES__ || mmFixture(a.kind),
  media_probe: (a) => (a.names || []).map((name, i) => ({
    name, duration_ms: a.kind === "recordings" ? 20000 + ((i * 7919) % 11) * 61000 : 0,
    width: a.kind === "recordings" ? 1920 : 1600 + (i % 3) * 160, height: a.kind === "recordings" ? 1080 : 900,
  })),
  media_poster: (a) => (/\.avi$/i.test(a.name) ? null : "POSTER:" + a.name),
  media_list_discarded: () => window.__MM_DISCARDED__ || [],
  media_used_by: () => [],
  media_discard: (a) => [(a.names || []).length, 24],
  media_restore: () => true,
  media_delete_now: () => true,
  media_reveal: () => null,
  media_play: () => null,
  media_copy_file: () => true,
  media_copy_image: () => null,
  media_preview_image: (a) => mmPosterSvg(String(a.name)),
  media_open_in_main: () => null,
  media_export_in_main: () => null,
  media_open_setting: () => null,
  // The batch-export dialog (opened from the manager's export request) -- one
  // duration per file, no disk-space warning unless a probe sets
  // window.__EXPORT_DISK_WARN__, and the batch call itself recorded on
  // window.__BATCH_EXPORT_CALLED__ so a probe can assert its items.
  video_folder_file_durations_ms: (a) => (a.names || []).map(() => 5000),
  check_export_disk_space_batch: () => window.__EXPORT_DISK_WARN__ || null,
  export_recordings_batch: (a) => { window.__BATCH_EXPORT_CALLED__ = a; return { ok: (a.items || []).length, failed: 0 }; },
  // 527: has_keys_sidecar/read_key_sidecar let a probe exercise the "keys"
  // overlay end to end instead of only ever hitting its veOvKeysNoData
  // branch -- window.__KEY_SIDECAR__ (default: none) is the fixture read_key_sidecar
  // hands back, a plain {hold_ms, events} object shaped like keylog::KeySidecar.
  probe_recording: () => ({
    duration_ms: 600000, fps: 30, width: window.__PROBE_W__ || 1920, height: window.__PROBE_H__ || 1080,
    has_audio: true, has_mic_track: true,
    mic_sidecar: window.__MIC_SIDECAR__ && !window.__MUX_DONE__ ? "C:\\Recordings\\ps-smoke-recording.wav" : "",
    has_keys_sidecar: !!window.__KEY_SIDECAR__,
  }),
  mux_mic_track: async () => {
    await new Promise((resolve) => setTimeout(resolve, window.__MUX_MS__ || 0));
    window.__MUX_DONE__ = true;
    return null;
  },
  read_key_sidecar: () => window.__KEY_SIDECAR__ || null,
  // 416: the "Add a video" flow's own ffprobe check. window.__EXTRA_VIDEO_FAIL__
  // (default: unset) lets one probe step exercise the rejection path -- the
  // same JSON envelope shape a real ffmpeg-error rejection uses -- without
  // changing every other call's success fixture.
  probe_overlay_image: () => window.__OVERLAY_IMAGE_PROBE__ || { rotQuarters: 0, animated: false },
  probe_extra_video_source: () => {
    if (window.__EXTRA_VIDEO_FAIL__) {
      throw JSON.stringify({ key: "ffErrUnreadable", code: null, raw: "" });
    }
    if (window.__EXTRA_VIDEO_FAIL_RAW__) throw window.__EXTRA_VIDEO_FAIL_RAW__;
    return window.__EXTRA_VIDEO_PROBE__ || {
      duration_ms: 4000, fps: 30, width: 640, height: 360,
      has_audio: true, has_mic_track: false, mic_sidecar: "",
    };
  },
  // A fixed (size, mtime) tuple so a probe can control whether it "matches" a
  // window.__EDIT_STATE_FIXTURE__ saved under the same numbers.
  stat_file: () => [4096, 1700000000],
  // window.__EDIT_STATE_FIXTURE__ (default: nothing saved) lets one probe step
  // ask for a matching saved state without changing it for every other call;
  // __EDIT_STATE_SAVED__/__EDIT_STATE_DISCARDED__ record what the editor did,
  // same pattern as __VIDEO_CLEANUP_CALLED__ above.
  load_edit_state: () => (window.__EDIT_STATE_FIXTURE__ !== undefined ? window.__EDIT_STATE_FIXTURE__ : null),
  save_edit_state: (a) => { window.__EDIT_STATE_SAVED__ = a; return null; },
  discard_edit_state: (a) => { window.__EDIT_STATE_DISCARDED__ = a; return null; },
  generate_filmstrip: (a) => {
    const n = Math.max(1, Number(a && a.count) || 12);
    return Array.from({ length: n }, (_, i) => "C:\\Temp\\ps-filmstrip-" + i + ".jpg");
  },
  generate_waveform_peaks: (a) => {
    const n = Math.max(1, Number(a && a.buckets) || 200);
    return Array.from({ length: n }, (_, i) => Math.sin(i / 13) * (0.3 + 0.5 * Math.abs(Math.sin(i / 97))));
  },
  // Post-capture menu (241): a real ffmpeg run takes visible time, so this
  // resolves on a short timeout instead of immediately -- the probe fires a
  // recording-convert-progress event and checks the interim "Converting..."
  // state before it resolves. A source path containing "MISSING" simulates
  // ffmpeg not being installed (the one real error convert_recording can
  // return before ever starting a process).
  convert_recording: (a) => {
    if (a && a.srcPath && a.srcPath.includes("MISSING")) throw new Error("ffmpeg-missing");
    // 399: same classified-failure simulation as export_video below, rejecting
    // with the plain JSON string a real Result<_, String> command hands back.
    if (a && a.srcPath && a.srcPath.includes("FAILCLASSIFY")) {
      return Promise.reject(JSON.stringify({ key: "ffErrNoSpace", code: null, raw: "out.mp4: No space left on device" }));
    }
    const dst = a.srcPath.replace(/\.[a-z0-9]+$/i, "." + a.format);
    return new Promise((resolve) => setTimeout(() => resolve(dst), 80));
  },
  cancel_recording_convert: () => null,
  // 386/387: the export progress row and its remaining-time estimate both need
  // export_video to stay pending for a moment, the same way convert_recording
  // does above, so the probe can fire progress events while VE.exporting is
  // still true. window.__EXPORT_DELAY_MS__ lets one probe step ask for a
  // longer pending window than the default, without changing it for every
  // other export_video call in the suite.
  // 399: a destination path containing "FAILCLASSIFY" simulates a real
  // classified ffmpeg failure -- the exact JSON shape ffmpeg_error_json()
  // produces in ffmpeg.rs, so the probe can check the frontend never shows this
  // raw text as the headline. Rejecting with a plain string (not an Error
  // object) matches what a real Tauri Result<_, String> command actually
  // hands back to JS.
  // 503: a destination path containing "REFUSEDEST" simulates the backend's
  // purpose-bound export gate refusing a source it does not recognize (e.g.
  // opened from outside the app) -- rejected exactly once, since the
  // frontend's own retry (picking a new folder through pick_export_folder)
  // must not loop forever. window.__EXPORT_DEST_REFUSED_ONCE__ tracks whether
  // this probe run has already spent its one refusal.
  export_video: (a) => {
    const destPath = (a && a.req && a.req.dest_path) || "";
    if (destPath.includes("FAILCLASSIFY")) {
      return Promise.reject(JSON.stringify({ key: "ffErrNoSpace", code: null, raw: "out.mp4: No space left on device" }));
    }
    // A destination containing "CANCELLED" ends the way a user cancel does.
    if (destPath.includes("CANCELLED")) return Promise.reject("cancelled");
    if (destPath.includes("REFUSEDEST") && !window.__EXPORT_DEST_REFUSED_ONCE__) {
      window.__EXPORT_DEST_REFUSED_ONCE__ = true;
      return Promise.reject("export destination not recognized");
    }
    window.__EXPORT_VIDEO_LAST_DEST__ = destPath;
    window.__EXPORT_RUN__ = a.req.run;
    // The clipboard and tile steps run in the backend; a probe flips window.__TILE_FULL__
    // to get the full-grid answer.
    const after = a.req.after || {};
    if (after.clipboard) window.__CLIP_EXPORT_COPIED__ = destPath;
    const full = !!window.__TILE_FULL__;
    const report = {
      dest: destPath,
      clipboard: after.clipboard ? "ok" : "none",
      tile: after.tile ? (full ? "failed" : "ok") : "none",
      tileError: after.tile && full ? "view-full" : null,
      editorGone: false,
    };
    return new Promise((resolve) => setTimeout(() => resolve(report), window.__EXPORT_DELAY_MS__ || 80));
  },
  // 412: mirrors the shape of the real Rust estimate_export_bytes (a plain
  // byte figure for most formats, a low/high bracket for the three silent
  // image formats) closely enough for the probe to check the note text
  // changes and carries a size -- the exact numbers are Rust's own test's job.
  estimate_export_size: (a) => {
    const secs = (a && a.durationMs) / 1000 || 0;
    if (["gif"].includes(a && a.format)) {
      return { bytes: null, low_bytes: Math.round(secs * 3750), high_bytes: Math.round(secs * 37500) };
    }
    const kbps = ((a && a.videoKbps) || 8000) + (a && a.losslessQuality ? 320 : 192);
    return { bytes: Math.round((kbps * 1000) / 8 * secs), low_bytes: null, high_bytes: null };
  },
  set_taskbar_progress: () => null,
  reveal_export_output: () => null,
  open_export_output: () => null,
  save_recording_as: (a) => { window.__REC_SAVED_AS__ = a.srcPath; return "C:/fake/saved.mp4"; },
  // A number back (the retention hours), not a bare true/false, since
  // discard now moves the file into "verworfen" instead of deleting it.
  discard_recording_file: (a) => { window.__REC_DISCARDED__ = a.path; return 24; },
  // P100: the probe reads this back instead of a real backend hand-off to the main window.
  launcher_select: (a) => { window.__LAUNCHER_SELECTED__ = a && a.id; return null; },
  launcher_close: () => { window.__LAUNCHER_CLOSED__ = true; return null; },
  // The custom tray window's own content -- a small fixed fixture covering all
  // four entry kinds and a custom tile color is enough to exercise rendering
  // and keyboard/mouse handling; the real section/ordering logic is Rust-side
  // and already covered by its own unit tests (tray_plan and friends).
  tray_window_plan: () => { const L = TRAY_TEXT[stubLang()] || TRAY_TEXT.en; return {
    sections: [
      { title: L.favs, entries: [
        { id: "tray-copy-p1", label: "First prompt", kind: "text", color: "" },
        { id: "tray-copy-p2", label: "Image prompt", kind: "image", color: "#3b82f6" },
      ] },
      { title: L.recent, entries: [
        { id: "tray-copy-p3", label: "File prompt", kind: "file", color: "" },
      ] },
    ],
    showLabel: L.open,
    quitLabel: L.quit,
    searchOn: true,
    searchPh: L.search,
  }; },
  tray_window_activate: (a) => { window.__TRAY_ACTIVATED__ = a && a.id; return null; },
  tray_window_close: () => { window.__TRAY_CLOSED__ = true; return null; },
  // The filter row hands what was typed to the launcher; the probe reads it back.
  tray_open_launcher: (a) => { window.__TRAY_LAUNCHER_QUERY__ = a && a.query; window.__TRAY_LAUNCHER_CALLS__ = (window.__TRAY_LAUNCHER_CALLS__ || 0) + 1; return null; },
  // Text typed in the tray after the hand-off started.
  tray_launcher_prefill: (a) => { window.__TRAY_LAUNCHER_PREFILL__ = a && a.query; return null; },
  set_theme: () => "dark",
  // Saving hands back the settings blob with the edited theme in place.
  save_custom_theme: (a) => {
    const list = SETTINGS.custom_themes;
    const id = (a && a.id) || "ct" + (list.length + 1);
    const theme = { id, name: (a && a.name) || "", base: (a && a.base) || "dark", vars: (a && a.vars) || {} };
    const at = list.findIndex((c) => c.id === id);
    if (at >= 0) list[at] = theme; else { list.push(theme); SETTINGS.theme = "custom:" + id; }
    return JSON.parse(JSON.stringify(SETTINGS));
  },
  delete_custom_theme: (a) => {
    SETTINGS.custom_themes = SETTINGS.custom_themes.filter((c) => c.id !== (a && a.id));
    if (SETTINGS.theme === "custom:" + (a && a.id)) SETTINGS.theme = "system";
    return JSON.parse(JSON.stringify(SETTINGS));
  },
  // 76: simulates the OS save dialog succeeding; a real "canceled" rejection is
  // never exercised here, since there is no real dialog for the harness to cancel.
  export_custom_theme: () => null,
  // 76: simulates picking a file and it parsing into a new saved theme, same
  // shape save_custom_theme returns, so the caller's refresh path is identical.
  import_custom_theme: () => {
    const id = "ct" + (SETTINGS.custom_themes.length + 1);
    const theme = { id, name: "Imported theme", base: "dark", vars: { bg: "#0a0a0a" } };
    SETTINGS.custom_themes.push(theme);
    SETTINGS.theme = "custom:" + id;
    return JSON.parse(JSON.stringify(SETTINGS));
  },
  // A small stand-in for the backend search index: literal substring scoring with the real
  // field weights (name 6, tags 4, notes 1, the rest 2, halved), tag:/var: conditions and
  // -word exclusions; secret prompts are never indexed. No typo tier.
  search_prompts: (a) => {
    const fold = (x) => String(x || "").toLowerCase();
    const terms = fold(a && a.query).split(/\s+/).filter(Boolean);
    const phrase = [], excludes = [], conds = [];
    for (const term of terms) {
      const neg = term.length > 1 && term[0] === "-";
      const body = neg ? term.slice(1) : term;
      const m = /^(tag|var):(.+)$/.exec(body);
      if (m) conds.push({ tag: m[1] === "tag", neg, value: m[2] });
      else if (neg) excludes.push(body);
      else phrase.push(term);
    }
    const q = phrase.join(" ");
    const skipFile = !!(a && a.skipFile);
    const hits = [];
    for (const p of window.__SEARCH_CORPUS__ || PROMPTS) {
      if (p.secret) continue;
      const fields = [["name", 6, p.name], ["text", 2, p.text]];
      if (!skipFile) fields.push(["file", 2, p.file_path]);
      (p.variants || []).forEach((v, i) => fields.push(["variant", 2, v, i + 1]));
      if ((p.tags || []).length) fields.push(["tags", 4, p.tags.join(" ")]);
      if (p.notes) fields.push(["notes", 1, p.notes]);
      const low = fields.map(([k, w, v, i]) => [k, w, fold(v), i || 0]);
      const condOk = conds.every((c) => {
        const has = c.tag
          ? (p.tags || []).some((t) => fold(t).trim() === c.value)
          : [p.text, ...(p.variants || [])].some((t) => new RegExp("\\{\\?" +c.value.replace(/[^\w]/g, "") + "[|=}]", "i").test(t || ""));
        return has !== c.neg;
      });
      if (!condOk || excludes.some((ex) => low.some(([, , v]) => v.includes(ex)))) continue;
      if (!q) { hits.push({ id: p.id, score: 1, fuzzy: false, entryIndex: 0 }); continue; }
      let best = 0, at = null;
      for (const f of low) {
        if (!f[2].includes(q)) continue;
        const score = (f[2].startsWith(q) ? 120 : 100) * f[1] / 2;
        if (score > best) { best = score; at = f; }
      }
      if (best) hits.push({ id: p.id, score: best, fuzzy: false, entryIndex: at[3], field: at[0] });
    }
    // Like the command: { hits, total, wanted }, `limit`/`offset` page the ranked hits and `want`
    // names ids whose hits come back whatever the page.
    hits.sort((x, y) => y.score - x.score);
    const offset = Math.max(0, (a && a.offset) || 0);
    const page = a && a.limit != null ? hits.slice(offset, offset + a.limit) : hits.slice(offset);
    const want = new Set((a && a.want) || []);
    return { hits: page, total: hits.length, wanted: want.size ? hits.filter((h) => want.has(h.id)) : [] };
  },
  // image_text never reaches the frontend, so this is the only way a search
  // hit inside a picture's recognized text can ever come back -- stubbed to
  // answer one fixed query with a fixture id nothing's name or body contains,
  // so a probe can prove the badge without a real OCR engine.
  search_image_text: (a) => (a && String(a.query || "").toLowerCase() === "lighthouse") ? ["p4"] : [],
  // The crop view of an image file hands its chosen area here; a probe reads the call
  // arguments and window.__OCR_DATA_RESULT__ steers the answer.
  ocr_image_data: () => window.__OCR_DATA_RESULT__ || { text: "stub recognized text", lang: "en-US" },
  app_version: () => "0.0.0",
  current_data_dir: () => "C:\\Data",
  // Sealed unless a page says otherwise, so the default walk sees the healthy
  // app. The seal probe sets window.__STORE_SEALED__ = false before boot; read
  // fresh on every call for the same reason ocr_capabilities is.
  store_sealed: () => window.__STORE_SEALED__ !== false,
  // Same fresh-read idea as store_sealed, for the write-fail probe below.
  persist_failures: () => (window.__SETTINGS_WRITE_FAILED__ === true ? ["settings"] : []),
  // Read-only unless a probe sets window.__DATA_DIR_READONLY__ = true before
  // boot, for the read-only-banner probe below. Read fresh for the same
  // reason as store_sealed.
  data_dir_lock_status: () => ({
    readOnly: window.__DATA_DIR_READONLY__ === true,
    otherHost: window.__DATA_DIR_OTHER_HOST__ || null,
    unreachableDir: window.__DATA_DIR_UNREACHABLE__ || null,
  }),
  // Readable unless a page sets window.__PROMPTS_UNREADABLE__ to a number of rows.
  prompts_lock_status: () => ({
    promptsLocked: (window.__PROMPTS_UNREADABLE__ || 0) > 0,
    unreadableRows: window.__PROMPTS_UNREADABLE__ || 0,
  }),
  current_data_dir_sync_hint: () => window.__DATA_DIR_SYNC_HINT__ || null,
  path_sync_folder_hint: () => window.__DATA_DIR_SYNC_HINT__ || null,
  // 122: a probe sets window.__OCR_CAPS_TEST__ before opening #ocr-langs-modal.
  // Read fresh on every call (unlike core.js's own `const { invoke } = ...`
  // capture at module load), so a probe can set it any time before triggering
  // the actual invoke call, no matter how long the main window has already been running.
  ocr_capabilities: () => {
    // A probe sets window.__OCR_CAPS_ELEV__ to play the Windows builds that
    // refuse even the read-only listing to a normal user. 177: the real
    // backend error is "code|raw text", the raw half varying by machine.
    if (window.__OCR_CAPS_ELEV__) throw "ocr-caps-need-elevation|Access to the path \"C:\\WINDOWS\\Logs\\DISM\" is denied.";
    return window.__OCR_CAPS_TEST__ || [];
  },
  // The elevated listing: launching it arms the result, the next poll hands the
  // list over -- the same two-step the real backend does through the UAC prompt.
  // A probe sets window.__OCR_ELEV_ERROR__ to "ocr-elevate-no-rights" or
  // "ocr-elevate-cancelled" to play the two ways the elevation itself can fail
  // (378), instead of the launch succeeding.
  ocr_capabilities_elevate: () => {
    if (window.__OCR_ELEV_ERROR__) throw window.__OCR_ELEV_ERROR__;
    window.__OCR_CAPS_ELEV_DONE__ = true;
    return null;
  },
  ocr_capabilities_elevated_result: () => (window.__OCR_CAPS_ELEV_DONE__ ? window.__OCR_CAPS_TEST__ || [] : null),
  // 230: same shape as the speech_install_* pair below -- the elevated launch
  // itself resolves right away, the result poller (3s ticks) is what a probe
  // would wait out separately.
  // 230: opt-in gate for the double-click race test -- when a probe sets
  // window.__OCR_INSTALL_GATE__ to an array, this call parks its resolver
  // there instead of answering immediately, simulating the real elevated
  // install() call, which stays pending for as long as the user takes to
  // answer the UAC prompt. Unset (the default) resolves immediately.
  ocr_install_language: () => {
    if (Array.isArray(window.__OCR_INSTALL_GATE__)) {
      return new Promise((resolve) => { window.__OCR_INSTALL_GATE__.push({ resolve }); });
    }
    return null;
  },
  ocr_install_result: () => ({ ok: true }),
  // 127/130: a supported machine with two installed languages, one of them
  // matching the ocrLangsCache-equivalent shape (voiceLangsCache).
  voice_support: () => ({ supported: true, engine: "windows", langs: ["en-US", "de-DE"], needs_online: false }),
  voice_languages: () => [{ tag: "en-US", label: "English (US)" }, { tag: "de-DE", label: "Deutsch (Deutschland)" }],
  // Always hands back the same session id -- the probe fires voice-partial/
  // voice-text/voice-stopped/voice-error itself via window.__FIRE__, there is
  // no real recognizer here to drive them.
  // window.__VOICE_START_FAIL__ makes the start fail with that code (e.g. no Whisper model yet).
  voice_start: () => { if (window.__VOICE_START_FAIL__) throw window.__VOICE_START_FAIL__; return { id: 1, lang: "en-US" }; },
  voice_stop: () => null,
  voice_enable_online_speech: () => { SETTINGS.ui_flags = { ...SETTINGS.ui_flags, voiceOnlineOk: true }; return null; },
  // The local Whisper engine: a catalog that recommends "small", models a probe marks as
  // downloaded in window.__WHISPER_HAVE__, and a download that reports progress events and then
  // waits on window.__WHISPER_GATE__ (a probe resolves it) so the progress state can be inspected.
  // The rows as the backend keeps them; a probe scripts a found or missing device through __MIC_ROWS__.
  refresh_mic_choices: () => {
    const names = { "mic-a": "Desk microphone", "mic-b": "Headset (USB)" };
    const rows = {};
    for (const k of ["voiceMic", "recMicDevice"]) {
      const id = SETTINGS.ui_texts?.[k];
      if (id === undefined) continue;
      rows[k] = id;
      if (names[id]) rows[k + "Name"] = names[id];
    }
    return Object.assign(rows, window.__MIC_ROWS__ || {});
  },
  list_mic_devices: () => window.__MIC_LIST__ || [{ id: "mic-a", name: "Desk microphone" }, { id: "mic-b", name: "Headset (USB)" }],
  whisper_catalog: () => {
    const have = window.__WHISPER_HAVE__ || [];
    const custom = (window.__WHISPER_CUSTOM__ || []).map((c) => (
      { id: c.id, file: c.path, bytes: c.bytes, label_key: "", quality_key: "", page_url: "", min_ram_gb: 5,
        downloaded: !c.missing, vram_bytes: Math.round(c.bytes * 1.3), custom: true, name: c.name }));
    const cat = {
      models: WHISPER_STUB_MODELS.map(([id, file, bytes, key, min_ram_gb]) => (
        { id, file, bytes, label_key: "whisperModel" + key, quality_key: "whisperQuality" + key,
          min_ram_gb: id === "large-f16" ? window.__WHISPER_BIG_RAM__ || min_ram_gb : min_ram_gb,
          page_url: "https://huggingface.co/ggerganov/whisper.cpp/blob/5359861c739e955e79d9a303bcbc70fb988958b1/" + file,
          downloaded: have.includes(id), vram_bytes: Math.round(bytes * 1.3), custom: false })).concat(custom),
      recommended: "small",
      profile: { physical_cores: 8, logical_cores: 16, ram_gb: window.__WHISPER_RAM__ || 16, avx2: true },
      vad_downloaded: have.length > 0,
      downloading: !!window.__WHISPER_DOWNLOADING__,
      supported: window.__WHISPER_SUPPORTED__ !== false,
    };
    if (window.__WHISPER_ADAPTER__) cat.adapter = window.__WHISPER_ADAPTER__;
    return cat;
  },
  // The graphics memory picture: a probe sets window.__WHISPER_SNAPSHOT__ (every field optional).
  whisper_gpu_snapshot: () => ({ model_bytes: {}, ...(window.__WHISPER_SNAPSHOT__ || {}) }),
  // The processor and main memory picture: a probe sets window.__WHISPER_HOST__ (every field optional).
  whisper_host_snapshot: () => ({ model_ram_bytes: {}, ...(window.__WHISPER_HOST__ || {}) }),
  grant_whisper_download_consent: () => null,
  // The storage folder: window.__WHISPER_DIR__ holds the chosen folder ("" = the default); a move
  // stores it, window.__WHISPER_MOVE_FAIL__ makes it fail with that code.
  whisper_dir_status: () => {
    const chosen = window.__WHISPER_DIR__ || "";
    return { path: chosen || "C:\\Users\\x\\AppData\\Local\\Prompt-Saver\\whisper", defaultPath: "C:\\Users\\x\\AppData\\Local\\Prompt-Saver\\whisper", custom: !!chosen, missing: false, moving: false };
  },
  move_whisper_dir: ({ dir }) => {
    if (window.__WHISPER_MOVE_FAIL__) throw window.__WHISPER_MOVE_FAIL__;
    window.__WHISPER_DIR__ = dir || "";
    return { moved: 3, left: window.__WHISPER_LEFT__ || 0, path: dir || "C:\\Users\\x\\AppData\\Local\\Prompt-Saver\\whisper" };
  },
  // The download line: one model at a time. A probe that sets window.__WHISPER_GATE__ holds each
  // download open until it resolves the gate entry, so the running and waiting states can be read.
  whisper_queue_state: () => ({ current: whisperQueue().current, queued: [...whisperQueue().queued] }),
  queue_whisper_downloads: ({ models }) => {
    const q = whisperQueue();
    const have = window.__WHISPER_HAVE__ || [];
    for (const id of models) if (!have.includes(id) && id !== q.current && !q.queued.includes(id)) q.queued.push(id);
    whisperQueueEmit();
    whisperQueueNext();
    return { current: q.current, queued: [...q.queued] };
  },
  cancel_whisper_download: ({ model } = {}) => {
    if (window.__WHISPER_CANCEL_FAIL__) throw "cancel-failed";
    const q = whisperQueue();
    if (model) q.queued = q.queued.filter((id) => id !== model);
    else q.queued = [];
    const running = q.current || window.__WHISPER_DOWNLOADING__;
    if (running && (!model || model === running)) {
      const gate = (window.__WHISPER_GATE__ || []).find((g) => g.model === running);
      window.__WHISPER_DOWNLOADING__ = null;
      if (gate) gate.reject("cancelled");
    }
    whisperQueueEmit();
    return { current: q.current, queued: [...q.queued] };
  },
  add_whisper_custom_models: ({ paths }) => {
    const out = { added: [], rejected: [] };
    for (const path of paths) {
      if (!/\.bin$/i.test(path)) { out.rejected.push({ path, error: "whisper-custom-not-ggml" }); continue; }
      const name = path.split(/[\\/]/).pop().replace(/\.bin$/i, "");
      const list = (window.__WHISPER_CUSTOM__ = window.__WHISPER_CUSTOM__ || []);
      if (list.some((c) => c.path === path)) continue;
      const model = { id: "custom:" + String(list.length + 1).padStart(8, "0"), path, name, bytes: 1624555275 };
      list.push(model);
      out.added.push(model);
    }
    return out;
  },
  remove_whisper_custom_model: ({ id }) => {
    window.__WHISPER_CUSTOM__ = (window.__WHISPER_CUSTOM__ || []).filter((c) => c.id !== id);
    return null;
  },
  delete_whisper_model: ({ model }) => { window.__WHISPER_HAVE__ = (window.__WHISPER_HAVE__ || []).filter((m) => m !== model); return null; },
  speech_capabilities: () => window.__OCR_CAPS_TEST__ || [],
  speech_capabilities_elevate: () => { window.__OCR_CAPS_ELEV_DONE__ = true; return null; },
  speech_capabilities_elevated_result: () => (window.__OCR_CAPS_ELEV_DONE__ ? window.__OCR_CAPS_TEST__ || [] : null),
  speech_install_language: () => null,
  speech_install_result: () => ({ ok: true }),
  voice_lang_snooze: () => null,
  voice_lang_ack: () => null,
  open_privacy_mic: () => null,
  open_sound_settings: () => { window.__SOUND_SETTINGS_OPENED__ = true; return null; },
  default_screenshot_dir: () => "C:\\Pictures",
  default_recording_dir: () => { if (window.__CAM_DIR_FAIL__) throw new Error("x"); return "C:/fake/Videos/Recordings"; },
  default_sync_dir: () => "C:\\Data\\prompt-saver-sync",
  // The old sync folder holds three files this app wrote and nothing else, so
  // switching folders asks its three-way question instead of going straight
  // through.
  sync_dir_info: () => ({ path: "C:\\Data\\prompt-saver-sync", ours: 3, foreign: 0 }),
  sync_status: () => ({ enabled: true, last_ok: Math.floor(Date.now() / 1000) - 60, files: 3, paused: false, reason: "", restore_stuck: false }),
  // 503: window.__SYNC_DIR_REFUSE__ lets a probe simulate the backend
  // refusing the switch outright (a folder that was never actually picked
  // through the dialog) -- the frontend must then show the picked folder as
  // never having taken effect, not a misleading "old folder kept" dialog.
  set_sync_dir: (a) => {
    if (window.__SYNC_DIR_REFUSE__) return Promise.reject("dir-not-picked");
    if (window.__SYNC_DIR_WRITEFAIL__) return Promise.reject("the new folder could not be written (3 files), so nothing was deleted");
    window.__SYNC_DIR_CALL__ = { dir: a ? a.dir : null, deleteOld: a ? a.deleteOld : null };
    return 0;
  },
  // One snapshot carries its prompt count and names (61), one is from an older
  // build and has neither: the list has to show both without a gap in the row.
  open_backups_folder: () => null,
  backup_dir_status: () => ({ path: "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/backups", custom: false, sameDrive: false }),
  set_backup_dir: (a) => { SETTINGS.ui_texts.backupDir = a.dir; return { moved: 0, left: 0 }; },
  // 17: p3 edited most recently, then p1, then p9: everything else has no
  // version row (never content-edited, or history was off) and sorts last.
  // None of these three are favorited (favorite: i % 5 === 0); favorites float
  // to the top independently of this sort, which would otherwise confuse the test.
  last_edited_map: () => ({ p3: 3000, p1: 2000, p9: 1000 }),
  // 339: records the format/ids the caller asked for so a probe can assert on
  // it, and returns a count the same shape the real command would (selection
  // size, or the whole fixture library when no ids were passed).
  pick_export_file: () => {
    window.__EXPORT_PICKED__ = (window.__EXPORT_PICKED__ || 0) + 1;
    return window.__PICK_EXPORT_FORMAT__ || "json";
  },
  export_prompts: (a) => {
    window.__EXPORT_CALL__ = a || {};
    return (a && Array.isArray(a.ids)) ? a.ids.length : PROMPTS.length;
  },
  // 88: two new prompts, one duplicate of something already in the library.
  preview_import: () => ({
    path: "C:\\fake\\import.csv",
    hash: "deadbeef",
    items: [
      { name: "New A", duplicate: false },
      { name: "Old B", duplicate: true },
      { name: "New C", duplicate: false },
    ],
  }),
  // 273: the real command rejects a confirm that never sends the preview's
  // hash back -- the stub does the same so a frontend regression that drops
  // the argument fails loudly instead of silently importing.
  import_prompts: (a) => {
    if (!a || !a.hash) throw new Error("import_prompts stub called without hash");
    return { count: 2, network_links_removed: 0 }; // New A + New C from the preview fixture above
  },
  // 446: a folder import picks a folder, then previews every .md/.txt file
  // found in it -- one plain note, one in a tagged subfolder, one too big to read.
  preview_import_folder: () => ({
    dir: "C:\\fake\\notes",
    truncated: false,
    items: [
      { rel_path: "Idea.txt", name: "Idea", tags: [], size: 42, readable: true, skip_reason: "" },
      { rel_path: "Work\\Meeting.md", name: "Meeting", tags: ["Work"], size: 128, readable: true, skip_reason: "" },
      { rel_path: "huge.txt", name: "huge", tags: [], size: 99999999, readable: false, skip_reason: "too-large" },
    ],
  }),
  import_folder_files: (a) => {
    if (!a || !Array.isArray(a.relPaths)) throw new Error("import_folder_files stub called without relPaths");
    return { count: a.relPaths.length, network_links_removed: 0 };
  },
  // Saving an edited screenshot answers with the new path; deleting the unedited file succeeds.
  save_screenshot_now: () => "C:/shots/saved.png",
  delete_screenshot_file: () => true,
  // The real command answers with the name of the backup it just made.
  create_backup: () => "2026-07-26_12-00-00",
  // A test sets window.__BACKUPS_TEST__ to shoot a long list.
  list_backups: () => window.__BACKUPS_TEST__ || [
    { name: "2026-07-25_18-30-00", size: 812345, prompts: 12, items: [
      { name: "Draft reply", chars: 214, kind: "text" },
      { name: "Meeting notes", chars: 0, kind: "text" }, // 103: legacy-cache stand-in (chars unknown -> "-")
    ] },
    { name: "2026-07-24_09-05-00", size: 654321, prompts: null, items: [] },
  ],
  // Three entries so search narrows the list and sorting by name actually
  // moves a row: alphabetically Apple, Draft, Meeting, but Meeting was never
  // edited (date null) and must sort to the end regardless of direction.
  backup_contents: () => ({
    entries: 3, views: 1, tags: 2, last_change: 1700000000,
    program_version: "2.6.0", encrypted: true, unreadable: window.__BACKUP_UNREADABLE__ || 0,
    items: [
      { id: "p1", name: "Draft reply", date: 1700000000, chars: 214, kind: "text" },
      { id: "p2", name: "Meeting notes", date: null, chars: 0, kind: "text" },
      { id: "p3", name: "Apple pie recipe", date: 1690000000, chars: 512, kind: "text" },
    ],
  }),
  recent_copies: () => window.__JOURNAL_LOG__ || PROMPTS.slice(0, 4).map((p, i) => ({ id: p.id, ts: 1750000000 + i, rowid: i + 1 })),
  restore_copy_history: () => null,
  usage_daily_snapshot: () => [],
  delete_copy_entry: () => true,
  // 2: the fixture library is never empty, so the real seeding never actually
  // triggers (matches the backend's own "already has prompts" guard); the mock
  // just needs to exist so the call is tracked, not error out.
  seed_example_prompts: () => [],
  example_prompts_pending: () => examplePristineIds().length,
  // What the media manager left for this window; a probe step sets the fixture before firing the signal.
  take_manager_export: () => { const v = window.__MANAGER_EXPORT__ || null; window.__MANAGER_EXPORT__ = null; return v; },
  take_manager_open_file: () => { const v = window.__MANAGER_OPEN__ || null; window.__MANAGER_OPEN__ = null; return v; },
  dismiss_example_prompts: () => {
    SETTINGS.example_prompt_ids = [];
    SETTINGS.example_prompt_seeds = {};
    return null;
  },
  // Two stored copies from other apps, so the copy history has real entries to list as
  // "copied elsewhere", to dismiss one of, and to snapshot and replay on a clear.
  // Clear and restore stay no-ops so every later check still finds both.
  clip_inbox_list: () => CLIP_INBOX.map((x) => ({ ...x })),
  // Follows a probe's own clip_inbox_list override, so both answers always agree.
  clip_inbox_count: () => RESULTS.clip_inbox_list().length,
  clip_inbox_dismiss: (a) => { CLIP_INBOX = CLIP_INBOX.filter((x) => x.id !== (a && a.id)); return null; },
  restore_clip_inbox: () => null,
  // P31: two snapshots for p6, each one word off from the next, so the diff
  // view has something real to highlight (list_versions is newest-first).
  // 79: two snapshots for p10 (the rotating prompt) with different variant lists,
  // so the per-entry diff/chip/name-change rendering has real rotation data to show.
  list_versions: (a) => (a && a.promptId === "p6" ? [
    { id: 2, ts: 1700000200, name: "Prompt 7", text: "Example draft body number 7." },
    { id: 1, ts: 1700000100, name: "Prompt 7", text: "Example draft text number 7." },
  ] : a && a.promptId === "p10" ? [
    {
      id: 4, ts: 1700000400, name: "Prompt 11",
      text: "Example prompt body number 11, second entry.",
      variants: ["Example prompt body number 11, third entry."],
    },
    {
      id: 3, ts: 1700000300, name: "Prompt eleven (old name)",
      text: "Example prompt body number 11, first entry.",
      variants: [],
    },
  ] : []),
  missing_files: () => [],
  has_backup_password: () => true,
  // One real group, so the duplicate cards actually render and the layout scan has
  // something to measure: an empty list only ever proved the "none found" line.
  find_duplicates: () => [{
    score: 0.94,
    members: [
      { id: "p0", name: PROMPTS[0].name, text: PROMPTS[0].text, usage: 12, views: ["Home"] },
      { id: "p1", name: PROMPTS[1].name, text: PROMPTS[1].text, usage: 3, views: ["Home", "Work"] },
    ],
  }],
  // window.__SIMILAR_HINT_FIXTURE__ lets one probe opt into a hit; every other
  // save the sweep makes along the way (there are many) must see nothing, or
  // its own toast assertions elsewhere would break.
  similar_to_saved: () => window.__SIMILAR_HINT_FIXTURE__
    ? { id: window.__SIMILAR_HINT_FIXTURE__.id, name: window.__SIMILAR_HINT_FIXTURE__.name }
    : null,
  // 443: window.__EDITOR_DRAFT_FIXTURE__ lets one probe supply a crash draft
  // for the boot-time recovery question; every other boot must see none, so
  // the ordinary startup chain never shows the restore dialog by surprise.
  load_editor_draft: () => window.__EDITOR_DRAFT_FIXTURE__ || null,
  save_editor_draft: () => null,
  save_composer_draft: () => null,
  load_composer_draft: () => window.__COMPOSER_DRAFT_FIXTURE__ || null,
  discard_editor_draft: () => null,
  // A release body in the shape GitHub delivers it, so the changelog popup has real
  // Markdown to render (heading, wrapped paragraph, table, bullets, bold, code, link).
  check_update: () => ({
    available: true,
    version: "9.9.9",
    url: "https://example.invalid/setup.exe",
    skipped: false,
    notes: [
      "## Release 9.9.9",
      "",
      "A short intro paragraph that the release notes",
      "wrap over two source lines.",
      "",
      "### Downloads",
      "",
      "| File | Use it when |",
      "|---|---|",
      "| `setup.exe` | Installer |",
      "",
      "### Highlights",
      "",
      "- **Bold lead**: followed by ordinary text.",
      "- A bullet with `code` and a [link](https://example.invalid).",
    ].join("\n"),
  }),
  // 404: nothing new by default, so an unrelated probe boot never gets a
  // surprise startup toast sitting over its own buttons.
  // window.__WHATS_NEW_FIXTURE__ lets one probe supply a real range.
  whats_new_check: () => window.__WHATS_NEW_FIXTURE__ || { sections: [] },
  whats_new_current: () => ([
    { version: "1.2.0", markdown: "## Prompt Saver 1.2.0\n\nCurrent version only." },
  ]),
  // 451: a small stand-in for the real, build-time generated list (src-tauri/build.rs) --
  // one crate resolved to a bundled license text, one manual entry with a note and a
  // text, and one with a note but no text (a public-domain style entry) so the "never a
  // blank panel" fallback in the main window has something to cover.
  third_party_notices: () => JSON.stringify({
    generatedFromCrateCount: 1,
    entries: [
      { name: "examplecrate", version: "1.0.0", license: "MIT OR Apache-2.0", licenseId: "MIT", note: null },
      { name: "FFmpeg", version: "9.1", license: "GPL-3.0-or-later", licenseId: "GPL-3.0-or-later", note: "Runs as a separate subprocess." },
      { name: "SQLite", version: "bundled", license: "Public Domain", licenseId: null, note: null },
    ],
    licenseTexts: {
      MIT: "MIT License\n\nPermission is hereby granted...",
      "GPL-3.0-or-later": "GNU General Public License, version 3 or later (summary)...",
    },
  }),
  // The FULL prompt, image bytes included: the editor's one fetch when it opens.
  get_prompt: (a) => {
    const p = PROMPTS.find((x) => x.id === (a && a.id)) || PROMPTS[0];
    if (p.secret && !SECRET_UNLOCKED) throw "secret-locked";
    return { ...p, image: STUB_IMAGES.get(p.id) || "" };
  },
  // 408: "Save as new entry" -- looks the version id up against the same P31/79
  // fixtures list_versions already hands out, then pushes a genuinely new prompt
  // onto the shared PROMPTS array so a following get_state actually shows it.
  restore_version_as_new: (a) => {
    const byId = {
      1: { pid: "p6", name: "Prompt 7", text: "Example draft text number 7.", variants: [] },
      2: { pid: "p6", name: "Prompt 7", text: "Example draft body number 7.", variants: [] },
      3: { pid: "p10", name: "Prompt eleven (old name)", text: "Example prompt body number 11, first entry.", variants: [] },
      4: {
        pid: "p10", name: "Prompt 11",
        text: "Example prompt body number 11, second entry.",
        variants: ["Example prompt body number 11, third entry."],
      },
    };
    const v = byId[a && a.versionId];
    const source = v && PROMPTS.find((p) => p.id === v.pid);
    if (!v || !source) return null;
    const suffix = (a && a.suffix) || "";
    const created = {
      ...source,
      id: "restored-" + a.versionId,
      name: suffix ? v.name + " " + suffix : v.name,
      text: v.text,
      variants: v.variants,
      favorite: false,
      tags: [],
      notes: "",
      hotkey: "",
      hotkey_paste: "",
    };
    PROMPTS.push(created);
    return created;
  },
  // 91: trash: restore/purge mutate the shared TRASH/PROMPTS fixtures so the dialog
  // reflects real effects, the way batch_prompts already mirrors "color" onto PROMPTS.
  list_trash: () => JSON.parse(JSON.stringify(TRASH)),
  restore_prompt: (a) => {
    const idx = TRASH.findIndex((p) => p.id === (a && a.id));
    if (idx < 0) throw "Prompt not found";
    const [p] = TRASH.splice(idx, 1);
    p.trashed_at = 0;
    PROMPTS.push(p);
    // The real command answers with the restored prompt and the settings, not the whole list.
    return { prompt: JSON.parse(JSON.stringify(p)), settings: JSON.parse(JSON.stringify(SETTINGS)) };
  },
  // Undo snapshot taken before a batch delete, and the one-call restore that uses it.
  placement_snapshot: (a) => ((a && a.ids) || []).map((id) => ({ id, views: [], floating: null, float_scale: null, video_prefs: null, tile_folder: null, float_folder: null })),
  restore_prompts_batch: (a) => {
    for (const pl of (a && a.placements) || []) {
      const idx = TRASH.findIndex((p) => p.id === pl.id);
      if (idx >= 0) {
        const [p] = TRASH.splice(idx, 1);
        p.trashed_at = 0;
        PROMPTS.push(p);
      }
    }
    return { prompts: JSON.parse(JSON.stringify(PROMPTS)), settings: JSON.parse(JSON.stringify(SETTINGS)) };
  },
  purge_prompt: (a) => {
    const idx = TRASH.findIndex((p) => p.id === (a && a.id));
    if (idx >= 0) TRASH.splice(idx, 1);
    return JSON.parse(JSON.stringify(TRASH));
  },
  empty_trash: () => { TRASH.length = 0; return []; },
  // Recent-messages ring buffer, always collecting like the real command.
  log_error: (a) => {
    ERROR_LOG.unshift({ ts: Math.floor(Date.now() / 1000), text: (a && a.text) || "", origin: (a && a.origin) || "", raw: (a && a.raw) || null });
    const max = 100;
    ERROR_LOG.length = Math.min(ERROR_LOG.length, max);
    return null;
  },
  list_error_log: () => JSON.parse(JSON.stringify(ERROR_LOG)),
  clear_error_log: () => { ERROR_LOG.length = 0; return null; },
  // F8/P11: shared by the library's and the grid's bulk toolbars. The caller
  // (doBatch/doGridBatch) already mirrors "delete"/"color" onto its own local
  // prompts array, so this only needs to track the call and hand back settings.
  batch_prompts: (a) => {
    const ids = (a && a.ids) || [];
    if (a && a.action === "color") {
      for (const id of ids) { const p = PROMPTS.find((x) => x.id === id); if (p) p.color = a.color || ""; }
    }
    // Tag actions touch the prompts' own tag lists, the way the backend does.
    if (a && (a.action === "tag-add" || a.action === "tag-remove")) {
      const key = String(a.tag || "").trim().toLowerCase();
      for (const id of ids) {
        const p = PROMPTS.find((x) => x.id === id);
        if (!p) continue;
        const has = (p.tags || []).some((t) => t.toLowerCase() === key);
        if (a.action === "tag-add" && !has) p.tags = [...(p.tags || []), String(a.tag).trim()];
        if (a.action === "tag-remove") p.tags = (p.tags || []).filter((t) => t.toLowerCase() !== key);
      }
    }
    // 51: mirrors the real backend enough for the "also show in" popover to see a
    // genuine placement change, not just a settings echo.
    if (a && (a.action === "addView" || a.action === "removeView")) {
      const view = SETTINGS.views.find((v) => v.id === a.viewId);
      if (view) {
        const key = view.cols + "x" + view.rows;
        const layout = view.layouts[key] || (view.layouts[key] = {});
        if (a.action === "removeView") {
          for (const id of ids) delete layout[id];
          view.members = (view.members || []).filter((m) => !ids.includes(m));
        } else {
          const need = ids.filter((id) => !(id in layout));
          const free = view.cols * view.rows - Object.keys(layout).length;
          if (need.length > free) throw new Error("view-full:" + (need.length - free));
          for (const id of ids) {
            if (!(view.members || (view.members = [])).includes(id)) view.members.push(id);
            if (id in layout) continue;
            const { cell } = firstFreeCell(view);
            if (cell) layout[id] = cell;
          }
        }
      }
    }
    // Dragging a tile onto a view tab moves it there in one call -- mirrors the
    // real backend's single-write moveView: place into the target (all-or-nothing,
    // same capacity check addView uses above), only then drop it from the source.
    if (a && a.action === "moveView") {
      const to = SETTINGS.views.find((v) => v.id === a.viewId);
      const from = SETTINGS.views.find((v) => v.id === a.fromViewId);
      if (to) {
        const toKey = to.cols + "x" + to.rows;
        const toLayout = to.layouts[toKey] || (to.layouts[toKey] = {});
        const need = ids.filter((id) => !(id in toLayout));
        const free = to.cols * to.rows - Object.keys(toLayout).length;
        if (need.length > free) throw new Error("view-full:" + (need.length - free));
        for (const id of ids) {
          if (!(to.members || (to.members = [])).includes(id)) to.members.push(id);
          if (id in toLayout) continue;
          const { cell } = firstFreeCell(to);
          if (cell) toLayout[id] = cell;
        }
        const sources = a.fromViewId ? [from] : SETTINGS.views;
        for (const source of sources) {
          if (!source || source === to) continue;
          for (const layout of Object.values(source.layouts)) {
            for (const id of ids) delete layout[id];
          }
          source.members = (source.members || []).filter((m) => !ids.includes(m));
        }
      }
    }
    return JSON.parse(JSON.stringify(SETTINGS));
  },
  // Mirrors the backend: a new prompt lands on the active view's first free cell,
  // same firstFreeCell scan the folder-dissolve stub above already uses.
  add_prompt: (a) => {
    const prompt = {
      id: "new" + (PROMPTS.length + 1), name: a.name || "", text: a.text || "",
      // Like the backend: the bytes stay out of the prompt list, only the fact
      // and a revision travel with it.
      color: a.color || "", has_image: !!a.image, image_rev: a.image ? 1 : 0, show_image: !!a.showImage,
      copy_image: !!a.copyImage, file_path: a.filePath || "", icon_path: a.iconPath || "",
      caption: a.caption || "", caption_size: a.captionSize || 0, font: a.font || "",
      font_size: a.fontSize || 0, favorite: !!a.favorite, tags: a.tags || [],
      notes: a.notes || "", hotkey: a.hotkey || "", hotkey_paste: a.hotkeyPaste || "",
      variants: a.variants || [], rotate_mode: a.rotateMode || "",
    };
    if (a.image) STUB_IMAGES.set(prompt.id, a.image);
    PROMPTS.push(prompt);
    const view = SETTINGS.views.find((v) => v.id === SETTINGS.active_view);
    if (view) {
      const { layout, cell } = firstFreeCell(view);
      if (cell) layout[prompt.id] = cell;
    }
    return prompt;
  },
  // Item 1: the popup's per-prompt rows write straight through this (no editor
  // save step of their own); mirrors the real backend's "hands back what it
  // really stored" contract closely enough for the wiring the smoke test proves.
  update_prompt: (a) => {
    const p = PROMPTS.find((x) => x.id === (a && a.id));
    if (!p) return null;
    // Like the backend: a text that differs from what the editor started from, on the stored side
    // as well as in what is being saved, is not overwritten.
    if (a.baseText !== undefined) {
      const same = (text, variants) => text === p.text && JSON.stringify(variants) === JSON.stringify(p.variants || []);
      if (!same(a.baseText, a.baseVariants) && !same(a.text ?? p.text, a.variants ?? p.variants ?? [])) throw "edit-conflict";
    }
    if (a.hotkey !== undefined) p.hotkey = a.hotkey;
    if (a.tags !== undefined) p.tags = a.tags;
    if (a.hotkeyPaste !== undefined) p.hotkey_paste = a.hotkeyPaste;
    if (a.hotkey === "") p.hotkey_paste = "";
    // Like the backend, only what the caller sends is written.
    if (a.name !== undefined) p.name = a.name;
    if (a.text !== undefined) p.text = a.text;
    if (a.color !== undefined) p.color = a.color;
    if (a.variants !== undefined) p.variants = a.variants;
    if (a.rotateMode !== undefined) p.rotate_mode = a.rotateMode;
    if (a.rotateAuto !== undefined) p.rotate_auto = a.rotateAuto;
    if (a.filePath !== undefined) p.file_path = a.filePath;
    if (a.image !== undefined) p.image = a.image;
    if (a.showImage !== undefined) p.show_image = a.showImage;
    if (a.copyImage !== undefined) p.copy_image = a.copyImage;
    return p;
  },
  // Persists the active view's arrangement so a later get_state shows it, like the
  // backend does; without this every re-fetch snapped a moved tile back.
  set_layout: (a) => {
    const view = SETTINGS.views.find((v) => v.id === (a && a.viewId));
    if (view && a.layout) {
      view.layouts[a.cols + "x" + a.rows] = JSON.parse(JSON.stringify(a.layout));
      // Like the backend: a prompt placed on the grid becomes a member.
      for (const id of Object.keys(a.layout)) {
        if (PROMPTS.some((p) => p.id === id) && !(view.members || (view.members = [])).includes(id)) view.members.push(id);
      }
    }
    return null;
  },
  set_active_view: (a) => {
    if (SETTINGS.views.some((v) => v.id === (a && a.id))) SETTINGS.active_view = a.id;
    return clone();
  },
  add_view: (a) => {
    const id = "v" + (SETTINGS.views.length + 1);
    SETTINGS.views.push({ id, name: (a && a.name) || "", cols: 5, rows: 4, layouts: {}, color: (a && a.color) || "", members: [] });
    SETTINGS.active_view = id;
    return clone();
  },
  rename_view: (a) => {
    const view = SETTINGS.views.find((v) => v.id === (a && a.id));
    if (view && a.name) view.name = a.name;
    return clone();
  },
  set_view_color: (a) => {
    const view = SETTINGS.views.find((v) => v.id === (a && a.id));
    if (view) view.color = (a && a.color) || "";
    return clone();
  },
  // 440: a pure reorder of SETTINGS.views by id -- mirrors reorder_views_by_id.
  // An id missing from `order` keeps its old relative place instead of vanishing.
  reorder_views: (a) => {
    const order = (a && a.order) || [];
    const byId = new Map(SETTINGS.views.map((v) => [v.id, v]));
    const out = [];
    for (const id of order) {
      const v = byId.get(id);
      if (v) { out.push(v); byId.delete(id); }
    }
    for (const v of SETTINGS.views) { if (byId.has(v.id)) out.push(v); }
    SETTINGS.views = out;
    return clone();
  },
  // Mirror of the backend's rebuild_view_layout: membership never
  // changes here, only where a member sits. Keeps whatever still fits at the new
  // size, then seats members on their remembered cells (the size being left first,
  // then the other saved sizes in order), then the rest in the first free cell - one
  // left without room stays a member with no cell (overflow), never dropped from `members`.
  set_view_grid: (a) => {
    const view = SETTINGS.views.find((v) => v.id === (a && a.id));
    if (view) {
      const left = view.cols + "x" + view.rows;
      view.cols = a.cols;
      view.rows = a.rows;
      const key = view.cols + "x" + view.rows;
      const folderMembers = new Set(
        SETTINGS.tile_folders.filter((f) => f.view_id === view.id).flatMap((f) => f.members)
      );
      const folderCells = SETTINGS.tile_folders
        .filter((f) => f.view_id === view.id)
        .map((f) => f.cell[0] + "," + f.cell[1]);
      const layout = view.layouts[key] || (view.layouts[key] = {});
      for (const [pid, cell] of Object.entries(layout)) {
        if (
          !view.members.includes(pid) || folderMembers.has(pid) ||
          folderCells.includes(cell[0] + "," + cell[1]) ||
          cell[0] >= view.cols || cell[1] >= view.rows
        ) delete layout[pid];
      }
      const occupied = new Set(folderCells);
      for (const c of Object.values(layout)) occupied.add(c[0] + "," + c[1]);
      const fallback = {};
      for (const k of Object.keys(view.layouts).filter((k) => k !== key && k !== left).sort()) {
        for (const [pid, cell] of Object.entries(view.layouts[k])) fallback[pid] = fallback[pid] || cell;
      }
      const loose = view.members.filter((pid) => !folderMembers.has(pid));
      for (const remembered of [left !== key ? view.layouts[left] || {} : {}, fallback]) {
        for (const pid of loose) {
          const cell = remembered[pid];
          if (layout[pid] || !cell || cell[0] >= view.cols || cell[1] >= view.rows) continue;
          if (occupied.has(cell[0] + "," + cell[1])) continue;
          layout[pid] = [...cell];
          occupied.add(cell[0] + "," + cell[1]);
        }
      }
      for (const pid of loose) {
        if (layout[pid]) continue;
        outer: for (let row = 0; row < view.rows; row++) {
          for (let col = 0; col < view.cols; col++) {
            if (!occupied.has(col + "," + row)) {
              layout[pid] = [col, row];
              occupied.add(col + "," + row);
              break outer;
            }
          }
        }
      }
    }
    return clone();
  },
  delete_view: (a) => {
    if (SETTINGS.views.length > 1) SETTINGS.views = SETTINGS.views.filter((v) => v.id !== (a && a.id));
    if (!SETTINGS.views.some((v) => v.id === SETTINGS.active_view)) SETTINGS.active_view = SETTINGS.views[0]?.id || "";
    return clone();
  },
  // F27 grid folders: same answers as the backend: the settings blob, invariants
  // applied (no prompt in two folders, under two members dissolves).
  save_tile_folder: (a) => {
    const members = (a && a.members) || [];
    for (const f of SETTINGS.tile_folders) {
      if (f.id !== (a && a.id)) f.members = f.members.filter((m) => !members.includes(m));
    }
    const at = SETTINGS.tile_folders.find((f) => f.id === (a && a.id));
    if (at) { at.name = a.name; at.color = a.color; at.cell = a.cell; at.members = members; }
    else SETTINGS.tile_folders.push({ id: "tf" + (SETTINGS.tile_folders.length + 1), name: a.name, color: a.color, view_id: a.viewId, cell: a.cell, members });
    SETTINGS.tile_folders = SETTINGS.tile_folders.filter((f) => f.members.length >= 2);
    return clone();
  },
  take_out_of_tile_folder: (a) => {
    const f = SETTINGS.tile_folders.find((x) => x.members.includes(a && a.id));
    for (const g of SETTINGS.tile_folders) g.members = g.members.filter((m) => m !== (a && a.id));
    SETTINGS.tile_folders = SETTINGS.tile_folders.filter((g) => g.members.length >= 2);
    const view = f && SETTINGS.views.find((v) => v.id === f.view_id);
    if (view && a.cell && a.cell[0] < view.cols && a.cell[1] < view.rows) {
      const key = view.cols + "x" + view.rows;
      const layout = view.layouts[key] || (view.layouts[key] = {});
      for (const [pid, c] of Object.entries(layout)) if (c[0] === a.cell[0] && c[1] === a.cell[1]) delete layout[pid];
      layout[a.id] = a.cell;
    }
    return clone();
  },
  delete_tile_folder: (a) => {
    const f = SETTINGS.tile_folders.find((x) => x.id === (a && a.id));
    SETTINGS.tile_folders = SETTINGS.tile_folders.filter((x) => x.id !== (a && a.id));
    const view = f && SETTINGS.views.find((v) => v.id === f.view_id);
    if (view) {
      // Other folders still on this view keep their own cell: a dissolved member
      // must not be handed one of those, or it saves fine but never renders.
      const otherCells = SETTINGS.tile_folders.filter((g) => g.view_id === f.view_id).map((g) => g.cell);
      for (const member of f.members) {
        const { layout, cell } = firstFreeCell(view, otherCells);
        if (cell) layout[member] = cell;
      }
    }
    return clone();
  },
  // The tag commands answer with the settings blob, like the real backend.
  // Mirrors the backend's rename_tag_in + its color-transfer rule closely enough
  // for the tag manager's own refresh() (a real get_state fetch) to see the
  // renamed/merged result -- renaming onto an existing tag key dedupes per
  // prompt exactly like a merge would.
  rename_tag: (a) => {
    const oldKey = String((a && a.old) || "").trim().toLowerCase();
    const newName = String((a && a.new) || "").trim();
    for (const p of PROMPTS) {
      if (!(p.tags || []).some((t) => t.toLowerCase() === oldKey)) continue;
      const kept = [];
      for (const t of p.tags) {
        const name = t.toLowerCase() === oldKey ? newName : t;
        if (!kept.some((k) => k.toLowerCase() === name.toLowerCase())) kept.push(name);
      }
      p.tags = kept;
    }
    return clone();
  },
  delete_tag: () => JSON.parse(JSON.stringify(SETTINGS)),
  // The copy commands report success; the UI skips everything that follows a copy
  // (feedback, history, auto-paste) when they come back falsy.
  // 32: order-mode only (random's shuffle-bag is covered by the 5 Rust unit tests,
  // not re-proven here); enough to exercise the peek→copy→commit wiring for real.
  copy_prompt: (a) => {
    const p = PROMPTS.find((x) => x.id === (a && a.id));
    if (p && p.secret && !SECRET_UNLOCKED) throw "secret-locked";
    if (p) {
      const total = 1 + (p.variants || []).length;
      const idx = (ROTATE_POS.get(p.id) || 0) % total;
      window.__LAST_COPY__ = idx === 0 ? p.text : p.variants[idx - 1];
      if (total > 1) ROTATE_POS.set(p.id, (idx + 1) % total);
    }
    return true;
  },
  rotation_peek: (a) => {
    // 230: opt-in gate for the stale-peek-reply race test -- when a probe sets
    // window.__ROTATION_PEEK_GATE__ to an array, this call parks its resolver
    // there instead of answering immediately, so the probe can deliver a newer
    // rotation-changed push first and resolve the stale peek after. Unset (the
    // default) behaves exactly as before for every other test.
    if (Array.isArray(window.__ROTATION_PEEK_GATE__)) {
      return new Promise((resolve) => { window.__ROTATION_PEEK_GATE__.push({ resolve }); });
    }
    const p = PROMPTS.find((x) => x.id === (a && a.id));
    if (!p) return null;
    const total = 1 + (p.variants || []).length;
    const idx = (ROTATE_POS.get(p.id) || 0) % total;
    // 33: the stub only ever simulates sequential advance (real random-bag shuffling
    // is a backend concern, proven in Rust unit tests); pos = idx + 1 mirrors what
    // order mode itself returns, which is all the UI-side wiring needs to exercise.
    return { index: idx, pos: idx + 1, total, text: idx === 0 ? p.text : p.variants[idx - 1] };
  },
  rotation_commit: (a) => {
    const p = PROMPTS.find((x) => x.id === (a && a.id));
    if (!p) return null;
    const total = 1 + (p.variants || []).length;
    // Like the backend: a commit carrying the peeked index only advances while the pointer
    // still sits there.
    const advance = () => {
      const at = (ROTATE_POS.get(p.id) || 0) % total;
      if (a.served != null && a.served !== at) return null;
      if (total > 1) ROTATE_POS.set(p.id, (at + 1) % total);
      return null;
    };
    // A probe can make the commit land late, like a backend worker that has to
    // wait for the store lock while a later peek is already queued.
    if (window.__ROTATION_COMMIT_DELAY__) {
      return new Promise((resolve) => setTimeout(() => resolve(advance()), window.__ROTATION_COMMIT_DELAY__));
    }
    return advance();
  },
  // The resolved text is kept so the probe can assert what the placeholders became.
  copy_text: (a) => {
    window.__LAST_COPY__ = a && a.text;
    // The id decides whether the backend opens an auto-advance session, so a probe
    // has to be able to see whether this path handed one over.
    window.__LAST_COPY_ID__ = a && a.id;
    return true;
  },
  clipboard_text: () => "CLIPTEXT",
  // The text-recognition menu: a format check that decides whether its clipboard entry shows,
  // and the full-size read that runs only on that entry's click. No picture unless a probe sets one.
  clipboard_has_image: () => false,
  ocr_clipboard_image: () => null,
  // Always offer the portable take-over so the dialog is exercised on every run.
  takeover_offer: () => ({ path: "C:\\Users\\Public\\AppData\\Roaming\\Example-Store", size: 812345, prompts: 7 }),
  takeover_apply: () => null,
  pick_backup_file: () => "C:\\Backups\\Backup 2026-07-25.psb",
  // Refuses until a password is supplied: drives the retry prompt.
  import_all: (a) => {
    if (!a || !a.password) throw new Error("password-required");
    if (a.password !== "letmein") throw new Error("wrong password or corrupt backup");
    return { name: "Backup 2026-07-25.psb", count: 12, dropped_hotkeys: 2 };
  },
  focus_main_window: () => null,
  // 19: the picker's right-click history popover: a fixed, non-empty list so
  // the happy path (list, click, copy) is exercised on every run.
  pick_history: () => ["#AABBCC", "#112233"],
  copy_pick_history_entry: (a) => { window.__LAST_COPY__ = a && a.hex; return (a && a.hex) || ""; },
  os_user_name: () => "tester",
  // F20: the backend is the authority on a capture. Same three answers the real
  // check gives, so the editor's inline error is driven by a real rejection.
  key_labels: () => ({}),
  check_hotkey: (a) => {
    const accel = String((a && a.hotkey) || "").toLowerCase();
    if (/^(commandorcontrol|ctrl)\+[a-z]$/.test(accel)) throw new Error("hotkey-system");
    if (accel === "commandorcontrol+alt+b") throw new Error("hotkey-conflict");
    return null;
  },
  set_hotkey: ({ slot, combo }) => {
    const fields = { app: "hotkey", voice: "voice_hotkey", recStop: "rec_stop_hotkey", recPause: "rec_pause_hotkey" };
    if (!Object.hasOwn(fields, slot)) throw new Error("unknown hotkey slot");
    if (slot === "app" || slot === "voice") RESULTS.check_hotkey({ hotkey: combo });
    SETTINGS[fields[slot]] = combo;
    return null;
  },
  // F12: the standalone fill-in window. The main window hands over a request here;
  // the small window (vars.html) pulls it and answers.
  open_var_window: (a) => { window.__VAR_PAYLOAD__ = a && a.payload; return null; },
  var_window_payload: () => JSON.stringify({ gen: 1, payload: JSON.stringify(varRequest()) }),
  var_window_result: (a) => { window.__VAR_RESULT__ = (a && a.values) ?? null; return null; },
  var_window_fit: () => null,
  // F25 pill folders: one folder with five members, so the closed icon has more
  // previews than the 2x2 grid shows and the badge has a real count.
  float_folder_state: () => ({ id: "f1", name: "Drafts", scale: 1, cols: 3, members: PROMPTS.slice(0, 5) }),
  // The backend answers with the layout it applied to the window (logical px).
  expand_float_folder: (a) => ({
    side: "below",
    icon_x: 0, icon_y: 0,
    pop_x: 0, pop_y: 102,
    width: Math.max(96, (a && a.width) || 96),
    height: 102 + ((a && a.height) || 0),
  }),
  collapse_float_folder: () => null,
  set_float_folder_scale: () => null,
  // Free pill resize: the backend takes the cursor itself; a started drag answers true.
  float_resize_start: () => true,
  float_resize_move: () => null,
  float_resize_end: () => null,
  dissolve_float_folder: () => null,
  remove_folder_member: () => null,
  rename_float_folder: () => null,
  folder_rename_request: () => null,
  float_folder_drop: () => false,
  // Pin/unpin a floating button. Like the backend: "pinned" is the settings entry,
  // the answer is the state the prompt was left in, and the position is only a
  // placeholder here because no real pill window exists in the stub.
  toggle_floating: (a) => {
    const id = a && a.id;
    if (!id) return false;
    if (SETTINGS.floating[id]) {
      delete SETTINGS.floating[id];
      return false;
    }
    SETTINGS.floating[id] = { x: 0, y: 0 };
    return true;
  },
  // Screenshot overlay: no capture session, nothing to draw.
  snip_should_begin: () => false,
  snip_background: () => null,
  snip_windows: () => [],
  snip_present: () => false,
  // The period (periodDays 7, 30, 365 or 0 = all time) changes the ranking, the chart and the
  // figures; 30 keeps the original 14 chart days the layout probes count.
  usage_stats: (a) => {
    const days = a && a.periodDays != null ? a.periodDays : 0;
    const wk = (n) => Array.from({ length: n }, (_, i) => ({ ts: Date.UTC(2025, 6, 28 + 7 * i) / 1000, count: (i * 7) % 11 }));
    const months = [3, 0, 12, 7].map((count, i) => ({ ts: Date.UTC(2026, 3 + i, 1) / 1000, count }));
    const chart = days === 7 ? [1, 0, 3, 2, 0, 4, 1].map((count, i) => ({ ts: Date.UTC(2026, 6, 19 + i) / 1000, count }))
      : days === 365 ? wk(52)
      : days === 0 ? months
      // 14 local days, oldest first (ts = local midnight written as UTC).
      : [0, 1, 0, 3, 2, 0, 0, 4, 1, 0, 2, 1, 0, 2].map((count, i) => ({ ts: Date.UTC(2026, 6, 12 + i) / 1000, count }));
    const top = days === 7 ? [{ name: "Prompt 2", count: 5 }, { name: "Prompt 1", count: 3 }]
      : [{ name: "Prompt 1", count: 9 }, { name: "Prompt 2", count: 6 }, { name: "Prompt 3", count: 2 }];
    return {
      total_prompts: 12, copies7: 5,
      top,
      never_used: [{ name: "Prompt 9", count: 0 }],
      copies_today: 2, copies30: 23, copies_total: 87, used_prompts: 8, favorites: 3, archived: 1,
      period_days: days, period_copies: days === 7 ? 8 : days === 365 ? 61 : days === 0 ? 87 : 23,
      // The per-day counts begin inside the longer periods, so their "since" hint shows.
      data_since: Date.UTC(2026, 3, 9) / 1000,
      period_start: days === 0 ? null : Date.UTC(2026, 6, 25 - days) / 1000,
      daily: chart,
      tools: [{ name: "screenshot", count: 14, last_used: 1784000000 }, { name: "ocr", count: 5, last_used: 0 }, { name: "no_such_tool", count: 1, last_used: 0 }],
    };
  },
  export_stats: () => 12,
  storage_breakdown: () => ({
    items: [
      { key: "database", path: "C:\\data\\data.db", bytes: 2500000, count: 2, capped: false, denied: false },
      { key: "attachments", path: "", bytes: 800000, count: 3, capped: false, denied: false },
      { key: "screenshots", path: "C:\\Pictures\\Screenshots", bytes: 1200000, count: 4, capped: false, denied: false },
      { key: "discarded_screenshots", path: "C:\\Pictures\\Screenshots\\verworfen", bytes: 300000, count: 1, capped: false, denied: false },
      { key: "recordings", path: "C:\\Videos\\Prompt Saver", bytes: 5000000, count: 2, capped: false, denied: false },
      { key: "discarded_recordings", path: "C:\\Videos\\Prompt Saver\\verworfen", bytes: 0, count: 0, capped: false, denied: false },
      { key: "backups", path: "C:\\data\\backups", bytes: 3000000, count: 5, capped: false, denied: false },
      { key: "temp_files", path: "C:\\Temp\\prompt-saver", bytes: 40000, count: 1, capped: false, denied: false },
      { key: "edit_states", path: "", bytes: 15000, count: 2, capped: false, denied: false },
      { key: "crash_log", path: "C:\\data\\crash.log", bytes: 0, count: 0, capped: false, denied: false },
    ],
    total_bytes: 12555000,
    measured_at: 1750000000,
  }),
  open_storage_folder: () => null,
  retention_overview: () => ({
    items: [
      { key: "trash", count: 3, bytes: 12000 },
      { key: "copyHistory", count: 40, bytes: 400 },
      { key: "clipInbox", count: 1, bytes: 20 },
      { key: "recordings", count: 2, bytes: 5000000 },
      { key: "discardedRecordings", count: 0, bytes: 0 },
      { key: "tempExports", count: 1, bytes: 40000 },
      { key: "editStates", count: 2, bytes: 15000 },
    ],
    measured_at: 1750000000,
  }),
  sweep_trash_now: () => [3, 12000],
  trim_copy_history_now: () => [40, 400],
  sweep_clip_export_temp_now: () => [1, 40000],
  sweep_edit_states_now: () => 2,
  sweep_discarded_recordings_now: () => [0, 0],
};

// What the main window sends to vars.html: one free-text row with the remember switch and
// one choice row, so the small window renders both shapes.
function varRequest() {
  return {
    theme: window.__SHOT_THEME__ || "dark",
    vars: themeVarsOf(),
    lang: stubLang(),
    askRemember: true,
    rows: [
      { name: "Topic", options: [], value: "roadmap", remember: true },
      { name: "tone", options: ["formal", "casual", "witty"], value: "casual", remember: false },
    ],
  };
}

// Mirrors theme_vars_of in theme.rs: overrides only for an active custom theme.
function themeVarsOf() {
  if (!SETTINGS.ui_flags || SETTINGS.ui_flags.customThemes !== true) return {};
  const id = String(SETTINGS.theme || "").startsWith("custom:") ? SETTINGS.theme.slice(7) : "";
  const ct = (SETTINGS.custom_themes || []).find((c) => c.id === id);
  return ct ? { ...ct.vars } : {};
}
function stubLang() {
  return SETTINGS.language && SETTINGS.language !== "auto" ? SETTINGS.language : "en";
}
// Copied from the tray label tables in model_consts.rs; tests/ui/stub_tray_text_check.js keeps them equal.
const TRAY_TEXT = {
  en: { open: "Open", quit: "Quit", recent: "Recently used", favs: "Favorites", search: "Search…" },
  de: { open: "Öffnen", quit: "Beenden", recent: "Zuletzt benutzt", favs: "Favoriten", search: "Suchen…" },
  es: { open: "Abrir", quit: "Salir", recent: "Usados recientemente", favs: "Favoritos", search: "Buscar…" },
  it: { open: "Apri", quit: "Esci", recent: "Usati di recente", favs: "Preferiti", search: "Cerca…" },
  pt: { open: "Abrir", quit: "Sair", recent: "Usados recentemente", favs: "Favoritos", search: "Pesquisar…" },
  pl: { open: "Otwórz", quit: "Zakończ", recent: "Ostatnio używane", favs: "Ulubione", search: "Szukaj…" },
  zh: { open: "打开", quit: "退出", recent: "最近使用", favs: "收藏", search: "搜索…" },
  ja: { open: "開く", quit: "終了", recent: "最近使ったもの", favs: "お気に入り", search: "検索…" },
  nl: { open: "Openen", quit: "Afsluiten", recent: "Onlangs gebruikt", favs: "Favorieten", search: "Zoeken…" },
  tr: { open: "Aç", quit: "Çıkış", recent: "Son kullanılanlar", favs: "Favoriler", search: "Ara…" },
  ro: { open: "Deschide", quit: "Ieșire", recent: "Utilizate recent", favs: "Favorite", search: "Caută…" },
  fr: { open: "Ouvrir", quit: "Quitter", recent: "Utilisés récemment", favs: "Favoris", search: "Rechercher…" },
};

const noopWindow = {
  // floating.js derives the prompt id from the window label, folder.js the folder id.
  // A probe page may name another pill prompt through window.__FLOAT_PROMPT_ID__.
  get label() {
    return location.pathname.endsWith("folder.html") ? "folder-f1" : "float-" + (window.__FLOAT_PROMPT_ID__ || "p0");
  },
  listen: async () => () => {}, onCloseRequested: async () => () => {},
  onFocusChanged: async () => () => {}, onResized: async () => () => {},
  // A page can fire the registered move callbacks through window.__MOVED_CBS__.
  onMoved: async (cb) => { (window.__MOVED_CBS__ = window.__MOVED_CBS__ || []).push(cb); return () => {}; },
  onScaleChanged: async () => () => {},
  onThemeChanged: async () => () => {}, setAlwaysOnTop: async () => {},
  setSize: async () => {}, setPosition: async () => {},
  outerPosition: async () => ({ x: 0, y: 0 }),
  outerSize: async () => ({ width: innerWidth, height: innerHeight }),
  startDragging: async () => {}, startResizeDragging: async () => {}, setIgnoreCursorEvents: async () => {},
  minimize: async () => {}, maximize: async () => {}, unmaximize: async () => {},
  toggleMaximize: async () => { window.__MAXIMIZED__ = !window.__MAXIMIZED__; },
  isMaximized: async () => !!window.__MAXIMIZED__, close: async () => {}, hide: async () => {},
  show: async () => {}, setFocus: async () => {}, unminimize: async () => {},
  innerSize: async () => ({ width: innerWidth, height: innerHeight }),
  scaleFactor: async () => 1, setZoom: async () => {},
};

// Backend events are kept so the probe can deliver one (window.__FIRE__), which is
// the only way to exercise a code path the backend normally starts: e.g. a prompt
// hotkey being pressed while the app sits in the tray.
const LISTENERS = {};
// A probe swaps a single command result in place (e.g. the box a resize step returns).
window.__STUB_RESULTS__ = RESULTS;
window.__FIRE__ = (event, payload) => {
  for (const fn of LISTENERS[event] || []) fn({ event, payload });
};

window.__TAURI__ = {
  core: {
    invoke: async (cmd, args, opts) => {
      // A raw-bytes call (the screenshot editor's image) is recorded in the shape its handlers and
      // probes read: the bytes as a png data URL, each x-<name> header as a camelCase argument.
      // The unchanged call is kept in __SMOKE_RAW__ for a probe that checks the wire format.
      if (args instanceof Uint8Array || args instanceof ArrayBuffer) {
        const bytes = args instanceof Uint8Array ? args : new Uint8Array(args);
        (window.__SMOKE_RAW__ = window.__SMOKE_RAW__ || []).push({ cmd, size: bytes.length, headers: { ...((opts && opts.headers) || {}) }, head: Array.from(bytes.slice(0, 4)) });
        // Built on first read only: a probe that measures the main thread must not pay for the
        // base64 text of a large image the real backend never sees as text.
        let url = null;
        const decoded = {};
        Object.defineProperty(decoded, "dataUrl", {
          enumerable: true,
          get() {
            if (url === null) {
              let bin = "";
              for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
              url = "data:image/png;base64," + btoa(bin);
            }
            return url;
          },
        });
        for (const [k, v] of Object.entries((opts && opts.headers) || {})) {
          decoded[k.replace(/^x-/, "").replace(/-([a-z])/g, (_, c) => c.toUpperCase())] = decodeURIComponent(v);
        }
        if (cmd === "copy_image_data") decoded.transient = decoded.transient === "1";
        args = decoded;
      }
      (window.__SMOKE_CALLS__ = window.__SMOKE_CALLS__ || []).push(cmd);
      (window.__SMOKE_ARGS__ = window.__SMOKE_ARGS__ || []).push([cmd, args]);
      const fn = RESULTS[cmd];
      // Runs the handler (mutating the shared fixtures) in real call order right
      // away, same as the backend would under its own mutex -- only handing the
      // OUTCOME back to the caller is what a probe can reorder or delay below, so
      // a "response B arrives before response A" race can be built on purpose.
      let outcome;
      try {
        outcome = { ok: true, value: fn ? fn(args) : null };
      } catch (e) {
        outcome = { ok: false, error: e };
      }
      if (cmd === "batch_prompts" && Array.isArray(window.__BATCH_PROMPTS_GATE__)) {
        await new Promise((resolve) => window.__BATCH_PROMPTS_GATE__.push(resolve));
      }
      // A probe can slow one command down (window.__STUB_DELAY_MS__ = { cmd: ms }) to
      // open a race window; the handler above already ran, only the answer waits.
      const delay = window.__STUB_DELAY_MS__ && window.__STUB_DELAY_MS__[cmd];
      if (delay > 0) await new Promise((resolve) => setTimeout(resolve, delay));
      // The order the answers reached the caller (a probe compares it with the call order).
      (window.__SMOKE_RESOLVED__ = window.__SMOKE_RESOLVED__ || []).push(cmd);
      if (!outcome.ok) throw outcome.error;
      return outcome.value;
    },
    // Real Tauri turns a filesystem path into a loadable "asset://..." URL --
    // the stub just needs SOMETHING stable so a <video>/<img> src assignment
    // does not throw when a probe exercises a real-file preview path.
    // The badge picture of the image-overlay fixture decodes (a real 1x1 image); every other path
    // stays an asset URL the headless page cannot load, which is what a broken file looks like.
    convertFileSrc: (path) => (String(path).startsWith("POSTER:") ? mmPosterSvg(String(path).slice(7))
      : String(path).endsWith("ps-smoke-badge.png") ? STUB_IMAGE : `asset://localhost/${encodeURIComponent(path)}`),
  },
  event: {
    listen: async (event, fn) => {
      (LISTENERS[event] = LISTENERS[event] || []).push(fn);
      return () => {};
    },
    // Every emitted event is kept so a probe can see what a window handed to another.
    emit: async (event, payload) => {
      (window.__SMOKE_EMITS__ = window.__SMOKE_EMITS__ || []).push([event, payload]);
    },
  },
  // 179: real Tauri v2 exports this alongside startResizeDragging() -- the
  // screenshot editor's resize grip reads window.__TAURI__.window.ResizeDirection.
  window: { getCurrentWindow: () => noopWindow, ResizeDirection: {
    North: "North", NorthEast: "NorthEast", East: "East", SouthEast: "SouthEast",
    South: "South", SouthWest: "SouthWest", West: "West", NorthWest: "NorthWest",
  } },
  webviewWindow: { getCurrentWebviewWindow: () => noopWindow },
};
window.__TAURI__.invoke = window.__TAURI__.core.invoke;

// The app loads the capture UI on first use. Probes fire capture results right after
// boot with short fixed waits, so the main window preloads it here once the capture
// switch reads on; a probe that checks the lazy load itself sets __KEEP_CAPTURE_LAZY__.
window.__CAPTURE_READY__ = (async () => {
  await new Promise((resolve) => document.addEventListener("DOMContentLoaded", resolve, { once: true }));
  if (window.__KEEP_CAPTURE_LAZY__ || !document.getElementById("snip-btn")) return;
  const loader = await import("./captureUi.js");
  for (let i = 0; i < 100 && !loader.captureUi; i++) {
    await loader.ensureCaptureUi();
    if (!loader.captureUi) await new Promise((resolve) => setTimeout(resolve, 50));
  }
})().catch((e) => (window.__SMOKE_ERRORS__ = window.__SMOKE_ERRORS__ || []).push("capture preload: " + e));

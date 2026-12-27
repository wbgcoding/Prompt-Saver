// Small UI fixes, each section runs the real extracted source of the function in a vm.
// UI_CHECK_DIR points the test at another copy of ui/ (to prove it fails on older code).
// Run:  node tests/ui/chain_editor_search_fixes_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { pathToFileURL } = require("url");

const uiDir = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const read = (name) => fs.readFileSync(path.join(uiDir, name), "utf8").replace(/\r\n/g, "\n");
// The editor is split into several modules; its checks read the parts as one text, in source order.
const readEditor = () => ["editorKernel.js", "editorFields.js", "editorDraft.js", "editorSession.js", "editorVault.js", "editorMd.js", "editorHistory.js", "editorFile.js", "editorRotate.js", "editorBind.js", "editor.js"]
  .map((n) => read(n)).join("\n");
// The library is split into several modules; its checks read the parts as one text, in source order.
const readLibrary = () => ["libraryKernel.js", "libraryThumbs.js", "libraryFilters.js", "librarySearch.js", "libraryList.js", "libraryBatch.js", "libraryCopy.js", "libraryBind.js"]
  .map((n) => read(n)).join("\n").replace(/^import .*$/gm, "");
function extractBlock(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find (text changed?): ${marker}`);
  const braceStart = src.indexOf("{", src.indexOf(")", start));
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces after: ${marker}`);
}
const problems = [];
const check = (ok, what) => { if (!ok) problems.push(what); };
const pending = [];
const later = (fn) => { pending.push(fn().catch((e) => problems.push(String(e.message || e)))); };
const section = (fn) => { try { fn(); } catch (e) { problems.push(String(e.message || e)); } };
const run = (code, sandbox) => { vm.createContext(sandbox); vm.runInContext(code, sandbox); return sandbox; };
const tick = () => new Promise((r) => setImmediate(r));
const deferred = () => { let resolve, reject; const promise = new Promise((a, b) => { resolve = a; reject = b; }); return { promise, resolve, reject }; };

// chain.js pushChainClipboard: only the newest push counts.
later(async () => {
  const src = read("chain.js");
  const from = src.includes("let chainPushSeq") ? src.indexOf("let chainPushSeq") : src.indexOf("export async function pushChainClipboard");
  const code = src.slice(from, src.indexOf("// Reflect one tile"));
  const viaCopy = (cmd, args) => {
    if (cmd !== "copy_text") { commits.push(args.id); return Promise.resolve(); }
    const d = deferred(); calls.push({ key: "-", cmd, args, d }); return d.promise;
  };
  const calls = [];
  const commits = [];
  const toasts = [];
  const usage = [];
  const sel = [];
  const sandbox = run(code.replace(/export /g, "") + "\n;globalThis.push = pushChainClipboard;", {
    chainSel: sel,
    chainText: () => sel.join("+"),
    chainTexts: new Map(),
    chainSecret: new Set(),
    prompts: [],
    CHAIN_SEPARATORS: { blank: "\n\n" },
    chainSeparator: () => " ",
    serialInvoke: (key, cmd, args) => { const d = deferred(); calls.push({ key, cmd, args, d }); return d.promise; },
    invoke: viaCopy,
    errToast: (e) => toasts.push(String(e)),
    recordToolUsage: (k) => usage.push(k),
  });
  // a picked, then b picked while a's write is slow: the old result commits nothing,
  // the newest one commits both picks.
  sel.push("a"); sandbox.push("a");
  sel.push("b"); sandbox.push("b");
  check(calls.length === 2 && calls[0].key === calls[1].key, "chain writes share one ordered key");
  calls[1].d.resolve(true);
  await tick();
  check(commits.join() === "a,b", `newest push commits the picks it carries, got ${commits}`);
  calls[0].d.resolve(true);
  await tick();
  check(commits.length === 2 && usage.length === 1, "a stale result commits and records nothing");
  // a stale failure shows no toast, a current one does
  sel.push("c"); sandbox.push("c");
  sel.push("d"); sandbox.push("d");
  calls[2].d.reject(new Error("old"));
  calls[3].d.reject(new Error("new"));
  await tick();
  check(toasts.length === 1 && toasts[0].includes("new"), `only the current failure toasts, got ${toasts}`);
  // an empty chain cancels the in-flight push and drops its pending picks
  sel.length = 0; sel.push("e"); sandbox.push("e");
  sel.length = 0; sandbox.push();
  calls[4].d.resolve(true);
  await tick();
  check(commits.length === 2, `an empty push cancels an in-flight one, got ${commits}`);
  // a pick removed from the chain before the write lands is not committed
  sel.length = 0; sel.push("f", "g");
  sandbox.push("f"); sandbox.push("g");
  sel.splice(0, 1);
  calls[6].d.resolve(true);
  await tick();
  check(commits.slice(2).join() === "g", `a removed pick burns nothing, got ${commits.slice(2)}`);
});

// editor.js openFileCreate: a slower preview never opens over a newer file.
later(async () => {
  const src = readEditor();
  const from = src.includes("let fileCreateSeq") ? src.indexOf("let fileCreateSeq") : src.indexOf("export async function openFileCreate");
  const code = src.slice(from, src.indexOf("// Left click: open the file dialog directly."));
  const opened = [];
  const previews = {};
  const sandbox = run(code.replace(/export /g, "") + "\n;globalThis.open = openFileCreate;", {
    modalSession: 0,
    mediaKind: () => "",
    PDF_EXT: /\.pdf$/i,
    t: (k) => k,
    loadFilePreview: (p) => { previews[p] = deferred(); return previews[p].promise; },
    openModal: (o) => { opened.push(o.filePath); sandbox.modalSession++; },
  });
  const slow = sandbox.open("slow.png");
  const fast = sandbox.open("fast.png");
  previews["fast.png"].resolve("img-fast");
  await fast;
  previews["slow.png"].resolve("img-slow");
  await slow;
  check(opened.join() === "fast.png", `only the latest file opens the dialog, got ${opened}`);
  // a dialog opened while the preview loads is left alone
  opened.length = 0;
  const late = sandbox.open("late.png");
  sandbox.modalSession++;
  previews["late.png"].resolve("x");
  await late;
  check(opened.length === 0, "a preview does not open over a dialog opened meanwhile");
});

// theme.js previewThemeDraft: native controls follow the draft's base, like applyTheme.
section(() => {
  const src = read("theme.js");
  const attrs = {};
  const style = {};
  const sandbox = run(extractBlock(src, "export function previewThemeDraft(").replace("export ", "") + "\n;globalThis.preview = previewThemeDraft;", {
    themeDraft: { base: "dark", vars: {} },
    document: { documentElement: { setAttribute: (k, v) => { attrs[k] = v; }, style } },
    themeColorScheme: (theme) => (theme === "dark" ? "dark" : "light"),
    applyThemeVars: () => {},
    broadcastThemeSoon: () => {},
  });
  sandbox.preview();
  check(attrs["data-theme"] === "dark" && style.colorScheme === "dark", `a dark draft sets color-scheme dark, got ${style.colorScheme}`);
  sandbox.themeDraft = { base: "light", vars: {} };
  sandbox.preview();
  check(style.colorScheme === "light", `switching the draft back follows, got ${style.colorScheme}`);
});

// video.js snapRect: every number of a snapped rect is even, also at the edge of an odd source.
section(() => {
  const src = require("../ui_sources.js").videoWindowSource().replace(/\r\n/g, "\n");
  const sandbox = run(
    "const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));\nconst even = (v) => Math.max(0, Math.round(v / 2) * 2);\n"
    + extractBlock(src, "function snapRect(") + "\n;globalThis.snap = snapRect;",
    { VE: { w: 641, h: 481 } },
  );
  for (const rect of [{ x: 640, y: 480, w: 100, h: 100 }, { x: 999, y: 999, w: 2, h: 2 }, { x: 541, y: 381, w: 100, h: 100 }, { x: -5, y: -5, w: 641, h: 481 }]) {
    const r = sandbox.snap(rect);
    check([r.x, r.y, r.w, r.h].every((n) => n % 2 === 0), `snapRect(${JSON.stringify(rect)}) gave an odd number: ${JSON.stringify(r)}`);
    check(r.x + r.w <= 641 && r.y + r.h <= 481, `snapRect(${JSON.stringify(rect)}) leaves the frame: ${JSON.stringify(r)}`);
  }
});

// globalSearch.js gsPromptHits: the index answers for ordinary prompts (already without file-path
// hits); a secret prompt is scored here and a file-path-only one stays out of the prompt group.
section(() => {
  const src = read("globalSearch.js");
  const score = (p) => {
    const q = sandbox.libQuery;
    const fields = [["name", 3, p.name], ["text", 1, p.text], ["file", 1, p.file_path]];
    let best = 0, field = "";
    for (const [kind, w, val] of fields) if ((val || "").toLowerCase().includes(q) && w * 100 > best) { best = w * 100; field = kind; }
    return best ? { score: best, field } : { score: 0 };
  };
  const list = [
    { id: 2, name: "Beta", text: "report text", file_path: "" },
    { id: 3, name: "Gamma", text: "see report", file_path: "C:/docs/report.pdf" },
    { id: 4, name: "Delta report", text: "", file_path: "C:/docs/report.pdf" },
    { id: 5, name: "Hidden", text: "x", file_path: "C:/docs/report.pdf", secret: true },
    { id: 6, name: "Vault", text: "a report", file_path: "", secret: true },
    { id: 7, name: "Pic", text: "", file_path: "" },
  ];
  const hits = [{ id: 4, score: 300 }, { id: 2, score: 100 }, { id: 3, score: 100 }];
  const req = { q: "report", hits, map: new Map(hits.map((h) => [h.id, h])), byId: new Map(list.map((p) => [p.id, p])), secret: list.filter((p) => p.secret) };
  const sandbox = run(extractBlock(src, "function gsPromptHit(") + "\n" + extractBlock(src, "function gsSecretScore(") + "\n" + extractBlock(src, "export function gsPromptHits(").replace("export ", "") + "\n;globalThis.hits = gsPromptHits;", {
    libQuery: "",
    assignLibQuery: (v) => { sandbox.libQuery = v; },
    gsImageHits: { query: "report", ids: new Set([7, 2]) },
    optFlag: () => true,
    computeLibSearchScore: (p) => score(p),
    gsReadyRequest: (q) => (q === req.q ? req : null),
    varPreview: (s) => s,
    gsCopyPrompt: () => {},
  });
  const labels = sandbox.hits("report").map((h) => h.label).join();
  check(labels === "Delta report,Beta,Gamma,Vault,Pic", `index order first, then secret and picture hits, file-only secret out, got ${labels}`);
  check(sandbox.hits("other").length === 0, "no ready answer for the query lists nothing");
  check(sandbox.libQuery === "", "the library query is restored after scoring a secret prompt");
});

// globalSearch.js gsPromptHits: the body preview is built for the rows that are drawn, not for
// every match.
section(() => {
  const src = read("globalSearch.js");
  let previews = 0;
  const store = Array.from({ length: 2000 }, (_, i) => ({ id: "g" + i, name: "Note " + i, text: "body " + i, file_path: "" }));
  const hits = store.map((p) => ({ id: p.id, score: 1 }));
  const req = { q: "no", hits, map: new Map(hits.map((h) => [h.id, h])), byId: new Map(store.map((p) => [p.id, p])), secret: [] };
  const sandbox = run(extractBlock(src, "function gsPromptHit(") + "\n" + extractBlock(src, "export function gsPromptHits(").replace("export ", "") + "\n;globalThis.hits = gsPromptHits;", {
    gsImageHits: { query: "", ids: new Set() },
    optFlag: () => false,
    gsReadyRequest: () => req,
    varPreview: (s) => { previews++; return s; },
    gsCopyPrompt: () => {},
  });
  const out = sandbox.hits("no");
  check(out.length === 2000, `every match is listed, got ${out.length}`);
  out.slice(0, 8).forEach((h) => h.sub);
  check(previews === 8, `only the shown rows build a preview, got ${previews}`);
  check(out[3].sub === "body 3" && out[3].id === "g3", "a drawn row still carries its preview and identity");
});

// globalSearch.js gsHelpHits: the article tip is searchable, like the help dialog's own search.
section(() => {
  const src = read("globalSearch.js");
  const sandbox = run(extractBlock(src, "export function gsHelpHits(").replace("export ", "") + "\n;globalThis.hits = gsHelpHits;", {
    helpNorm: (s) => String(s).toLowerCase(),
    helpCategories: () => [{ title: "Copying", whatItIs: "a", howTo: ["b"], whatHappens: "c", settings: ["d"], tip: "Hold shift for the hidden trick", section: "s" }],
    helpSectionLabel: (s) => s,
    gsOpenHelp: () => {},
  });
  check(sandbox.hits("hidden trick").length === 1, "a word only in the tip finds the help article");
  check(sandbox.hits("nothing here").length === 0, "an unrelated word finds nothing");
});

// journal.js journalMatches: the history search reads the same fields as the library search.
section(() => {
  const src = read("journal.js");
  const flags = { tags: true, notes: true };
  const sandbox = run(extractBlock(src, "export function journalMatches(").replace("export ", "") + "\n;globalThis.match = journalMatches;", {
    typeAllowed: () => true,
    journalTypes: new Set(),
    journalQuery: "",
    tagsOn: () => flags.tags,
    notesOn: () => flags.notes,
  });
  const p = { name: "Mail", text: "body", file_path: "", variants: ["second entry zebra"], tags: ["Work Stuff"], notes: "remember oranges" };
  const hit = (q) => { sandbox.journalQuery = q; return sandbox.match(p); };
  check(hit("zebra"), "a rotation entry is found");
  check(hit("work stuff"), "a tag is found while tags are on");
  check(hit("oranges"), "a note is found while notes are on");
  check(hit("body") && hit("mail"), "name and body still match");
  check(!hit("absent"), "an unrelated word matches nothing");
  flags.tags = false; flags.notes = false;
  check(!hit("work stuff") && !hit("oranges"), "tags and notes stay out of the search while their features are off");
  check(hit("zebra"), "a rotation entry is found with the features off");
});

// library.js computeLibSearchScore: a caller can hand in its own recognized-text hits, and the
// library's own set stays untouched.
const scoreSandbox = (extra = {}) => {
  const src = readLibrary();
  const code = src.slice(src.indexOf("function foldSearchText("), src.indexOf("// Fills `el` with")).replace(/export /g, "");
  return run(code + "\n;globalThis.score = computeLibSearchScore;", {
    libQuery: "sunset",
    imageHitQuery: "",
    imageHitIds: new Set(),
    parseSearchQuery: (raw) => ({ rest: raw, conditions: [] }),
    tagsOn: () => false,
    notesOn: () => false,
    tagKey: (s) => String(s).toLowerCase(),
    extractVars: () => [],
    parseVar: (s) => ({ name: s }),
    flag: () => true,
    fuzzyTokens: (s) => s.split(/[^\p{L}\p{N}]+/u).filter(Boolean),
    fuzzyMaxTyposFor: () => 0,
    fuzzyWordHit: (a, b) => a === b,
    optFlag: () => true,
    ...extra,
  });
};
section(() => {
  const sandbox = scoreSandbox();
  const p = { id: "p1", name: "Beach", text: "waves", file_path: "", variants: [] };
  check(sandbox.score(p).score === 0, "no hit set, no image match");
  const own = { query: "sunset", ids: new Set(["p1"]) };
  const r = sandbox.score(p, own);
  check(r.score > 0 && r.fromImage === true, `a handed-in hit set matches, got ${JSON.stringify(r)}`);
  check(sandbox.score(p, { query: "other", ids: new Set(["p1"]) }).score === 0, "a hit set for another query is ignored");
  check(sandbox.imageHitIds.size === 0 && sandbox.imageHitQuery === "", "the library's own hit state is untouched");
});

// library.js computeLibSearchScore: the query is parsed once per query text, not once per
// prompt, and a prompt's lowercased fields follow an edit instead of going stale.
later(async () => {
  let parses = 0, tokenized = 0;
  const { parseSearchQuery } = await import(pathToFileURL(path.join(uiDir, "search.js")).href);
  const sandbox = scoreSandbox({
    libQuery: "zebra -cat",
    parseSearchQuery: (raw) => { parses++; return parseSearchQuery(raw); },
    fuzzyTokens: (s) => { tokenized++; return s.split(/[^\p{L}\p{N}]+/u).filter(Boolean); },
  });
  const list = Array.from({ length: 50 }, (_, i) => ({ id: "x" + i, name: "Item " + i, text: i % 2 ? "a ZEBRA here" : "plain", file_path: "", variants: [] }));
  const hits = () => list.filter((p) => sandbox.score(p).score > 0).length;
  check(hits() === 25, "the matching half is found");
  hits();
  check(parses === 1, `the query is parsed once for ${list.length * 2} scorings, got ${parses}`);
  sandbox.libQuery = "horse";
  check(hits() === 0 && parses === 2, `a new query text is parsed again, got ${parses}`);
  sandbox.libQuery = "zebra";
  const edited = list[1];
  check(sandbox.score(edited).score > 0, "before the edit the prompt matches");
  edited.text = "now a lion";
  check(sandbox.score(edited).score === 0, "an edited prompt is scored on its new text");
  edited.variants = ["second zebra entry"];
  const r = sandbox.score(edited);
  check(r.score > 0 && r.entryIndex === 1, `an added rotation entry is found, got ${JSON.stringify(r)}`);
  sandbox.libQuery = "zbra";
  const before = tokenized;
  sandbox.score(list[3]); sandbox.score(list[3]);
  const once = tokenized - before;
  sandbox.score(list[3]);
  check(tokenized - before === once, "a prompt's words are split once per field, not on every scoring");
});

// library.js maybeBackfillMediaMeta: unmeasured media is measured a few at a time, and a batch
// repaints once instead of once per answer.
later(async () => {
  const src = readLibrary();
  const code = src.slice(src.indexOf("export const mediaMetaBackfilled"), src.indexOf("// ---- Additive type filters")).replace(/export /g, "");
  let inFlight = 0, peak = 0, calls = 0, timers = 0, repaints = 0;
  const store = Array.from({ length: 10 }, (_, i) => ({ id: "m" + i, file_path: "C:/v" + i + ".mp4" }));
  const sandbox = run(code + "\n;globalThis.fill = maybeBackfillMediaMeta;", {
    flag: () => true,
    prompts: store,
    libraryEl: { classList: { contains: () => false } },
    invoke: async (cmd, args) => {
      calls++; inFlight++; peak = Math.max(peak, inFlight);
      await tick(); await tick();
      inFlight--;
      return { media_duration_ms: 1000 };
    },
    setTimeout: (fn) => { timers++; fn(); return timers; },
    clearTimeout: () => {},
  });
  const rerender = () => { repaints++; };
  for (const p of store.slice()) sandbox.fill(p, rerender);
  for (let i = 0; i < 40; i++) await tick();
  check(calls === 10, `every unmeasured row is measured, got ${calls} calls`);
  check(peak <= 3, `at most 3 measurements run at once, peak was ${peak}`);
  check(store.every((p) => p.media_duration_ms === 1000), "every answer lands on its prompt");
  check(timers <= 4 && repaints === timers, `one repaint per batch, got ${timers} repaints for 10 answers`);
});

// library.js toastCopied: the count is what was copied (a rotation entry, filled variables),
// the stored text only when the caller passes nothing.
section(() => {
  const src = readLibrary();
  const shown = [];
  const sandbox = run(extractBlock(src, "export function toastCopied(").replace("export ", "") + "\n;globalThis.say = toastCopied;", {
    toast: (m) => shown.push(m),
    t: (k) => (k === "copiedChars" ? "{n} chars" : "copied"),
    LANG: "en",
  });
  const p = { text: "template {?who} with a long body" };
  sandbox.say(p, "Dear Ana");
  sandbox.say(p);
  sandbox.say({ text: "" }, "");
  check(shown.join("|") === "8 chars|32 chars|copied", `the toast counts the copied text, got ${shown.join("|")}`);
});

// globalSearch.js gsRefreshImageHits: one lookup per query, stale answers dropped.
later(async () => {
  const src = read("globalSearch.js");
  const from = src.indexOf("let gsImageHits");
  const code = src.slice(from, src.indexOf("// Reuses the library's scoring"));
  const calls = [];
  const renders = [];
  const sandbox = run(code.replace(/export /g, "") + "\n;globalThis.refresh = gsRefreshImageHits; globalThis.hits = () => gsImageHits;", {
    gsQuery: "",
    gsOpen: true, gsAsksPrompts: () => true,
    optFlag: () => true,
    gsRender: () => renders.push(1),
    invoke: (cmd, args) => { const d = deferred(); calls.push({ cmd, args, d }); return d.promise; },
  });
  sandbox.gsQuery = "sun";
  const a = sandbox.refresh();
  sandbox.refresh(); // a second render for the same query asks nothing more
  check(calls.length === 1 && calls[0].cmd === "search_image_text" && calls[0].args.query === "sun", `one lookup for the query, got ${calls.length}`);
  sandbox.gsQuery = "sunset";
  const b = sandbox.refresh();
  calls[1].d.resolve(["p2"]);
  await b;
  calls[0].d.resolve(["p1"]); // the slower, older answer
  await a;
  check(sandbox.hits().query === "sunset" && [...sandbox.hits().ids].join() === "p2", `the stale answer is dropped, got ${JSON.stringify([sandbox.hits().query, [...sandbox.hits().ids]])}`);
  check(renders.length === 1, "only the current answer renders");
  // closed overlay or a too-short query asks nothing
  sandbox.gsOpen = false;
  sandbox.gsQuery = "x";
  await sandbox.refresh();
  check(calls.length === 2, "a one-letter query asks nothing");
  // the flag off asks nothing
  sandbox.optFlag = () => false;
  sandbox.gsQuery = "another";
  await sandbox.refresh();
  check(calls.length === 2, "with picture text search off nothing is asked");
});

// globalSearch.js prompt request: one lookup per query, cached for a re-render, and an older
// answer that lands after a newer query is never rendered.
later(async () => {
  const src = read("globalSearch.js");
  const from = src.indexOf("const GS_HIT_PAGE");
  const code = src.slice(from, src.indexOf("// Reuses the library's scoring"));
  const calls = [];
  const renders = [];
  const sandbox = run(code + "\n;globalThis.request = gsPromptRequest; globalThis.current = () => gsPromptReq; globalThis.more = gsLoadMoreHits;", {
    gsQuery: "",
    gsHistoryLog: [{ id: "b" }, { id: "b" }, { id: "a" }],
    gsOpen: true, gsAsksPrompts: () => true,
    prompts: [{ id: "a" }, { id: "b" }],
    flag: () => true,
    tagsOn: () => true,
    notesOn: () => true,
    gsRender: (keep) => renders.push(keep),
    invoke: (cmd, args) => { const d = deferred(); calls.push({ cmd, args, d }); return d.promise; },
  });
  sandbox.gsQuery = "ab";
  const older = sandbox.request("ab");
  check(sandbox.request("ab") === older && calls.length === 1, "the same query is asked once");
  check(calls[0].cmd === "search_prompts" && calls[0].args.query === "ab" && calls[0].args.skipFile === true, "the group asks the index without file-path hits");
  check(calls[0].args.limit === 200 && calls[0].args.want.join() === "b,a", "the group asks for a page and names the history ids once");
  sandbox.gsQuery = "abc";
  const newer = sandbox.request("abc");
  newer.keep = "k";
  calls[1].d.resolve([{ id: "a", score: 100 }]);
  await newer.promise;
  calls[0].d.resolve([{ id: "b", score: 100 }]); // the slower, older answer arrives last
  await older.promise;
  check(renders.length === 1 && renders[0] === "k", `only the newer answer renders, got ${renders.length}`);
  check(sandbox.current() === newer && newer.done && !older.done, "the older answer is dropped");
  check(sandbox.request("abc") === newer && calls.length === 2, "a re-render for the answered query does not ask again");

  // A paged answer: the count is kept, the next page appends, the last one closes the answer.
  sandbox.gsQuery = "pg";
  const paged = sandbox.request("pg");
  calls[2].d.resolve({ hits: [{ id: "a", score: 300 }, { id: "b", score: 200 }], total: 5, wanted: [{ id: "z", score: 10 }] });
  await paged.promise;
  check(paged.loaded === 2 && paged.total === 5 && paged.floor === 200, `the page sets count and floor, got ${paged.loaded}/${paged.total}/${paged.floor}`);
  check(paged.map.has("z") && paged.hits.length === 2, "a history hit is kept in the map but not in the ranked list");
  const next = sandbox.more(paged);
  await Promise.resolve();
  check(calls[3].args.offset === 2 && calls[3].args.limit === 200 && calls[3].args.query === "pg", "the next page continues after the loaded hits");
  calls[3].d.resolve({ hits: [{ id: "c", score: 150 }, { id: "d", score: 100 }, { id: "e", score: 90 }], total: 5, wanted: [] });
  check(await next === true && paged.hits.length === 5 && paged.floor === null, "the last page completes the answer");
  check(await sandbox.more(paged) === false && calls.length === 4, "a complete answer asks nothing more");
});

// globalSearch.js gsRender: the "show more" row of a partial prompt answer, with its group already
// expanded, asks the index for the page after the loaded hits and draws the new rows.
later(async () => {
  const src = read("globalSearch.js");
  const from = src.indexOf("const GS_HIT_PAGE");
  const code = src.slice(from, src.indexOf("// Reuses the library's scoring"))
    + "\n" + extractBlock(src, "function gsReadyRequest(")
    + "\n" + src.slice(src.indexOf("const gsHitId"), src.indexOf("const gsHitId") + 80).split("\n")[0]
    + "\n" + extractBlock(src, "export function gsRender(").replace(/^export /, "");
  const calls = [];
  const shown = [];
  const box = { appendChild: (el) => shown.push(el), set innerHTML(v) { shown.length = 0; } };
  const row = (label) => ({ label, more: false, classList: { add: () => { row.last.more = true; } } });
  const sandbox = run(`let gsFlatRows = [], gsActive = -1, gsExpanded = new Set();
const GS_GROUPS = [{ key: "prompts", headerKey: "g", hits: () => (gsPromptReq ? gsPromptReq.hits.map((h) => ({ id: h.id, label: h.id })) : []), unloaded: gsUnloadedPrompts }];
${code}
globalThis.expandedNow = () => gsExpanded; globalThis.expand = () => gsExpanded.add("prompts");`, {
    gsQuery: "ab", gsHistoryLog: [], gsOpen: true, gsScope: "all", gsAsksPrompts: () => true, prompts: [{ id: "a" }],
    flag: () => true, tagsOn: () => true, notesOn: () => true,
    val: () => 50, t: (k) => k, recentList: () => [], pinnedList: () => [],
    gsRefreshImageHits() {}, gsSetActive() {},
    $: (id) => (id === "gs-results" ? box : { textContent: "", classList: { add() {}, remove() {}, toggle() {} } }),
    gsGroupHead: () => ({ head: true }),
    gsRow: (label, sub, color, runRow) => { const r = row(label); row.last = r; r.run = runRow; return r; },
    gsActivate() {},
    invoke: (cmd, args) => { const d = deferred(); calls.push({ cmd, args, d }); return d.promise; },
  });
  sandbox.expand();
  sandbox.gsRender();
  calls[0].d.resolve({ hits: [{ id: "h1", score: 300 }, { id: "h2", score: 200 }], total: 5, wanted: [] });
  await tick(); await tick();
  const labels = () => shown.filter((r) => !r.head).map((r) => r.label);
  check(labels().join() === "h1,h2,globalSearchMore", `the partial answer draws its hits and the more row, got ${labels()}`);
  const more = shown.find((r) => r.more);
  check(!!more, "the more row is drawn for the prompts the index still holds");
  const clicked = more.run();
  await tick();
  check(calls.length === 2 && calls[1].cmd === "search_prompts" && calls[1].args.offset === 2 && calls[1].args.limit === 200 && calls[1].args.query === "ab",
    `the more row asks for the page after the loaded hits, got ${JSON.stringify(calls[1] && calls[1].args)}`);
  calls[1].d.resolve({ hits: [{ id: "h3", score: 150 }, { id: "h4", score: 100 }, { id: "h5", score: 90 }], total: 5, wanted: [] });
  await clicked;
  check(labels().join() === "h1,h2,h3,h4,h5" && !shown.some((r) => r.more), `the next rows render and the more row is gone, got ${labels()}`);
});

// globalSearch.js Ctrl+K: a layer that lies above the search keeps the keys, else it opens unseen.
section(() => {
  const src = read("globalSearch.js");
  const at = src.lastIndexOf('document.addEventListener("keydown"');
  const press = (open) => {
    let toggled = 0;
    let handler = null;
    const el = (id) => ({ classList: { contains: () => id !== open } });
    const sandbox = vm.createContext({
      document: { addEventListener: (_, fn) => { handler = fn; } }, $: el, modal: { root: el("modal") }, toggleGlobalSearch: () => { toggled++; },
    });
    vm.runInContext(`${src.slice(at, src.indexOf("\n  });", at) + 6)}`, sandbox);
    handler({ ctrlKey: true, key: "k", preventDefault() {} });
    return toggled;
  };
  check(press("") === 1, "Ctrl+K opens the search");
  for (const layer of ["modal", "snip-edit", "shortcuts-modal"]) check(press(layer) === 0, `Ctrl+K stays quiet while ${layer} is open`);
});

// A section that awaits an answer nobody gives never reaches the verdict: the run then fails instead of passing silently.
process.exitCode = 1;
Promise.all(pending).then(() => {
  if (problems.length) { console.error("chain_editor_search_fixes_check FAILED:\n- " + problems.join("\n- ")); process.exit(1); }
  console.log("chain_editor_search_fixes_check: ok");
  process.exitCode = 0;
});

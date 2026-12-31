// Small decisions of the UI modules that need no page, each read out of the real source and run
// alone: the graphics memory bar, the word diff of the version history, the help keys, the kind of
// a prompt, the preview's jump over cuts, the soft frame's halo, the fields a save sends, the
// stepper range and unit of the backup rows, and what the global search finds in settings and history.
// Run:  node tests/pure_helpers_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const problems = [];
let count = 0;
const check = (label, actual, expected) => {
  count++;
  const a = JSON.stringify(actual), e = JSON.stringify(expected);
  if (a !== e) problems.push(`${label}: got ${a}, expected ${e}`);
};

// Runs the named top-level functions and constants of one module with the given names around them.
function load(file, names, around = {}) {
  const src = fs.readFileSync(path.join(__dirname, "..", "ui", file), "utf8").replace(/\r\n/g, "\n");
  const parts = names.map((name) => {
    const found = src.match(new RegExp(`^(?:export )?(?:function ${name}\\([\\s\\S]*?^\\}|const ${name} = .*;)$`, "m"));
    if (!found) throw new Error(`${file}: ${name} not found`);
    return found[0].replace(/^export /, "");
  });
  const ctx = vm.createContext({ ...around });
  vm.runInContext(`${parts.join("\n")}\nthis.api = { ${names.join(", ")} };`, ctx);
  return ctx.api;
}

// ---- graphics memory bar
{
  const { vramLayout } = load("whisperModels.js", ["vramLayout"], { APP_NAME: "App" });
  const model = { id: "m", name: "Große", need: 300 };
  const snap = (over) => ({ total_bytes: 1000, used_bytes: 400, other_bytes: 50, top: [], ...over });

  const idle = vramLayout(snap(), model, true);
  check("a model that would load adds to the used memory", [idle.modelBytes, idle.free, idle.fits], [300, 300, true]);
  const tight = vramLayout(snap({ used_bytes: 800 }), model, true);
  check("a model larger than the free memory is cut and does not fit", [tight.modelBytes, tight.free, tight.fits], [200, 0, false]);
  const cpu = vramLayout(snap({ used_bytes: 800 }), model, false);
  check("without the graphics card the model takes nothing", [cpu.modelBytes, cpu.free, cpu.fits], [0, 200, true]);

  const top = [{ name: "App", bytes: 350 }, { name: "Spiel", bytes: 20 }];
  const on = vramLayout(snap({ loaded_model: "m", top }), model, true);
  check("a loaded model is not counted twice", [on.modelBytes, on.free, on.shown], [300, 600, [{ name: "App", bytes: 50 }, { name: "Spiel", bytes: 20 }]]);
  check("the snapshot stays untouched", top[0].bytes, 350);

  const many = vramLayout(snap({ top: [["a", 1], ["b", 5], ["", 7], ["c", 3], ["d", 4], ["e", 0]].map(([name, bytes]) => ({ name, bytes })) }), null, true);
  check("three largest programs by name, the rest summed", [many.shown.map((e) => e.name), many.rest], [["b", "d", "c"], 58]);
  const blind = vramLayout({ total_bytes: 1000, loaded_model: "m" }, model, true);
  check("unknown use falls back to the loaded model", [blind.known, blind.modelBytes, blind.free], [false, 300, 700]);
  check("more used than there is stays within the card", vramLayout(snap({ used_bytes: 5000 }), null, true).free, 0);
  check("an empty snapshot is all zero", vramLayout({}, null, true).free, 0);
}

// ---- word diff
{
  const { diffWords, DIFF_WORD_CAP } = load("editorHistory.js", ["DIFF_WORD_CAP", "diffWords"]);
  const diff = (a, b) => diffWords(a, b).map((d) => ({ same: "=", del: "-", add: "+" })[d.type] + d.text);
  check("equal texts", diff("grüne Tür", "grüne Tür"), ["=grüne", "= ", "=Tür"]);
  check("one word replaced", diff("a grüne Tür", "a blaue Tür"), ["=a", "= ", "-grüne", "+blaue", "= ", "=Tür"]);
  check("words added at the end", diff("a", "a b"), ["=a", "+ ", "+b"]);
  check("from nothing and to nothing", [diff("", "neu"), diff("alt", null)], [["+neu"], ["-alt"]]);
  check("changed line breaks count", diff("a b", "a\nb"), ["=a", "- ", "+\n", "=b"]);
  check("too large to compare", diffWords("x ".repeat(DIFF_WORD_CAP), "y ".repeat(DIFF_WORD_CAP)), null);
  check("a long text against a short one is compared", diffWords("x ".repeat(DIFF_WORD_CAP), "y")?.at(-1), { type: "add", text: "y" });
}

// ---- keys in the video help
{
  const seen = [];
  const around = { helpSection: "nav", setHelpSection: (id, focus) => seen.push([id, focus]) };
  const press = (from, key, onTab = true) => {
    seen.length = 0;
    let prevented = false;
    load("videoCore.js", ["HELP_SECTIONS", "helpNavKey"], { ...around, helpSection: from }).helpNavKey({
      key, target: { closest: () => (onTab ? {} : null) }, preventDefault: () => { prevented = true; },
    });
    return [seen[0]?.[0] ?? null, prevented];
  };
  check("down goes on", press("nav", "ArrowDown"), ["cut", true]);
  check("up from the first wraps to the last", press("nav", "ArrowUp"), ["keys", true]);
  check("right from the last wraps to the first", press("keys", "ArrowRight"), ["nav", true]);
  check("Home and End", [press("ov", "Home")[0], press("ov", "End")[0]], ["nav", "keys"]);
  check("another key is left alone", press("ov", "a"), [null, false]);
  check("outside the section buttons nothing moves", press("ov", "End", false), [null, false]);
}

// ---- kind of a prompt
{
  const kind = (p) => (/\.mp4$/.test(p) ? "video" : /\.gif$/.test(p) ? "gif" : /\.png$/.test(p) ? "image" : "");
  const { promptType } = load("libraryThumbs.js", ["promptType"], { PDF_EXT: /\.pdf$/i, mediaKind: kind, hasImage: (p) => !!p.image });
  const cases = [
    [{ file_path: "Übersicht.PDF" }, "pdf"], [{ file_path: "a.mp4" }, "video"], [{ file_path: "a.gif" }, "image"],
    [{ icon_path: "a.png" }, "image"], [{ file_path: "a.zip", icon_path: "a.png" }, "file"],
    [{ copy_image: true, image: 1 }, "image"], [{ copy_image: true }, "text"], [{}, "text"],
  ];
  for (const [p, want] of cases) check(`prompt type of ${JSON.stringify(p)}`, promptType(p), want);
}

// ---- preview over cuts
{
  const kept = (list) => load("videoTimeline.js", ["nextKept"], { keptSegments: () => list }).nextKept;
  const next = kept([{ a: 100, b: 200 }, { a: 300, b: 400 }]);
  check("before, inside, in a cut, on an edge, past the end", [0, 150, 250, 200, 999].map(next), [100, 150, 300, 300, 400]);
  check("nothing kept", kept([])(50), 0);
}

// ---- soft frame at the edge
{
  const halo = (rect, crop) => load("videoGraph.js", ["haloInward"], { VE: { w: 1000, h: 500 }, opOf: () => crop && { rect: crop } })
    .haloInward({ rect, thickness: 10 });
  check("room on every side", halo({ x: 30, y: 30, w: 940, h: 440 }), false);
  check("one pixel short on each side", [
    { x: 29, y: 30, w: 900, h: 400 }, { x: 30, y: 29, w: 900, h: 400 }, { x: 30, y: 30, w: 941, h: 400 }, { x: 30, y: 30, w: 900, h: 441 },
  ].map((r) => halo(r)), [true, true, true, true]);
  check("the crop is the edge", halo({ x: 110, y: 100, w: 100, h: 100 }, { x: 100, y: 0, w: 500, h: 500 }), true);
}

// ---- fields a save sends
{
  const { changedFields } = load("editorSave.js", ["TOGETHER", "WITH_FILE", "changedFields"]);
  const base = { name: "Tür", text: "a", variants: [], hotkey: "", hotkeyPaste: false, filePath: "", pdfPage: 1, showImage: true, copyImage: false };
  check("nothing changed", changedFields(base, { ...base, variants: [] }), {});
  check("one field alone", changedFields(base, { ...base, name: "Tor" }), { name: "Tor" });
  check("text brings its variants", changedFields(base, { ...base, text: "b" }), { text: "b", variants: [] });
  check("the paste switch brings its hotkey", Object.keys(changedFields(base, { ...base, hotkeyPaste: true })).sort(), ["hotkey", "hotkeyPaste"]);
  check("a new file brings its page and picture switches", Object.keys(changedFields(base, { ...base, filePath: "x.pdf" })).sort(), ["copyImage", "filePath", "pdfPage", "showImage"]);
}

// ---- backup rows
{
  const { countRange } = load("backupRetention.js", ["countRange"]);
  check("range from min and max", countRange({ min: 1, max: 50, step: 1 }), { min: 1, max: 50, step: 1, bigStep: 10 });
  check("range from the stops, default step", countRange({ stops: [10, 100, 1000] }), { min: 10, max: 1000, step: 10, bigStep: 100 });
  const unit = (LANG, u) => load("backupRetention.js", ["unitWord"], { LANG, Intl }).unitWord(u);
  check("unit written out per language", [unit("en", "day"), unit("de", "day"), unit("fr", "week")], ["Days", "Tage", "Semaines"]);
}

// ---- global search: settings and copy history
{
  const ran = [];
  const closed = "closed";
  const { gsSettingsHits } = load("globalSearch.js", ["gsSettingsHits"], {
    SETTINGS_DIRECTORY: [{ label: "theme", area: "main" }, { label: "other", area: "main" }],
    SETTINGS_AREA_LABEL: { main: "mainArea" },
    EXPERT_TABS: [{ title: "tab", groups: [
      { flags: ["themeFlag", "themeHidden"], values: ["themeSize"], paths: ["themeLocked"] },
      { gate: closed, flags: ["themeNever"] },
    ] }],
    EXPERT_DEFS: { paths: { themeLocked: { gate: closed } } },
    EXPERT_LABEL_KEYS: { values: (k) => `v:${k}`, paths: (k) => `p:${k}` },
    groupFlags: (g) => (g.flags || []).map((key) => ({ key, gate: key === "themeHidden" ? closed : undefined })),
    gateOpen: (g) => g !== closed, flagLabelKey: (k) => `f:${k}`, t: (k) => `<${k}>`,
    settingsDirectoryHit: (e, q) => e.label.includes(q), settingHit: (key, _label, q) => key.includes(q),
    openSettingsDirectoryEntry: (e) => ran.push(e.label), jumpToExpertSetting: (key, kind) => ran.push([key, kind]),
  });
  const hits = gsSettingsHits("theme");
  check("settings of both pages, none behind a closed gate", hits.map((h) => [h.label, h.sub]),
    [["<theme>", "<mainArea>"], ["<f:themeFlag>", "<tab>"], ["<v:themeSize>", "<tab>"]]);
  hits.forEach((h) => h.run());
  check("each hit opens its own setting", ran, ["theme", ["themeFlag", "flags"], ["themeSize", "values"]]);
  check("no match, no hits", gsSettingsHits("zzz"), []);

  const prompts = [{ id: "a", s: 1 }, { id: "b", s: 5 }, { id: "c", s: 0 }];
  const history = (req) => load("globalSearch.js", ["gsHistoryHits"], {
    gsReadyRequest: () => req, gsHistoryLog: ["a", "gone", "b", "a", "c"].map((id) => ({ id })),
    gsScoreOf: (_r, p) => p.s, gsPromptHit: (p) => p.id,
  }).gsHistoryHits("x");
  check("copied prompts once each, best first, deleted and unmatched left out", history({ byId: new Map(prompts.map((p) => [p.id, p])) }), ["b", "a"]);
  check("no answer yet, no history hits", history(null), []);
}

if (problems.length) {
  console.log(problems.join("\n"));
  process.exit(1);
}
console.log(`pure helpers: ${count} checks clean`);

// In-app documentation. EN + DE only (deliberate scope decision):
// every other language falls back to English. Kept out of i18n.js on purpose: that
// file's parity check (tests/i18n_check.js) requires every key in all UI languages,
// which this content deliberately does not follow.
//
// docs/help.md is generated from this content by tools/gen_help_md.js: run it after
// a change. `{app}` in an article stands for the product name, as in the UI strings.
//
// `id` is an optional stable key, present on the handful of articles something
// outside this file needs to jump straight to (the first-run tour's help buttons,
// so far): unlike `title`, it never changes with a rewrite and stays the same in
// both languages. Add one only when a new caller needs an anchor.

import { HELP_EN } from "./helpContentEn.js";
import { HELP_DE } from "./helpContentDe.js";
import { APP_NAME } from "./brand.js";

// Puts the product name into every string of an article tree.
const named = (v) => {
  if (typeof v === "string") return v.replaceAll("{app}", APP_NAME);
  if (Array.isArray(v)) return v.map(named);
  if (v && typeof v === "object") return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, named(x)]));
  return v;
};

export const HELP_CONTENT = { en: named(HELP_EN), de: named(HELP_DE) };

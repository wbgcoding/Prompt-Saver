// In-app documentation. EN + DE only (deliberate scope decision):
// every other language falls back to English. Kept out of i18n.js on purpose: that
// file's parity check (tests/i18n_check.js) requires every key in all UI languages,
// which this content deliberately does not follow.
//
// Mirrored (structure, not word-for-word) in docs/help.md: keep both in sync when
// a category changes.
//
// `id` is an optional stable key, present on the handful of articles something
// outside this file needs to jump straight to (the first-run tour's help buttons,
// so far): unlike `title`, it never changes with a rewrite and stays the same in
// both languages. Add one only when a new caller needs an anchor.

import { HELP_EN } from "./helpContentEn.js";
import { HELP_DE } from "./helpContentDe.js";

export const HELP_CONTENT = { en: HELP_EN, de: HELP_DE };

// The welcome hints: three short notes, each anchored at a real control of the main window.
// `target` is a CSS selector resolved when the hint is shown; a hint whose control is not on
// screen (no tile yet) is left out.
export const TOUR_STEPS = [
  { hintKey: "tourHintInput", target: "#input" },
  { hintKey: "tourHintTile", target: "#grid .tile:not(.folder-tile)" },
  { hintKey: "tourHintLibrary", target: "#library-btn" },
];

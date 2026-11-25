// Slider ranges of the numeric expert values. GENERATED: run
// `node tools/gen_ui_ranges.js` after changing ui/expertConfig.js.
//
// Each row is key, min, max and whether the top stop means unlimited (0 stays 0).
// Selects (preset lists with a free-entry field) follow below with their options.

pub(crate) const UI_VALUE_RANGES: &[(&str, f64, f64, bool)] = &[
    ("videoVolume", 0.0, 100.0, false),
    ("floatOpacity", 20.0, 100.0, false),
    ("pillFontSize", 14.0, 40.0, false),
    ("uiScale", 75.0, 300.0, false),
    ("iconScale", 50.0, 300.0, false),
    ("nameMaxLen", 20.0, 1000.0, false),
    ("maxViews", 1.0, 200.0, false),
    ("gridMax", 1.0, 50.0, false),
    ("historyMax", 0.0, 1000000.0, false),
    ("copySoundVolume", 0.0, 100.0, false),
    ("favMaxCols", 0.0, 20.0, false),
    ("libraryCols", 1.0, 4.0, false),
    ("libPreviewLines", 1.0, 4.0, false),
    ("libraryWidth", 520.0, 1400.0, false),
    ("searchListMax", 3.0, 20.0, false),
    ("libraryTileSize", 80.0, 240.0, false),
    ("tileRadius", 0.0, 30.0, false),
    ("tileBorderWidth", 0.0, 6.0, false),
    ("hoverLift", 0.0, 12.0, false),
    ("hoverDim", 0.0, 90.0, false),
    ("snipDelayMs", 0.0, 5000.0, false),
    ("snipSaveQuality", 50.0, 100.0, false),
    ("editStateKeepDays", 0.0, 365.0, false),
    ("recCountdownS", 0.0, 10.0, false),
    ("recFps", 10.0, 60.0, false),
    ("recBitrateKbps", 1000.0, 50000.0, false),
    ("cameraFramerate", 10.0, 60.0, false),
    ("recMaxMin", 0.0, 600.0, false),
    ("recMaxMb", 0.0, 100000.0, false),
    ("recDiscardKeepH", 0.0, 720.0, false),
    ("voiceAutoStopSec", 1.0, 600.0, false),
    ("voiceMaxMin", 1.0, 60.0, false),
    ("frostedBlur", 0.0, 20.0, false),
    ("historyPerPrompt", 5.0, 100.0, false),
    ("statsTopN", 5.0, 100.0, false),
    ("similarThreshold", 70.0, 99.0, false),
    ("importFolderDepth", 1.0, 5.0, false),
    ("importFolderMax", 10.0, 2000.0, false),
    ("backupKeep", 1.0, 50.0, false),
    ("backupStartDelayS", 0.0, 300.0, false),
    ("backupDaily", 0.0, 30.0, false),
    ("backupWeekly", 0.0, 52.0, false),
    ("backupMonthly", 0.0, 60.0, false),
    ("backupYearly", 0.0, 20.0, false),
    ("autoPasteDelayMs", 30.0, 300.0, false),
    ("clipMinChars", 1.0, 100.0, false),
    ("clipInboxMax", 10.0, 200.0, false),
    ("secretTimeoutMin", 0.0, 240.0, false),
    ("inkHaloStrength", 10.0, 100.0, false),
    ("trayRecentN", 1.0, 10.0, false),
    ("trayFavN", 1.0, 10.0, false),
    ("notesTipLen", 0.0, 2000.0, false),
    ("loupeZoom", 4.0, 16.0, false),
    ("pickHistoryN", 0.0, 20.0, false),
];

// Preset-or-custom selects: the whole-number range the free-entry field accepts,
// and for each select its preset options.
pub(crate) const SELECT_CUSTOM_MIN: f64 = 1.0;
pub(crate) const SELECT_CUSTOM_MAX: f64 = 3650.0;
pub(crate) const UI_SELECT_RANGES: &[(&str, &[f64])] = &[
    ("historyDays", &[0.0, 7.0, 30.0, 90.0, 365.0]),
    ("backupIntervalH", &[6.0, 12.0, 24.0, 48.0, 168.0]),
    ("trashRetentionDays", &[0.0, 7.0, 30.0, 90.0, 365.0]),
    ("recordingRetentionDays", &[0.0, 7.0, 30.0, 90.0, 365.0]),
    ("updateCheckH", &[6.0, 12.0, 24.0, 48.0, 168.0]),
];

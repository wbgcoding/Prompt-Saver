use super::*;

// Expert-menu values that no longer exist. A loaded store drops them once, so a key added
// back later never inherits a stale stored value.
pub(crate) fn removed_ui_value_keys() -> &'static [&'static str] {
    &[
        "backupStartDelayS",
        "updateCheckH",
        "snipPenPx",
        "snipMarkerPx",
        "snipLinePx",
        "snipArrowPx",
        "snipRectPx",
        "snipEllipsePx",
        "snipStepPx",
        "snipArrowHeadScale",
        "snipTextPx",
        "snipTextOutlinePx",
        "snipPixelBlock",
        "snipSpotlightDim",
        "voiceLangCacheH",
        "voiceLangCheckH",
        "voiceLangNoticeMs",
        "voiceLangSnoozeH",
        "ocrLangCacheH",
        "ocrLangCheckH",
        "ocrLangNoticeMs",
        "ocrLangSnoozeH",
        "rotateAutoSettleMs",
        "rotateAutoInputMs",
        "rotateAutoRearmMax",
        "recBrokenGraceMin",
        "recSweepEveryMin",
        "syncFailMax",
        "editStateSaveSecs",
        "mdMaxChars",
        "hlMaxChars",
        "diffWordCap",
        "errorLogMax",
        "numFieldBigStep",
        "clipSecretMinLen",
        "pillRingFrac",
        "pillMenuGap",
        "pillFolderPad",
        "pillFolderTileGap",
        "pillFolderPopGap",
        "pillMergeGrow",
        "headerPadY",
        "popoverPad",
        "viewTabEdgeZone",
        "tileFolderZone",
        "kbFocusFadeMs",
        "etaMinPct",
        "etaMinSecs",
        "iconScale",
        "journalLimit",
        "snipQuality",
        "searchRecentMax",
        "globalSearchLimit",
        "gsRecentMax",
        "launcherMaxResults",
        "trayMenuMax",
        "tooltipTimeoutMs",
        "previewLen",
        "tilesHoverOpacity",
        "mediaHoverOpacity",
        "journalWidth",
        "viewDropHoverMs",
        "viewGroupMaxRows",
        "clipSeenId",
        "tooltipWidth",
        "scrollbarWidth",
        "toastWidth",
        "toastMs",
        "modalRadius",
        "modalScale",
        "loupeCells",
        "pickSwatchPx",
        "tagChipPx",
        "tagPopCols",
        "searchDebounceMs",
        "tileBlur",
        "gridPad",
        "gridGap",
        "overlayDim",
        "animSpeed",
        "dragThreshold",
        "disarmMs",
        "composerMaxH",
        "modalMaxVh",
        "composerScale",
        "primaryScale",
        "snipPreviewVh",
        "ocrUpscaleUnderPx",
        "ocrIndexMaxChars",
        "recDiskWarnMb",
        "recAudioKbps",
        "keyOverlayHoldMs",
        "videoClipTtlMin",
        "syncPollSecs",
        "hlFontPx",
        "historyPreviewLen",
        "rotateTipLen",
        "trayLabelMax",
        "favStarSize",
        // The favorites view is gone, with its column cap.
        "favMaxCols",
        // The library tile size.
        "libraryTileSize",
        "viewBorder",
        "tileHotkeyBadgeOpacity",
        "mediaRadius",
        "mediaBlur",
        "snipEditUndoMax",
        "videoEditUndoMax",
        "savedSearchMax",
        "attachPreviewKb",
        "remotePort",
        "remoteRateLimit",
        "copyCooldownMs",
        "dblClickMs",
        "bubbleMs",
        "tooltipDelayMs",
        "undoToastMs",
        "editorDraftSecs",
        "errorLogKeepKb",
        "customThemeMax",
        "rotateMaxEntries",
        "inkThreshold",
        "floatParkCleanupH",
        "bgDoneKeepMin",
    ]
}

// Expert switches that no longer exist. A loaded store drops them once, like removed values.
pub(crate) fn removed_ui_flag_keys() -> &'static [&'static str] {
    &[
        "tileFolders",
        // The capture exclusion switch moved from the expert flags into the settings.
        "captureExclusion",
        "pillFolders",
        "colorFilter",
        "pinButton",
        "favView",
        "libraryCloseToggle",
        "copyBubble",
        "undoToast",
        "editorDraft",
        "tooltipDelay",
        "tilePreview",
        "historyGrouped",
        "iconTooltips",
        "tooltipTimeout",
        "tileTimeTip",
        "showUpdates",
        "checkUpdateOnStart",
        "whatsNew",
        "tileHover",
        "tileHoverLift",
        "tilesHoverDim",
        "mediaHoverDim",
        "toolbarHoverDim",
        "boldTileNames",
        "uppercaseTiles",
        "monospaceTiles",
        "italicTiles",
        "tileTextShadow",
        "compactTiles",
        "tileGradient",
        "showJournal",
        "varPopupWindow",
        "viewGroups",
        "pausedIcons",
        "blurTilesUntilHover",
        "grayscaleMedia",
        "hideTileNames",
        "accentScrollbar",
        "smoothScroll",
        "floatPark",
        "etaShow",
        "chainVarCheck",
        "ocrAutoPickLang",
        "voiceAutoPickLang",
        "ocrLangAutoUpdate",
        "voiceLangAutoUpdate",
        "helpTips",
        "helpHighlight",
        "helpSketches",
        "historyDiff",
        "veOvRemember",
        "remoteApi",
        "remoteNetworkFilter",
        "remoteTlsShortLived",
        "urlScheme",
        "urlSchemeOpenAllowed",
        "urlSchemeCopyAllowed",
        "tileReorder",
        "favViewReorder",
        "favViewButton",
        "libraryTiles",
        "snipEditor",
        "copyFormatted",
        // Core functions that can no longer be switched off.
        "librarySearch",
        "globalSearch",
        "favorites",
        "copyHistory",
        "importExport",
        "errorLog",
        "keyboardNav",
        "pasteMedia",
        "dragDrop",
        // Saved searches became pins in the recent-searches list.
        "savedSearches",
        // Safety nets that are always on now.
        "backupBeforeReset",
        "backupBeforeDelete",
        "dataDirLock",
        "clipSkipSecrets",
        "confirmDiscard",
        // Several instances only through an environment variable now.
        "allowMultipleInstances",
        // Recording sweep and media measuring are always on; the group that held them is gone.
        "mediaMetaBackfill",
        "recSweepBroken",
        "diagGroupSeeded",
        // The hand-kept list of fixed placeholder values is gone; its switch goes with it.
        "varFixed",
    ]
}

// Expert dropdown choices (stored as text) that no longer exist; dropped like removed values.
pub(crate) fn removed_ui_text_keys() -> &'static [&'static str] {
    &[
        "snipScaleFilter",
        "fuzzyMaxTypos",
        // The tag filter always needs every tag and lists tags alphabetically.
        "tagFilterMode",
        "tagSort",
        // Saved searches became pinned searches (migrate() converts them first).
        "savedSearches",
        // The old remote receiver's rows: its password hash and TLS key, certificate and CA
        // must not survive on disk once the feature is gone.
        "remoteAllowedRanges",
        "remotePasswordHash",
        "remoteTlsKey",
        "remoteTlsCert",
        "remoteTlsCa",
        // The list of fixed placeholder values: a remembered or typed value replaces it.
        "varFixed",
        // The favorites view free-form layout.
        "favLayout",
        // The library list/tiles choice per type filter.
        "libraryViewMode",
        // The marker of the old sync-folder adoption, which is gone.
        "syncDirLegacyChecked",
    ]
}

// Holds every numeric expert value to the range its slider enforces (the table is generated
// from ui/expertConfig.js). A hand-edited file or an import can carry any number: a value
// that is not finite is dropped so the key falls back to its default, and a key whose top
// stop means "unlimited" keeps its 0.
pub(crate) fn clamp_ui_values(map: &mut HashMap<String, f64>) {
    // A non-finite number would be written as null and make the whole settings block unreadable
    // on the next start, whatever key it sits under.
    map.retain(|_, v| v.is_finite());
    let keys = crate::ui_ranges::UI_VALUE_RANGES.iter().map(|r| r.0).chain(crate::ui_ranges::UI_SELECT_RANGES.iter().map(|r| r.0));
    for key in keys {
        if let Some(&v) = map.get(key) {
            if let Some(held) = clamp_ui_value(key, v) {
                map.insert(key.to_string(), held);
            }
        }
    }
}

// The shipped default of a numeric expert value or select, from the generated table
// (the same number the slider in ui/expertConfig.js starts from). A key the table does
// not know is a programming error: debug builds panic, release reads it as 0.
pub(crate) fn ui_default(key: &str) -> f64 {
    match crate::ui_ranges::UI_VALUE_DEFAULTS.iter().find(|r| r.0 == key) {
        Some(r) => r.1,
        None => {
            debug_assert!(false, "no default for the numeric setting {key}");
            0.0
        }
    }
}

// The stored number of a key, untouched: None while the key is not stored. Only code that
// must tell "stored" from "default" (migrations, the CLI's listing) reads through this.
pub(crate) fn ui_value_stored(settings: &Settings, key: &str) -> Option<f64> {
    settings.ui_values.get(key).copied()
}

// The effective number of a numeric expert value: the stored one, else the shipped default,
// held to the range of its slider. The single read path for these settings; a value that is
// not finite falls back to the default.
pub(crate) fn ui_value(settings: &Settings, key: &str) -> f64 {
    let stored = ui_value_stored(settings, key).unwrap_or_else(|| ui_default(key));
    clamp_ui_value(key, stored).unwrap_or_else(|| ui_default(key))
}

// One value held to the range of its key: None when it is not a finite number,
// the value unchanged for a key the range tables do not know.
pub(crate) fn clamp_ui_value(key: &str, v: f64) -> Option<f64> {
    if !v.is_finite() {
        return None;
    }
    for &(k, min, max, top_unlimited) in crate::ui_ranges::UI_VALUE_RANGES {
        if k == key {
            return Some(if top_unlimited && v == 0.0 { v } else { v.clamp(min, max) });
        }
    }
    for &(k, options) in crate::ui_ranges::UI_SELECT_RANGES {
        if k == key {
            return Some(snap_select_value(v, options));
        }
    }
    Some(v)
}

// A preset-or-custom select holds its presets or a whole number from the free-entry field's
// range. Anything below one (fractions, negatives) means "never" where the select has a zero
// preset (the safe reading for a retention that deletes things) and the smallest custom
// value where it has none; the rest is rounded and capped.
pub(crate) fn snap_select_value(v: f64, options: &[f64]) -> f64 {
    let min = crate::ui_ranges::SELECT_CUSTOM_MIN;
    if v < min {
        return if options.contains(&0.0) { 0.0 } else { min };
    }
    v.round().clamp(min, crate::ui_ranges::SELECT_CUSTOM_MAX)
}

// The keys of Settings.state. Flags are bools, texts are strings (JSON or comma-joined lists).
pub(crate) const STATE_FLAG_KEYS: [&str; 6] = ["tourSeen", "backupListOpen", "storagePanelOpen", "retentionPanelOpen", "troubleshootingOpen", "dangerZoneOpen"];
pub(crate) const STATE_TEXT_KEYS: [&str; 4] = ["recentSearches", "pinnedSearches", "varDefaults", "pickHistory"];

pub(crate) fn is_state_flag_key(key: &str) -> bool {
    STATE_FLAG_KEYS.contains(&key)
}

pub(crate) fn is_state_text_key(key: &str) -> bool {
    STATE_TEXT_KEYS.contains(&key)
}

//! Ids of `locales/en-US/notebook_references.ftl`: Design Notebook
//! references, their hover cards and fixes, the @ picker, the Notebook
//! badges and Properties > Design notes (mockup rows 196 and 197).

define_ids! {
    NOTEBOOK_REFERENCES;
    NOTEBOOK_CARD_FOOTPRINT = "notebook-card-footprint";
    NOTEBOOK_CARD_SHEET = "notebook-card-sheet";
    NOTEBOOK_CARD_SHEETS = "notebook-card-sheets";
    NOTEBOOK_CARD_NETS = "notebook-card-nets";
    NOTEBOOK_CARD_NET = "notebook-card-net";
    NOTEBOOK_CARD_PARTS = "notebook-card-parts";
    NOTEBOOK_CARD_CONNECTED = "notebook-card-connected";
    NOTEBOOK_CARD_VARIANTS = "notebook-card-variants";
    NOTEBOOK_CARD_USED_IN = "notebook-card-used-in";
    NOTEBOOK_CARD_LAST_MEASURED = "notebook-card-last-measured";
    NOTEBOOK_CARD_FITTED_ALL = "notebook-card-fitted-all";
    NOTEBOOK_CARD_FITTED_SOME = "notebook-card-fitted-some";
    NOTEBOOK_CARD_USES = "notebook-card-uses";
    NOTEBOOK_CARD_PIN_OF = "notebook-card-pin-of";
    NOTEBOOK_CARD_NET_SUMMARY = "notebook-card-net-summary";
    NOTEBOOK_CARD_STALE_TITLE = "notebook-card-stale-title";
    NOTEBOOK_CARD_STALE_RENAMED = "notebook-card-stale-renamed";
    NOTEBOOK_CARD_STALE_DELETED = "notebook-card-stale-deleted";
    NOTEBOOK_CARD_STALE_MISSING_PIN = "notebook-card-stale-missing-pin";
    NOTEBOOK_CARD_SAME_PART = "notebook-card-same-part";
    NOTEBOOK_ACTION_CROSS_PROBE = "notebook-action-cross-probe";
    NOTEBOOK_ACTION_OPEN_SHEET = "notebook-action-open-sheet";
    NOTEBOOK_ACTION_TIMELINE = "notebook-action-timeline";
    NOTEBOOK_ACTION_HIGHLIGHT_NET = "notebook-action-highlight-net";
    NOTEBOOK_ACTION_COPY_REFERENCE = "notebook-action-copy-reference";
    NOTEBOOK_ACTION_SHOW_IN_SOURCE = "notebook-action-show-in-source";
    NOTEBOOK_ACTION_UPDATE_ALL = "notebook-action-update-all";
    NOTEBOOK_ACTION_UPDATE_TO = "notebook-action-update-to";
    NOTEBOOK_ACTION_REMOVE_REFERENCE = "notebook-action-remove-reference";
    NOTEBOOK_ACTION_KEEP_AS_TEXT = "notebook-action-keep-as-text";
    NOTEBOOK_ACTION_PICK_PIN = "notebook-action-pick-pin";
    NOTEBOOK_REF_SUMMARY_OK = "notebook-ref-summary-ok";
    NOTEBOOK_REF_SUMMARY_STALE = "notebook-ref-summary-stale";
    NOTEBOOK_PICKER_EMPTY = "notebook-picker-empty";
    NOTEBOOK_BADGE_CARD_TITLE = "notebook-badge-card-title";
    NOTEBOOK_BADGE_TONE_NOTES = "notebook-badge-tone-notes";
    NOTEBOOK_BADGE_TONE_PASS = "notebook-badge-tone-pass";
    NOTEBOOK_BADGE_TONE_OPEN_ISSUE = "notebook-badge-tone-open-issue";
    NOTEBOOK_BADGE_TONE_FAILING = "notebook-badge-tone-failing";
    NOTEBOOK_BADGE_TONE_HAZARD = "notebook-badge-tone-hazard";
    NOTEBOOK_BADGE_CARD_HINT = "notebook-badge-card-hint";
    PROPERTIES_SECTION_DESIGN_NOTES = "properties-section-design-notes";
    NOTEBOOK_DESIGN_NOTES_OPEN = "notebook-design-notes-open";
    NOTEBOOK_REF_COPIED = "notebook-ref-copied";
    NOTEBOOK_REF_NEEDS_TAB = "notebook-ref-needs-tab";
    NOTEBOOK_REF_OPEN_FIRST = "notebook-ref-open-first";
    NOTEBOOK_REF_OPEN_AT = "notebook-ref-open-at";
    NOTEBOOK_REF_CMD_MOVED = "notebook-ref-cmd-moved";
    NOTEBOOK_REF_CMD_UNREADABLE = "notebook-ref-cmd-unreadable";
    NOTEBOOK_REF_CMD_NO_NOTEBOOK = "notebook-ref-cmd-no-notebook";
    NOTEBOOK_REF_CMD_NO_DESIGN = "notebook-ref-cmd-no-design";
    NOTEBOOK_REF_CMD_NEEDS_NAME = "notebook-ref-cmd-needs-name";
    NOTEBOOK_REF_CMD_NOT_A_PIN = "notebook-ref-cmd-not-a-pin";
    NOTEBOOK_REF_CMD_BAD_KIND = "notebook-ref-cmd-bad-kind";
    NOTEBOOK_REF_CMD_BAD_LIMIT = "notebook-ref-cmd-bad-limit";
    NOTEBOOK_REF_CMD_PART_OR_NET = "notebook-ref-cmd-part-or-net";
    NOTEBOOK_REF_CMD_UPDATE_NEEDS_TO = "notebook-ref-cmd-update-needs-to";
    NOTEBOOK_REF_CMD_PICK_NEEDS_PIN = "notebook-ref-cmd-pick-needs-pin";
    NOTEBOOK_REF_CMD_BAD_FIX = "notebook-ref-cmd-bad-fix";
    NOTEBOOK_REF_CMD_NO_FILE = "notebook-ref-cmd-no-file";
    NOTEBOOK_REF_CMD_NOT_USED = "notebook-ref-cmd-not-used";
    // notebook-picker at the cursor (#3100)
    NOTEBOOK_PICKER_PINS_AND_NETS = "notebook-picker-pins-and-nets";
    NOTEBOOK_PICKER_DETAIL = "notebook-picker-detail";
    // g3c: the References panel's groups and Update all in the tab.
    NOTEBOOK_REF_GROUP_STALE = "notebook-ref-group-stale";
    NOTEBOOK_REF_GROUP_PARTS = "notebook-ref-group-parts";
    NOTEBOOK_REF_GROUP_PINS = "notebook-ref-group-pins";
    NOTEBOOK_REF_GROUP_NETS = "notebook-ref-group-nets";
    NOTEBOOK_REF_GROUP_MORE = "notebook-ref-group-more";
    NOTEBOOK_REF_ROW_RENAMED = "notebook-ref-row-renamed";
    NOTEBOOK_REF_ROW_DELETED = "notebook-ref-row-deleted";
    NOTEBOOK_REF_ROW_MISSING_PIN = "notebook-ref-row-missing-pin";
    NOTEBOOK_REF_ROW_PINS = "notebook-ref-row-pins";
    NOTEBOOK_REF_UPDATE_ALL_RENAMED = "notebook-ref-update-all-renamed";
    NOTEBOOK_REF_UPDATE_ALL_LEFT = "notebook-ref-update-all-left";
    NOTEBOOK_REF_UPDATE_ALL_DONE = "notebook-ref-update-all-done";
    // From the schematic to the notebook and back (#3090, #3092)
    NOTEBOOK_REF_BLOCK_GONE = "notebook-ref-block-gone";
    NOTEBOOK_PROBE_FROM = "notebook-probe-from";
    NOTEBOOK_PROBE_SECTION = "notebook-probe-section";
    NOTEBOOK_PROBE_BACK = "notebook-probe-back";
    // A badge's Alt+click menu of its blocks (#3211)
    NOTEBOOK_BADGE_MENU_TITLE = "notebook-badge-menu-title";
    // Block ids, results and owners in the cards, Design notes and the
    // status bar (#3470)
    NOTEBOOK_BADGE_CARD_TITLE_VALUE = "notebook-badge-card-title-value";
    NOTEBOOK_BLOCK_OWNER = "notebook-block-owner";
    NOTEBOOK_CARD_PART = "notebook-card-part";
    NOTEBOOK_CARD_SAME_PART_ID = "notebook-card-same-part-id";
    NOTEBOOK_CARD_SAME_PART_ID_VALUE = "notebook-card-same-part-id-value";
    NOTEBOOK_CARD_IN_THIS_PAGE = "notebook-card-in-this-page";
    NOTEBOOK_CARD_PAGE_USES = "notebook-card-page-uses";
    NOTEBOOK_STATUS_SELECTION_BLOCKS = "notebook-status-selection-blocks";
    NOTEBOOK_STATUS_BADGES = "notebook-status-badges";
}

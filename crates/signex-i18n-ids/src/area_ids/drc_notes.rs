//! Ids of `locales/en-US/drc_notes.ftl`: what a DRC run says about its
//! rules and what it could not check (#3675). `signex-drc` returns them as
//! `Translatable` values; the app and `signex-batch` render them.

define_ids! {
    DRC_NOTES;
    DRC_NOTE_UNRECOGNISED_ENTRY = "drc-note-unrecognised-entry";
    DRC_NOTE_TEXT_NOT_APPLIED = "drc-note-text-not-applied";
    DRC_NOTE_RULES_NOT_APPLIED = "drc-note-rules-not-applied";
    DRC_NOTE_DEFAULT_CLEARANCE = "drc-note-default-clearance";
    DRC_NOTE_DEFAULT_CLEARANCE_WRITTEN = "drc-note-default-clearance-written";
    DRC_NOTE_KEEPOUT_NOT_CHECKED = "drc-note-keepout-not-checked";
    DRC_NOTE_KEEPOUT_KEEPS_NOTHING = "drc-note-keepout-keeps-nothing";
    DRC_NOTE_ITEM_NOT_CHECKED = "drc-note-item-not-checked";
    DRC_NOTE_EDGE_NOT_CHECKED = "drc-note-edge-not-checked";
    DRC_NOTE_SUMMARY_EDGE_NOT_CHECKED = "drc-note-summary-edge-not-checked";
    DRC_NOTE_DRAWING_NOT_CHECKED = "drc-note-drawing-not-checked";
    DRC_NOTE_POUR_NOT_FILLED = "drc-note-pour-not-filled";
    DRC_NOTE_PAD_UNBUILDABLE = "drc-note-pad-unbuildable";
    DRC_NOTE_OPENING_UNBUILDABLE = "drc-note-opening-unbuildable";
    DRC_NOTE_PAD_UNBUILDABLE_ITEM = "drc-note-pad-unbuildable-item";
    DRC_NOTE_PAD_UNBUILDABLE_ITEM_THEN = "drc-note-pad-unbuildable-item-then";
    DRC_NOTE_FREE_PAD_UNBUILDABLE_ITEM = "drc-note-free-pad-unbuildable-item";
    DRC_NOTE_FREE_PAD_UNBUILDABLE_ITEM_THEN = "drc-note-free-pad-unbuildable-item-then";
    DRC_NOTE_STRINGS_NOT_CHECKED = "drc-note-strings-not-checked";
    DRC_NOTE_MASK_STRING_NOT_CHECKED = "drc-note-mask-string-not-checked";
    DRC_NOTE_LENGTH_NOT_MEASURED = "drc-note-length-not-measured";
    DRC_NOTE_SUMMARY_LENGTHS_NOT_MEASURED = "drc-note-summary-lengths-not-measured";
    DRC_NOTE_STALE_STOCK_LAND = "drc-note-stale-stock-land";
    DRC_NOTE_STALE_STOCK_LAND_DETAIL = "drc-note-stale-stock-land-detail";
    DRC_NOTE_SOURCE_FILL = "drc-note-source-fill";
    DRC_NOTE_LIBRARY_SKIPPED = "drc-note-library-skipped";
    DRC_NOTE_NO_CLASS = "drc-note-no-class";
    DRC_NOTE_CLASS_WITHOUT_NETS = "drc-note-class-without-nets";
    DRC_NOTE_NO_SUCH_NET = "drc-note-no-such-net";
    DRC_NOTE_NO_MATCHING_NET = "drc-note-no-matching-net";
    DRC_NOTE_CLASS_PAIR_WITHOUT_NETS = "drc-note-class-pair-without-nets";
    DRC_NOTE_LOWERS_CLASS = "drc-note-lowers-class";
    DRC_NOTE_LOWERS_SETUP = "drc-note-lowers-setup";
    DRC_NOTE_BELOW_FAB_FLOOR = "drc-note-below-fab-floor";
    DRC_NOTE_UNKNOWN_LAYER = "drc-note-unknown-layer";
    DRC_NOTE_UNKNOWN_LAYER_KIND = "drc-note-unknown-layer-kind";
    DRC_NOTE_UNKNOWN_LAYER_KIND_THEN = "drc-note-unknown-layer-kind-then";
    DRC_NOTE_UNKNOWN_LAYER_FOOTPRINT = "drc-note-unknown-layer-footprint";
}

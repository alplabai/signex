//! Ids of `locales/en-US/update_pcb.ftl` added after `lib.rs` filled its
//! list: the list layout of the Update PCB dialog (#2371, #2533), the
//! change-row language it shares with Back Annotate, and the Back Annotate
//! (`back_annotate.ftl`) and Positional Re-Annotate (`pcb.ftl`) ids of the
//! same redesign.

define_ids! {
    UPDATE_PCB;
    UPDATE_PCB_TILE_PROBLEMS = "update-pcb-tile-problems";
    UPDATE_PCB_TILE_HINT = "update-pcb-tile-hint";
    UPDATE_PCB_FILTER_PLACEHOLDER = "update-pcb-filter-placeholder";
    UPDATE_PCB_CLEAR_FILTER = "update-pcb-clear-filter";
    UPDATE_PCB_FILTERED_EMPTY = "update-pcb-filtered-empty";
    UPDATE_PCB_PROBLEMS_HEADING = "update-pcb-problems-heading";
    UPDATE_PCB_PROBLEMS_HINT = "update-pcb-problems-hint";
    UPDATE_PCB_ACTION_ADD = "update-pcb-action-add";
    UPDATE_PCB_ACTION_CHANGE = "update-pcb-action-change";
    UPDATE_PCB_ACTION_REMOVE = "update-pcb-action-remove";
    UPDATE_PCB_TABLE_COMPONENTS = "update-pcb-table-components";
    UPDATE_PCB_TABLE_NETS = "update-pcb-table-nets";
    UPDATE_PCB_TABLE_PAD_NETS = "update-pcb-table-pad-nets";
    UPDATE_PCB_FOLD_OPEN = "update-pcb-fold-open";
    UPDATE_PCB_FOLD_CLOSED = "update-pcb-fold-closed";
    UPDATE_PCB_DETAIL_FROM_TO = "update-pcb-detail-from-to";
    UPDATE_PCB_DETAIL_OTHER_VERSION = "update-pcb-detail-other-version";
    UPDATE_PCB_DETAIL_LOCKED = "update-pcb-detail-locked";
    UPDATE_PCB_DETAIL_DESIGNATOR = "update-pcb-detail-designator";
    UPDATE_PCB_DETAIL_VALUE = "update-pcb-detail-value";
    UPDATE_PCB_DETAIL_LINK = "update-pcb-detail-link";
    UPDATE_PCB_DETAIL_NET = "update-pcb-detail-net";
    UPDATE_PCB_STATUS_OK = "update-pcb-status-ok";
    UPDATE_PCB_STATUS_OK_TOOLTIP = "update-pcb-status-ok-tooltip";
    UPDATE_PCB_PROBLEM_NO_FOOTPRINT = "update-pcb-problem-no-footprint";
    UPDATE_PCB_PROBLEM_NOT_ANNOTATED = "update-pcb-problem-not-annotated";
    UPDATE_PCB_PROBLEM_DUPLICATE = "update-pcb-problem-duplicate";
    UPDATE_PCB_PROBLEM_PADS = "update-pcb-problem-pads";
    UPDATE_PCB_PROBLEM_UNPLACEABLE = "update-pcb-problem-unplaceable";
    UPDATE_PCB_PROBLEM_NOT_READ = "update-pcb-problem-not-read";
    UPDATE_PCB_FIX_CHOOSE_FOOTPRINT = "update-pcb-fix-choose-footprint";
    UPDATE_PCB_FIX_SHEET_CLOSED = "update-pcb-fix-sheet-closed";
    UPDATE_PCB_FIX_NOT_SET = "update-pcb-fix-not-set";
    UPDATE_PCB_EXECUTE_COUNT = "update-pcb-execute-count";
    UPDATE_PCB_SCHEMATIC_RULES = "update-pcb-schematic-rules";
    UPDATE_PCB_RULE_CHANGED = "update-pcb-rule-changed";
    UPDATE_PCB_RULE_ADDED = "update-pcb-rule-added";
    UPDATE_PCB_RULE_UNCHANGED = "update-pcb-rule-unchanged";
    UPDATE_PCB_RULE_WAS = "update-pcb-rule-was";
    UPDATE_PCB_RULES_NOTE = "update-pcb-rules-note";
    UPDATE_PCB_RULE_NET_NOT_ON_BOARD = "update-pcb-rule-net-not-on-board";
    UPDATE_PCB_RULE_NAME_CLASH = "update-pcb-rule-name-clash";
    UPDATE_PCB_SCHEMATIC_CLASSES = "update-pcb-schematic-classes";
    CHANGE_ROW_ICON_SKIPPED = "change-row-icon-skipped";
    CHANGE_ROW_ICON_BLOCKED = "change-row-icon-blocked";
    CHANGE_ROW_ICON_INFO = "change-row-icon-info";
    CHANGE_ROW_ICON_WARN = "change-row-icon-warn";
    CHANGE_ROW_STATUS_TICKED = "change-row-status-ticked";
    CHANGE_ROW_STATUS_UNTICKED = "change-row-status-unticked";
    CHANGE_ROW_SPLIT_ADD = "change-row-split-add";
    CHANGE_ROW_SPLIT_CHANGE = "change-row-split-change";
    CHANGE_ROW_SPLIT_REMOVE = "change-row-split-remove";
    CHANGE_ROW_SPLIT_SEPARATOR = "change-row-split-separator";
    CHANGE_ROW_NOTES_COUNT = "change-row-notes-count";
    BACK_ANNOTATE_EXECUTE_COUNT = "back-annotate-execute-count";
    BACK_ANNOTATE_DUPLICATES_UNTICKED = "back-annotate-duplicates-unticked";
    BACK_ANNOTATE_SHOW_ROW = "back-annotate-show-row";
    BACK_ANNOTATE_DUPLICATE_ON_SHEET = "back-annotate-duplicate-on-sheet";
    BACK_ANNOTATE_DUPLICATE_EXISTS = "back-annotate-duplicate-exists";
    BACK_ANNOTATE_DUPLICATE_CONTESTED = "back-annotate-duplicate-contested";
    PCB_REANNOTATE_ORDER_COLUMNS_HINT = "pcb-reannotate-order-columns-hint";
    PCB_REANNOTATE_ORDER_ROWS_HINT = "pcb-reannotate-order-rows-hint";
    PCB_REANNOTATE_PREVIEW = "pcb-reannotate-preview";
    PCB_REANNOTATE_SHOW_IN_ORDER = "pcb-reannotate-show-in-order";
    PCB_REANNOTATE_ARROW = "pcb-reannotate-arrow";
    PCB_REANNOTATE_FOOTER_NOTE = "pcb-reannotate-footer-note";
    PCB_REANNOTATE_EXECUTE_COUNT = "pcb-reannotate-execute-count";
    // chrome-copy-help
    PCB_REANNOTATE_BACK_ANNOTATE = "pcb-reannotate-back-annotate";
    // mockup rows 81 and 82
    UPDATE_PCB_VALIDATED = "update-pcb-validated";
    // #2664: Net Blanket board pours
    UPDATE_PCB_TABLE_POURS = "update-pcb-table-pours";
    UPDATE_PCB_DETAIL_POUR = "update-pcb-detail-pour";
    UPDATE_PCB_POUR_NET_PRIORITY = "update-pcb-pour-net-priority";
    UPDATE_PCB_PROBLEM_POUR_NET = "update-pcb-problem-pour-net";
    UPDATE_PCB_PROBLEM_NO_OUTLINE = "update-pcb-problem-no-outline";
    UPDATE_PCB_ROW_ADD_POUR = "update-pcb-row-add-pour";
    UPDATE_PCB_ROW_CHANGE_POUR = "update-pcb-row-change-pour";
    UPDATE_PCB_ROW_REMOVE_POUR = "update-pcb-row-remove-pour";
    UPDATE_PCB_BLOCKED_POUR_NET = "update-pcb-blocked-pour-net";
    UPDATE_PCB_BLOCKED_NO_OUTLINE = "update-pcb-blocked-no-outline";
    // #2582 x #2664: a locked pour keeps its Change / Remove row blocked
    UPDATE_PCB_PROBLEM_POUR_LOCKED = "update-pcb-problem-pour-locked";
    UPDATE_PCB_BLOCKED_POUR_LOCKED = "update-pcb-blocked-pour-locked";
    // #3394: Compare's Extra on board row of a footprint placed without a part
    UPDATE_PCB_PROBLEM_PLACED_WITHOUT_PART = "update-pcb-problem-placed-without-part";
    UPDATE_PCB_BLOCKED_PLACED_WITHOUT_PART = "update-pcb-blocked-placed-without-part";
    // #4244: another library version whose pads move
    UPDATE_PCB_PADS_MOVE = "update-pcb-pads-move";
    // #4582: a footprint change that drops free text looks
    UPDATE_PCB_TEXT_LOOKS_LOST = "update-pcb-text-looks-lost";
    // A footprint row with two captions, both shown
    UPDATE_PCB_CAPTION_PAIR = "update-pcb-caption-pair";
}

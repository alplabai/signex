//! Symbol editor ids (status, pins, pin types, parts, sketch state), split out of
//! `lib.rs` (#2566).

define_ids! {
    EDITORS_SYMBOL;
    EDITORS_SYMBOL_STATUS_PART_PINS = "editors-symbol-status-part-pins";
    EDITORS_SYMBOL_STATUS_PIN_SELECTED = "editors-symbol-status-pin-selected";
    EDITORS_SYMBOL_STATUS_ITEMS_SELECTED = "editors-symbol-status-items-selected";
    EDITORS_SYMBOL_COPY_AGAIN = "editors-symbol-copy-again";
    EDITORS_PINS_SUMMARY = "editors-pins-summary";
    EDITORS_PINS_COLUMN_NUMBER = "editors-pins-column-number";
    EDITORS_PINS_COLUMN_NAME = "editors-pins-column-name";
    EDITORS_PINS_COLUMN_ELECTRICAL = "editors-pins-column-electrical";
    EDITORS_PINS_COLUMN_PART = "editors-pins-column-part";
    EDITORS_PINS_COLUMN_HIDDEN = "editors-pins-column-hidden";
    EDITORS_PINS_COLUMN_LENGTH = "editors-pins-column-length";
    EDITORS_PINS_COLUMN_ORIENTATION = "editors-pins-column-orientation";
    EDITORS_PINS_NAME_PLACEHOLDER = "editors-pins-name-placeholder";
    EDITORS_PINS_HIDDEN = "editors-pins-hidden";
    EDITORS_PINS_SHOWN = "editors-pins-shown";
    EDITORS_PIN_TYPE_INPUT = "editors-pin-type-input";
    EDITORS_PIN_TYPE_OUTPUT = "editors-pin-type-output";
    EDITORS_PIN_TYPE_BIDIRECTIONAL = "editors-pin-type-bidirectional";
    EDITORS_PIN_TYPE_THREE_STATABLE = "editors-pin-type-three-statable";
    EDITORS_PIN_TYPE_PASSIVE = "editors-pin-type-passive";
    EDITORS_PIN_TYPE_POWER_INPUT = "editors-pin-type-power-input";
    EDITORS_PIN_TYPE_POWER_OUTPUT = "editors-pin-type-power-output";
    EDITORS_PIN_TYPE_GROUND_REFERENCE = "editors-pin-type-ground-reference";
    EDITORS_PIN_TYPE_OPEN_DRAIN_LOW = "editors-pin-type-open-drain-low";
    EDITORS_PIN_TYPE_OPEN_DRAIN_HIGH = "editors-pin-type-open-drain-high";
    EDITORS_PIN_TYPE_DIFFERENTIAL = "editors-pin-type-differential";
    EDITORS_PIN_TYPE_CLOCK = "editors-pin-type-clock";
    EDITORS_PIN_TYPE_DO_NOT_CONNECT = "editors-pin-type-do-not-connect";
    EDITORS_PIN_TYPE_UNCLASSIFIED = "editors-pin-type-unclassified";
    EDITORS_PIN_ORIENTATION_UP = "editors-pin-orientation-up";
    EDITORS_PIN_ORIENTATION_DOWN = "editors-pin-orientation-down";
    EDITORS_PIN_ORIENTATION_LEFT = "editors-pin-orientation-left";
    EDITORS_PIN_ORIENTATION_RIGHT = "editors-pin-orientation-right";
    EDITORS_SYMBOL_BODY = "editors-symbol-body";
    EDITORS_SYMBOL_BODY_NORMAL = "editors-symbol-body-normal";
    EDITORS_SYMBOL_BODY_ALTERNATE = "editors-symbol-body-alternate";
    EDITORS_SYMBOL_BODY_BOTH = "editors-symbol-body-both";
    EDITORS_SYMBOL_BODY_THIS_ONLY = "editors-symbol-body-this-only";
    EDITORS_SYMBOL_PREVIOUS_PART = "editors-symbol-previous-part";
    EDITORS_SYMBOL_NEXT_PART = "editors-symbol-next-part";
    EDITORS_SYMBOL_ADD_PART = "editors-symbol-add-part";
    EDITORS_SYMBOL_REMOVE_PART = "editors-symbol-remove-part";
    EDITORS_SYMBOL_PART_OF = "editors-symbol-part-of";
    EDITORS_SYMBOL_SAVE = "editors-symbol-save";
    EDITORS_SYMBOL_SAVE_DIRTY = "editors-symbol-save-dirty";
    EDITORS_SKETCH_NONE = "editors-sketch-none";
    EDITORS_SKETCH_NOT_SOLVED = "editors-sketch-not-solved";
    EDITORS_SKETCH_OVER_CONSTRAINED = "editors-sketch-over-constrained";
    EDITORS_SKETCH_UNDER_CONSTRAINED = "editors-sketch-under-constrained";
    EDITORS_SKETCH_FULLY_CONSTRAINED = "editors-sketch-fully-constrained";
}

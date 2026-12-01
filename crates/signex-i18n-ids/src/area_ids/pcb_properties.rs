//! PCB properties, footprint and part-placement ids, split out of `lib.rs` (#2566).

define_ids! {
    PCB_PROPERTIES;
    PCB_PROPERTIES_TITLE = "pcb-properties-title";
    PCB_PROPERTIES_SECTION = "pcb-properties-section";
    PCB_PROPERTIES_SIZE = "pcb-properties-size";
    PCB_PROPERTIES_SIZE_VALUE = "pcb-properties-size-value";
    PCB_PROPERTIES_NO_OUTLINE = "pcb-properties-no-outline";
    PCB_PROPERTIES_THICKNESS = "pcb-properties-thickness";
    PCB_PROPERTIES_SELECTION = "pcb-properties-selection";
    PCB_PROPERTIES_SELECTION_HINT = "pcb-properties-selection-hint";
    PCB_FOOTPRINT_DESIGNATOR = "pcb-footprint-designator";
    PCB_FOOTPRINT_VALUE = "pcb-footprint-value";
    PCB_FOOTPRINT_NO_NAME = "pcb-footprint-no-name";
    PCB_FOOTPRINT_LOCKED = "pcb-footprint-locked";
    PCB_FOOTPRINT_READ_ONLY = "pcb-footprint-read-only";
    PCB_FOOTPRINT_DUPLICATE = "pcb-footprint-duplicate";
    PCB_FOOTPRINT_ENTER_HINT = "pcb-footprint-enter-hint";
    PCB_FOOTPRINT_REFUSED = "pcb-footprint-refused";
    PCB_FOOTPRINT_BOARD_GONE = "pcb-footprint-board-gone";
    PCB_FOOTPRINT_SHARED_NOTICE = "pcb-footprint-shared-notice";
    PCB_PLACE_PART_HINT = "pcb-place-part-hint";
    PCB_PLACE_PART_REFUSED = "pcb-place-part-refused";
    PCB_PLACE_PART_BOARD_GONE = "pcb-place-part-board-gone";
    PCB_PLACE_PART_LAYERS_MISSING = "pcb-place-part-layers-missing";
}

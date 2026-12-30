//! The operands of the board footprint placement edits (#2936) and of the
//! footprint assignment commands (#2937). A footprint, or a part, is named
//! by `id` (a uuid), `designator` or `ids` (a list), exactly one of them.
//! On a board, `ids` takes designators as well as uuids
//! ([`IDS_TAKE_DESIGNATORS`]).

use super::operands::{Operand, OperandKind, optional, required};

/// The board commands whose `ids` names footprints and takes each one by
/// uuid or by designator, mixed in one list, as `designator` names one.
/// The command catalog lists their `ids` with `"designators": true`.
pub const IDS_TAKE_DESIGNATORS: &[&str] = &[
    "set_footprint_position",
    "set_footprint_rotation",
    "set_footprint_side",
    "change_footprint",
    "arrange_in_box",
];

/// Whether the `ids` of `command` takes designators ([`IDS_TAKE_DESIGNATORS`]).
pub fn ids_take_designators(command: &str) -> bool {
    IDS_TAKE_DESIGNATORS.contains(&command)
}

/// The board commands whose `ids` names any board item and takes each one
/// by uuid, by designator (a footprint) or as a pad reference `J1.A6`
/// (#4107). The command catalog lists their `ids` with `"designators":
/// true`, as for [`IDS_TAKE_DESIGNATORS`].
pub const IDS_TAKE_ITEM_REFS: &[&str] = &["measure_board"];

/// Whether the `ids` of `command` takes item references
/// ([`IDS_TAKE_ITEM_REFS`]).
pub fn ids_take_item_refs(command: &str) -> bool {
    IDS_TAKE_ITEM_REFS.contains(&command)
}

/// The commands whose `ids` names objects of a sheet and also takes a text of
/// a part, as `<part uuid>/designator`, `/value` or `/<parameter>` (#2326).
pub const IDS_TAKE_PART_TEXTS: &[&str] = &[
    "align_left",
    "align_right",
    "align_top",
    "align_bottom",
    "align_horizontal_centers",
    "align_vertical_centers",
    "distribute_horizontally",
    "distribute_vertically",
    "align_to_grid",
    "rotate_clockwise",
    "rotate_counterclockwise",
    "rotate_selection",
    "rotate_selection_cw",
    "mirror_x",
    "mirror_y",
    "flip_selected_x",
    "flip_selected_y",
    "bring_to_front",
    "move_to_front",
    "send_to_back",
];

/// Whether the `ids` of `command` takes texts of parts
/// ([`IDS_TAKE_PART_TEXTS`]).
pub fn ids_take_part_texts(command: &str) -> bool {
    IDS_TAKE_PART_TEXTS.contains(&command)
}

/// Whether `command` takes its `document` and `ids` both or not at all
/// (#2326). A call with no operand still acts on the selection, as before
/// they were added, so the catalog lists both as optional; a call that gives
/// any operand names both, and never falls back on the document in view.
pub fn names_its_objects_or_none(command: &str) -> bool {
    command == "flip_selection" || ids_take_part_texts(command)
}

/// `set_footprint_position`: the footprint goes to `at` (`x,y` in mm from
/// the board origin, Y up); with `ids` (uuids or designators), `points`
/// holds one `x,y` per footprint, `;` separated, and the list is one undo
/// step. `corner` (90, 45_start, 45_end or any_angle, as for the route
/// commands; 45_end when left out, #3495) is how the tracks on the moved
/// pads bend, as for the route commands (#2987).
pub const FOOTPRINT_POSITION: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("id", OperandKind::Text),
    optional("designator", OperandKind::Text),
    optional("ids", OperandKind::Targets),
    optional("at", OperandKind::Point),
    optional("points", OperandKind::Text),
    optional("corner", OperandKind::Text),
];
/// `set_footprint_rotation`: each named footprint turned to `degrees`
/// about its own origin, any angle in degrees within ±360 (#3027).
/// `snap=true` rounds it to the board angle step (#3672); left out, or
/// with the step Off, the angle is exact.
pub const FOOTPRINT_ROTATION: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("id", OperandKind::Text),
    optional("designator", OperandKind::Text),
    optional("ids", OperandKind::Targets),
    required("degrees", OperandKind::Turn),
    optional("snap", OperandKind::Bool),
];
/// `set_footprint_side`: each named footprint on `side`, `top` or `bottom`.
pub const FOOTPRINT_SIDE: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("id", OperandKind::Text),
    optional("designator", OperandKind::Text),
    optional("ids", OperandKind::Targets),
    required("side", OperandKind::Text),
];
/// `assign_footprint` on the sheet `document`: the parts named take
/// `footprint`, `<library>:<footprint>` (each by id or name).
pub const FOOTPRINT_CHOICE: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("id", OperandKind::Text),
    optional("designator", OperandKind::Text),
    optional("ids", OperandKind::Targets),
    required("footprint", OperandKind::Text),
];
/// `change_footprint` on the board `document`: the footprints named (`ids`
/// by uuid or designator) take `footprint`, as for [`FOOTPRINT_CHOICE`];
/// `unmatched` is what an old pad no new pad takes over does: `refuse` the
/// swap (the default) or `keep` swapping and list it, as the footprint
/// picker does.
pub const FOOTPRINT_SWAP: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("id", OperandKind::Text),
    optional("designator", OperandKind::Text),
    optional("ids", OperandKind::Targets),
    required("footprint", OperandKind::Text),
    optional("unmatched", OperandKind::Text),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{DocumentKind, Enablement, metadata_for_str};

    /// Each command whose `ids` takes designators is a board command with a
    /// targets `ids`; a sheet command's `ids` does not take them.
    #[test]
    fn the_designator_ids_commands_are_board_commands_with_a_targets_ids() {
        for &id in IDS_TAKE_DESIGNATORS {
            let meta = metadata_for_str(id).unwrap_or_else(|| panic!("{id} is no command"));
            let ids = meta.operands.iter().find(|op| op.name == "ids");
            assert_eq!(ids.map(|op| op.kind), Some(OperandKind::Targets), "{id}");
            assert_eq!(
                meta.enable,
                Enablement::RequiresDocument(DocumentKind::Pcb),
                "{id}"
            );
        }
        assert!(!ids_take_designators("assign_footprint"));
        assert!(!ids_take_designators("lock_board_items"));
    }

    /// #4107: each command whose `ids` takes item references has a targets
    /// `ids` and a required board `document`, and takes no designator list
    /// of footprints as well.
    #[test]
    fn the_item_ref_ids_commands_have_a_targets_ids_and_a_document() {
        for &id in IDS_TAKE_ITEM_REFS {
            let meta = metadata_for_str(id).unwrap_or_else(|| panic!("{id} is no command"));
            let ids = meta.operands.iter().find(|op| op.name == "ids");
            assert_eq!(ids.map(|op| op.kind), Some(OperandKind::Targets), "{id}");
            let document = meta.operands.iter().find(|op| op.name == "document");
            assert!(document.is_some_and(|op| op.required), "{id}");
            assert!(!ids_take_designators(id), "{id}");
        }
        for &id in IDS_TAKE_PART_TEXTS {
            let meta = metadata_for_str(id).unwrap_or_else(|| panic!("{id} is no command"));
            let ids = meta.operands.iter().find(|op| op.name == "ids");
            assert_eq!(ids.map(|op| op.kind), Some(OperandKind::Targets), "{id}");
            assert!(!ids_take_designators(id) && !ids_take_item_refs(id), "{id}");
        }
        assert!(ids_take_item_refs("measure_board"));
        assert!(!ids_take_item_refs("lock_board_items"));
    }
}

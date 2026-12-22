//! `join_group` (#4166): a board edit of a command client may name the undo
//! group an earlier board command of the same client answered, and its
//! steps join that group, so one Undo or `revert` takes the whole job back.
//! The operand is shared by every command of [`JOINS_UNDO_GROUP`] rather
//! than written into each one's table; the rules are in
//! `docs/AGENT_EDITS.md`, "Joining an undo group".

use super::operands::{Operand, OperandKind, optional};

/// The board commands that take [`JOIN_GROUP`]: each lands its edit as
/// steps of the one board it names and of no other history, so its steps
/// can join a group of that board. Commands that also edit sheets or the
/// net-class history are not here.
pub const JOINS_UNDO_GROUP: &[&str] = &[
    "place_board_route",
    "place_board_track",
    "place_board_via",
    "place_board_diff_pair",
    "place_board_quick_route",
    "place_board_multi_route",
    "route_net",
    "place_board_room",
    "set_board_room",
    "create_rooms_from_sheets",
    "arrange_in_room",
    "auto_place",
    "arrange_in_box",
    "place_board_polygon_pour",
    "place_board_fill",
    "place_board_region",
    "place_board_keepout",
    "place_board_pour_cutout",
    "repour_all",
    "set_pour_properties",
    "lock_board_items",
    "unlock_board_items",
    "set_board_outline",
    "set_footprint_position",
    "set_footprint_rotation",
];

/// The operand: the whole number a board command answered as `group`.
pub const JOIN_GROUP: Operand = optional("join_group", OperandKind::Text);

/// Whether `command` takes [`JOIN_GROUP`] ([`JOINS_UNDO_GROUP`]).
pub fn takes_join_group(command: &str) -> bool {
    JOINS_UNDO_GROUP.contains(&command)
}

/// The `code` a refusal answers with when a join is refused, a joined
/// command could not fold into its group, or a revert meets a group the
/// undo depth trimmed: what a command client matches on.
pub mod join_codes {
    /// The request is not a command client's (the window, a headless run).
    pub const JOIN_NEEDS_CLIENT: &str = "join_needs_client";
    /// `join_group` is not a whole number.
    pub const JOIN_BAD_GROUP: &str = "join_bad_group";
    /// The group is not a step a command client made in this session.
    pub const JOIN_UNKNOWN_GROUP: &str = "join_unknown_group";
    /// Another command client made the group.
    pub const JOIN_OTHER_CLIENT: &str = "join_other_client";
    /// `document` is not an open board.
    pub const JOIN_NOT_A_BOARD: &str = "join_not_a_board";
    /// The board's tab is closed, its edits kept for saving.
    pub const JOIN_BOARD_CLOSED: &str = "join_board_closed";
    /// A sheet or another board holds steps of the group.
    pub const JOIN_OTHER_DOCUMENT: &str = "join_other_document";
    /// The person undid the group.
    pub const JOIN_GROUP_UNDONE: &str = "join_group_undone";
    /// The board's history no longer holds the group.
    pub const JOIN_GROUP_GONE: &str = "join_group_gone";
    /// The undo depth took older steps of the group and kept newer ones.
    pub const JOIN_GROUP_TRIMMED: &str = "join_group_trimmed";
    /// A later step sits on the group.
    pub const JOIN_NOT_NEWEST: &str = "join_not_newest";
    /// The board has a step the person can redo, which a join would drop.
    pub const JOIN_WOULD_DROP_REDO: &str = "join_would_drop_redo";
    /// The joined command landed and the board refused to fold its steps
    /// into the group; they were taken back.
    pub const JOIN_NOT_FOLDED: &str = "join_not_folded";
    /// `revert` of a group the undo depth trimmed: it cannot go back whole.
    pub const GROUP_TRIMMED: &str = "group_trimmed";

    /// Every code above.
    pub const ALL: &[&str] = &[
        JOIN_NEEDS_CLIENT,
        JOIN_BAD_GROUP,
        JOIN_UNKNOWN_GROUP,
        JOIN_OTHER_CLIENT,
        JOIN_NOT_A_BOARD,
        JOIN_BOARD_CLOSED,
        JOIN_OTHER_DOCUMENT,
        JOIN_GROUP_UNDONE,
        JOIN_GROUP_GONE,
        JOIN_GROUP_TRIMMED,
        JOIN_NOT_NEWEST,
        JOIN_WOULD_DROP_REDO,
        JOIN_NOT_FOLDED,
        GROUP_TRIMMED,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{CommandFlags, metadata_for_str};

    /// Every command that takes `join_group` is a catalog command that edits
    /// a board, takes a `document`, and has no `join_group` of its own.
    #[test]
    fn every_joining_command_edits_a_board_it_names() {
        for id in JOINS_UNDO_GROUP {
            let meta = metadata_for_str(id).unwrap_or_else(|| panic!("{id} is no command"));
            assert_eq!(meta.flags, CommandFlags::MUTATES, "{id}");
            let named = |name: &str| meta.operands.iter().any(|op| op.name == name);
            assert!(named("document"), "{id}");
            assert!(!named(JOIN_GROUP.name), "{id}");
        }
        assert!(takes_join_group("place_board_route"));
        assert!(!takes_join_group("add_net_class"), "the net-class history");
        assert!(!takes_join_group("swap_pins"), "edits sheets too");
    }

    /// Every refusal code is a distinct snake_case word a client can match.
    #[test]
    fn the_join_codes_are_distinct_snake_case_words() {
        let mut seen = std::collections::BTreeSet::new();
        for code in join_codes::ALL {
            let word = code.chars().all(|c| c.is_ascii_lowercase() || c == '_');
            assert!(word && !code.is_empty(), "{code}");
            assert!(seen.insert(*code), "{code} twice");
        }
        assert_eq!(seen.len(), 14);
    }
}

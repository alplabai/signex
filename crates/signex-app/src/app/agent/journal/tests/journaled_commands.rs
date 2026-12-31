//! Which agent commands the edit journal records (#2253): those that change a
//! document, or what is on disk or open.

use super::super::record::changes_documents;
use crate::command::catalog::{
    CommandFlags, CommandMetadata, InstalledCatalog, all_metadata, built_in_rows,
};
use crate::keymap::AppCommandId;

fn journaled(id: &str) -> bool {
    changes_documents(built_in_rows(), &AppCommandId::new(id).unwrap())
}

/// A row only the app's own registry holds is journaled by its flag.
#[test]
fn an_edit_installed_only_at_construction_is_journaled() {
    static ROW: CommandMetadata = CommandMetadata {
        id: "edits_a_sheet",
        flags: CommandFlags {
            mutates_doc: true,
            ..CommandFlags::RUNS_HEADLESS
        },
        ..CommandMetadata::DEFAULT
    };
    assert!(!journaled("edits_a_sheet"));
    let rows = all_metadata().chain([&ROW]);
    let catalog = InstalledCatalog::new(rows).expect("each id once");
    let command = AppCommandId::new("edits_a_sheet").expect("a valid id");
    assert!(changes_documents(&catalog, &command));
}

/// #2506: Repour All clears `unfilled` on the board's pours as an undo step,
/// so an agent's run of it is journaled like any other board edit.
#[test]
fn repour_all_is_journaled_as_a_board_edit() {
    assert!(journaled("repour_all"));
    assert!(journaled("reset_board_origin"));
    assert!(!journaled("read_document"));
}

//! Row 22 of the ADR-0006 command inventory (`on_edit_target`,
//! `placement_operands.rs`): the two routes of a placement run from operands,
//! each on its own, pinned as trunk does them today. With a `document`
//! operand the run is made on that sheet for its length (`on_edit_target`);
//! without one it acts on the edit target, which is the active sheet, and
//! `on_edit_target` is not called. The sheet is never inferred from the tab
//! that is shown on the route that names one.

use signex_engine::DocumentPatch;

use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::command::queries::tests::{app_with, path};
use crate::app::handlers::editing_commands::net_color_driver as colours;
use crate::keymap::AppCommandId;

fn run(app: &mut Signex, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new("place_junction").expect("a valid id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

/// Two clean sheets, a the one shown.
fn a_shown_b_open() -> Signex {
    let mut app = app_with(&[("a.snxsch", 100), ("b.snxsch", 101)]);
    colours::activate(&mut app, &path("a.snxsch"));
    app
}

fn junctions(app: &Signex, file: &str) -> usize {
    app.document_state.engines[&path(file)]
        .document()
        .junctions
        .len()
}

fn dirty(app: &Signex, file: &str) -> bool {
    app.document_state.is_document_dirty(&path(file))
}

fn undoable(app: &Signex, file: &str) -> bool {
    app.document_state.engines[&path(file)].can_undo()
}

/// Pins inventory row 22, `on_edit_target`, route 1 (`run_on_document`):
/// `document` names b while a is shown. The placement, its undo step and the
/// dirty mark land on b; a is untouched and stays the active sheet; the edit
/// target and the owed repaint are put back.
#[test]
fn a_placement_naming_a_document_lands_on_that_sheet_and_not_the_shown_one() {
    let mut app = a_shown_b_open();
    let before = (junctions(&app, "a.snxsch"), junctions(&app, "b.snxsch"));
    let operands = [
        format!("document={}", path("b.snxsch").display()),
        "at=50.8,50.8".to_string(),
    ];

    assert_eq!(run(&mut app, &operands), CommandOutcome::Ran);

    assert_eq!(junctions(&app, "b.snxsch"), before.1 + 1);
    assert_eq!(junctions(&app, "a.snxsch"), before.0);
    assert!(undoable(&app, "b.snxsch"));
    assert!(!undoable(&app, "a.snxsch"));
    assert!(dirty(&app, "b.snxsch"));
    assert!(!dirty(&app, "a.snxsch"));
    assert_eq!(app.document_state.active_path, Some(path("a.snxsch")));
    assert!(app.document_state.agent_edits.target.is_none());
    assert_eq!(app.document_state.agent_edits.owed, DocumentPatch::NONE);
}

/// Pins inventory row 22, `on_edit_target`, route 2 (`run_edit` without
/// `document`, which never reaches `on_edit_target`): the placement acts on
/// the edit target, the shown sheet a, with b open and untouched.
#[test]
fn a_placement_without_a_document_lands_on_the_edit_target() {
    let mut app = a_shown_b_open();
    let before = (junctions(&app, "a.snxsch"), junctions(&app, "b.snxsch"));
    let operands = ["at=50.8,50.8".to_string()];

    assert_eq!(run(&mut app, &operands), CommandOutcome::Ran);

    assert_eq!(junctions(&app, "a.snxsch"), before.0 + 1);
    assert_eq!(junctions(&app, "b.snxsch"), before.1);
    assert!(undoable(&app, "a.snxsch"));
    assert!(!undoable(&app, "b.snxsch"));
    assert!(dirty(&app, "a.snxsch"));
    assert!(!dirty(&app, "b.snxsch"));
    assert!(app.document_state.agent_edits.target.is_none());
    assert_eq!(app.document_state.agent_edits.owed, DocumentPatch::NONE);
}

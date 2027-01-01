//! Row 22 of the ADR-0006 command inventory (`on_edit_target`,
//! `placement_operands.rs`): the two routes of a placement run from operands,
//! each on its own, pinned as trunk does them today. With a `document`
//! operand the run is made on that sheet for its length (`on_edit_target`);
//! without one it acts on the edit target, which is the active sheet, and
//! `on_edit_target` is not called. The sheet is never inferred from the tab
//! that is shown on the route that names one.

use serde_json::json;
use signex_engine::DocumentPatch;
use signex_i18n::RenderTranslatable;

use super::{CommandArgs, CommandOutcome};
use crate::app::command::queries::tests::{app_with, path};
use crate::app::handlers::editing_commands::net_color_driver as colours;
use crate::app::{Signex, TabInfo, TabKind};
use crate::keymap::AppCommandId;

fn run(app: &mut Signex, operands: &[String]) -> CommandOutcome {
    run_id(app, "place_junction", operands)
}

fn run_id(app: &mut Signex, id: &str, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a valid id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

/// An edit list on `file` that places one junction.
fn run_list(app: &mut Signex, file: &str) -> CommandOutcome {
    let revision = app.document_state.engines[&path(file)].revision();
    let edits = json!([{"id": "place_junction", "args": {"at": [50.8, 50.8]}}]);
    let operands = [
        format!("document={}", path(file).display()),
        format!("expect_revision={revision}"),
        format!("edits={edits}"),
    ];
    run_id(app, "apply_edits", &operands)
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

/// An edit list runs on the sheet it names, and one after the person turned
/// to that sheet runs on its own again. The view stays where it is.
#[test]
fn an_edit_list_runs_on_its_own_sheet_before_and_after_the_view_changed() {
    let mut app = a_shown_b_open();
    for (in_view, listed) in [("a.snxsch", "b.snxsch"), ("b.snxsch", "a.snxsch")] {
        colours::activate(&mut app, &path(in_view));
        let before = (junctions(&app, listed), junctions(&app, in_view));

        let outcome = run_list(&mut app, listed);

        assert!(
            matches!(&outcome, CommandOutcome::Answered(answer) if answer["changed"] == true),
            "{listed}: {outcome:?}"
        );
        assert_eq!(junctions(&app, listed), before.0 + 1, "{listed}");
        assert_eq!(junctions(&app, in_view), before.1, "{in_view} in view");
        let docs = &app.document_state;
        assert_eq!(docs.active_path, Some(path(in_view)), "no switch");
        assert!(docs.agent_edits.target.is_none(), "target put back");
    }
}

/// With a board in view there is no sheet an edit without a `document` could
/// go to: it is refused, and no sheet open behind the board changes.
#[test]
fn an_edit_without_a_document_and_without_a_sheet_in_view_changes_nothing() {
    let mut app = a_shown_b_open();
    let docs = &mut app.document_state;
    docs.tabs.push(TabInfo {
        title: "board".to_string(),
        path: path("board.snxpcb"),
        project_id: None,
        kind: TabKind::Pcb,
    });
    docs.active_tab = docs.tabs.len() - 1;
    docs.active_path = None;
    let state = |app: &Signex| {
        ["a.snxsch", "b.snxsch"].map(|file| {
            let revision = app.document_state.engines[&path(file)].revision();
            (revision, undoable(app, file), dirty(app, file))
        })
    };
    let before = state(&app);

    let outcome = run(&mut app, &["at=50.8,50.8".to_string()]);

    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("not refused: {outcome:?}");
    };
    assert_eq!(reason.render_en_us(), "No schematic is open");
    assert_eq!(state(&app), before);
}

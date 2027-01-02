//! A handler of the core plans on a right for its own command, given by the
//! admission that is installed, or on a copy of its own sheet.

use std::path::PathBuf;

use signex_commands::AppCommandId;
use signex_commands::admission::{RuleId, unrestricted};
use signex_i18n::RenderTranslatable as _;

use super::{CoreHandler, WRITES_ANOTHER_SHEET};
use crate::app::Signex;
use crate::app::command::queries::tests::{app_with, path};
use crate::app::command::{asked_right, request::admission_refusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::core::ports::admission::Admission;
use crate::app::state::DocumentState;
use crate::app::state::commands::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan,
};

const SHEET: &str = "a.snxsch";
const OTHER: &str = "b.snxsch";
const EDIT: &str = "delete_selection";

fn id(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a catalog id")
}

fn call(app: &Signex) -> CommandCall {
    app.call_context(Err("no document named".to_string()))
}

fn edit_of(sheet: PathBuf) -> Result<CommandPlan, PlanRefusal> {
    Ok(CommandPlan::Sheet(SheetPlan {
        sheet,
        commands: Vec::new(),
        answer: SheetAnswer::Ran,
        shown: RunShown::COMMAND,
        asked: AskedAs::Operands,
        notices: Vec::new(),
    }))
}

fn edits_its_sheet(
    _: &DocumentState,
    _: &CommandCall,
    _: &OperandValues,
) -> Result<CommandPlan, PlanRefusal> {
    edit_of(path(SHEET))
}

fn edits_another_sheet(
    _: &DocumentState,
    _: &CommandCall,
    _: &OperandValues,
) -> Result<CommandPlan, PlanRefusal> {
    edit_of(path(OTHER))
}

/// Writes no document: it only takes a canvas preview away.
fn writes_nothing(
    _: &DocumentState,
    _: &CommandCall,
    _: &OperandValues,
) -> Result<CommandPlan, PlanRefusal> {
    Ok(CommandPlan::ClearPreview(path(SHEET)))
}

/// Refused as admission refuses `command` by `default-deny`.
fn assert_no_right(planned: Result<CommandPlan, PlanRefusal>, command: &str) {
    let Err(PlanRefusal::Named(reason)) = planned else {
        panic!("not refused: {planned:?}");
    };
    let words = admission_refusal(&id(command), RuleId::DefaultDeny).render_en_us();
    assert_eq!(reason.render_en_us(), words);
}

/// A command that writes no document needs its right as an edit does.
#[test]
fn a_right_plans_its_own_command_and_no_other() {
    let app = app_with(&[(SHEET, 100)]);
    let docs = &app.document_state;
    let right = asked_right(&app, &id(EDIT)).expect("the person may run it");
    let (call, operands) = (call(&app), OperandValues::default());
    for plan in [edits_its_sheet, writes_nothing] {
        let handler = CoreHandler::new(plan);

        let own = handler.plan(&right, docs, &id(EDIT), &call, &operands);
        let another = handler.plan(&right, docs, &id("rotate_selection"), &call, &operands);

        assert!(own.is_ok(), "{own:?}");
        assert_no_right(another, "rotate_selection");
    }
}

/// Two admissions with the same members are still two.
#[test]
fn a_right_of_another_admission_plans_nothing() {
    let mut app = app_with(&[(SHEET, 100)]);
    let right = asked_right(&app, &id(EDIT)).expect("the person may run it");
    app.document_state.admission = Admission::desktop(unrestricted().0).0;

    let planned = CoreHandler::new(edits_its_sheet).plan(
        &right,
        &app.document_state,
        &id(EDIT),
        &call(&app),
        &OperandValues::default(),
    );

    assert_no_right(planned, EDIT);
}

/// On a copy only an edit of that sheet is planned. Another sheet's edit, and
/// a plan that is no edit of a sheet, are refused in the list's words.
#[test]
fn a_copy_plans_only_edits_of_its_own_sheet() {
    let mut app = app_with(&[(SHEET, 100), (OTHER, 200)]);
    let copy = app.document_state.start_copy_run(&path(SHEET));
    let copy = copy.expect("a copy");
    let (call, operands) = (call(&app), OperandValues::default());
    let docs = &app.document_state;

    let own = CoreHandler::new(edits_its_sheet).plan_on_copy(&copy, docs, &call, &operands);
    assert!(own.is_ok(), "{own:?}");
    for plan in [edits_another_sheet, writes_nothing] {
        let refused = CoreHandler::new(plan).plan_on_copy(&copy, docs, &call, &operands);
        let Err(PlanRefusal::Text(why)) = refused else {
            panic!("not refused: {refused:?}");
        };
        assert_eq!(why, WRITES_ANOTHER_SHEET);
    }

    assert!(app.document_state.finish_copy_run(copy).is_some());
}

//! A copy run keeps the real sheet aside and puts it back, and takes only
//! edits of its own sheet.

use std::path::PathBuf;

use signex_engine::Engine;
use signex_i18n::{Translatable, ids};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::queries::tests::{app_with, path, sheet, uid};
use crate::app::state::commands::{AskedAs, CommandPlan, RunShown, SheetAnswer, SheetPlan};

const SHEET: &str = "a.snxsch";
const REAL: u128 = 100;
const EDITED: u128 = 200;

fn sheet_id(app: &Signex) -> Uuid {
    app.document_state.engines[&path(SHEET)].document().uuid
}

fn edit_of(sheet: PathBuf) -> SheetPlan {
    SheetPlan {
        sheet,
        commands: Vec::new(),
        answer: SheetAnswer::Ran,
        shown: RunShown::COMMAND,
        asked: AskedAs::Operands,
        notices: Vec::new(),
    }
}

#[test]
fn what_a_run_does_to_the_copy_never_reaches_the_real_sheet() {
    let mut app = app_with(&[(SHEET, REAL)]);
    let at = path(SHEET);
    let revision = app.document_state.engines[&at].revision();
    let run = app.document_state.start_copy_run(&at).expect("a copy");
    assert_eq!(sheet_id(&app), uid(REAL), "the copy holds the same sheet");

    let edited = Engine::new_with_path(sheet(EDITED), Some(at.clone())).expect("an engine");
    app.document_state.engines.insert(at.clone(), edited);
    let copy = app.document_state.finish_copy_run(run).expect("the copy");

    assert_eq!(copy.document().uuid, uid(EDITED), "the run's result");
    assert_eq!(sheet_id(&app), uid(REAL), "the real sheet is back");
    assert_eq!(app.document_state.engines[&at].revision(), revision);
}

#[test]
fn a_sheet_that_is_not_open_gets_no_copy() {
    let mut app = app_with(&[(SHEET, REAL)]);

    let refused = app.document_state.start_copy_run(&path("b.snxsch")).err();

    assert!(refused.is_some_and(|why| why.contains("is not loaded")));
    assert_eq!(app.document_state.engines.len(), 1);
}

#[test]
fn a_copy_run_takes_only_edits_of_its_own_sheet() {
    let mut app = app_with(&[(SHEET, REAL)]);
    let at = path(SHEET);
    let run = app.document_state.start_copy_run(&at).expect("a copy");

    assert!(run.takes(&CommandPlan::Sheet(edit_of(at.clone()))));
    assert!(run.takes(&CommandPlan::SheetSaidAs {
        plan: edit_of(at.clone()),
        refused_as: Translatable::new(ids::NOTICE_NOT_AVAILABLE),
    }));
    assert!(!run.takes(&CommandPlan::Sheet(edit_of(path("b.snxsch")))));
    assert!(!run.takes(&CommandPlan::ClearPreview(at)));
    assert!(app.document_state.finish_copy_run(run).is_some());
}

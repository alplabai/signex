//! #3458: the Annotate dialog's sheet prefix fields. Typing is a draft that
//! holds Accept Changes back; Enter checks it and stores it as one General
//! undo step; a refused prefix stores nothing and says why.

use std::path::PathBuf;

use signex_types::designator::{NumberingScheme, SheetPrefixProblem};

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{AnnotateMsg, Message, Signex};

fn annotate(app: &mut Signex, msg: AnnotateMsg) {
    let _ = app.update(Message::Annotate(msg));
}

/// A project of `top.snxsch` and `power.snxsch` under the sheet prefix
/// scheme, and the path of `power.snxsch`.
fn prefix_app() -> (Signex, PathBuf) {
    let dir = std::env::temp_dir().join(format!("signex-annot-prefix-{}", uuid::Uuid::now_v7()));
    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch", "power.snxsch"]);
    app.document_state.projects[0]
        .data
        .set_annotate_numbering(NumberingScheme::SheetPrefix);
    (app, dir.join("power.snxsch"))
}

fn type_prefix(app: &mut Signex, path: &std::path::Path, text: &str) {
    annotate(
        app,
        AnnotateMsg::SheetPrefixEdited {
            path: path.to_path_buf(),
            text: text.into(),
        },
    );
}

fn stored(app: &Signex) -> Option<String> {
    app.document_state.projects[0]
        .data
        .sheet_prefix("power.snxsch")
}

#[test]
fn enter_stores_a_typed_prefix_as_one_undo_step() {
    let (mut app, power) = prefix_app();
    let id = app.document_state.projects[0].id;
    type_prefix(&mut app, &power, "pwr");
    assert_eq!(stored(&app), None, "typing alone stores nothing");
    assert!(app.annotate_prefix_drafts_pending());
    annotate(&mut app, AnnotateMsg::SheetPrefixSubmitted(power.clone()));
    assert_eq!(stored(&app).as_deref(), Some("PWR"));
    assert!(!app.annotate_prefix_drafts_pending());
    assert!(app.ui_state.annotate_session.prefix_drafts.is_empty());
    assert!(app.step_project_tab_history(id, true));
    assert_eq!(stored(&app), None);
}

#[test]
fn a_refused_prefix_stores_nothing_and_says_why() {
    let (mut app, power) = prefix_app();
    type_prefix(&mut app, &power, "2nd");
    annotate(&mut app, AnnotateMsg::SheetPrefixSubmitted(power.clone()));
    assert_eq!(stored(&app), None);
    assert_eq!(
        app.ui_state.annotate_session.prefix_problem,
        Some((power.clone(), SheetPrefixProblem::NoLeadingLetter))
    );
    assert!(app.annotate_prefix_drafts_pending());
    // Typing again clears the refusal.
    type_prefix(&mut app, &power, "PWR");
    assert_eq!(app.ui_state.annotate_session.prefix_problem, None);
}

/// A field typed back to the stored prefix holds nothing back.
#[test]
fn a_draft_equal_to_the_stored_prefix_is_not_pending() {
    let (mut app, power) = prefix_app();
    type_prefix(&mut app, &power, "PWR");
    annotate(&mut app, AnnotateMsg::SheetPrefixSubmitted(power.clone()));
    type_prefix(&mut app, &power, "pwr_");
    assert!(!app.annotate_prefix_drafts_pending());
}

/// Under another scheme Enter stores nothing.
#[test]
fn enter_under_another_scheme_stores_nothing() {
    let (mut app, power) = prefix_app();
    app.document_state.projects[0]
        .data
        .set_annotate_numbering(NumberingScheme::Continuous);
    type_prefix(&mut app, &power, "PWR");
    annotate(&mut app, AnnotateMsg::SheetPrefixSubmitted(power));
    assert_eq!(stored(&app), None);
    assert!(!app.annotate_prefix_drafts_pending());
}

/// Closing the dialog drops what was typed and not applied.
#[test]
fn closing_the_dialog_drops_the_drafts() {
    let (mut app, power) = prefix_app();
    annotate(&mut app, AnnotateMsg::OpenDialog);
    type_prefix(&mut app, &power, "PWR");
    annotate(&mut app, AnnotateMsg::CloseDialog);
    assert!(app.ui_state.annotate_session.prefix_drafts.is_empty());
    assert_eq!(stored(&app), None);
}

/// A sheet outside the project folder gets no prefix: Enter stores nothing,
/// and never an absolute path.
#[test]
fn a_sheet_outside_the_project_folder_gets_no_prefix() {
    let (mut app, _power) = prefix_app();
    let outside = PathBuf::from("/elsewhere/loose.snxsch");
    type_prefix(&mut app, &outside, "PWR");
    annotate(&mut app, AnnotateMsg::SheetPrefixSubmitted(outside));
    let data = &app.document_state.projects[0].data;
    assert!(
        data.annotation
            .as_ref()
            .is_none_or(|settings| settings.sheet_prefixes.is_empty()),
        "{:?}",
        data.annotation
    );
}

/// The Run handler itself, and Reset & Renumber, refuse while a typed
/// prefix waits for Enter: nothing starts.
#[test]
fn a_run_and_a_reset_refuse_while_a_prefix_is_typed() {
    let (mut app, power) = prefix_app();
    type_prefix(&mut app, &power, "PWR");
    assert!(app.annotate_prefix_drafts_pending());
    annotate(
        &mut app,
        AnnotateMsg::Run(signex_engine::AnnotateMode::Incremental),
    );
    assert!(!app.ui_state.annotate_runs.is_running());
    annotate(
        &mut app,
        AnnotateMsg::ResetPressed(signex_engine::AnnotateMode::ResetAndRenumber),
    );
    assert!(!app.ui_state.annotate_reset_confirm, "no confirm opens");
    annotate(
        &mut app,
        AnnotateMsg::Run(signex_engine::AnnotateMode::ResetAndRenumber),
    );
    assert!(!app.ui_state.annotate_runs.is_running());
}

/// #3458 item 5: a renamed or moved sheet's prefix follows it to its new
/// key, matched under the project's case rule; a move out of the project
/// folder keeps the stored entry as it was.
#[test]
fn a_renamed_sheet_keeps_its_prefix() {
    use crate::app::state::sheet_prefixes::rekey_sheet_prefix;
    let (mut app, power) = prefix_app();
    let dir = power.parent().unwrap().to_path_buf();
    let project = &mut app.document_state.projects[0];
    let fold = project.case_fold;
    project
        .data
        .set_sheet_prefix("power.snxsch", "PWR")
        .unwrap();
    let moved = dir.join("sub").join("supply.snxsch");
    assert!(rekey_sheet_prefix(
        &mut project.data,
        &dir,
        fold,
        &power,
        &moved
    ));
    assert_eq!(project.data.sheet_prefix("power.snxsch"), None);
    assert_eq!(
        project.data.sheet_prefix("sub/supply.snxsch").as_deref(),
        Some("PWR")
    );
    assert!(!rekey_sheet_prefix(
        &mut project.data,
        &dir,
        fold,
        &power,
        &moved
    ));
    let outside = PathBuf::from("/elsewhere/supply.snxsch");
    assert!(!rekey_sheet_prefix(
        &mut project.data,
        &dir,
        fold,
        &moved,
        &outside
    ));
    assert_eq!(
        project.data.sheet_prefix("sub/supply.snxsch").as_deref(),
        Some("PWR")
    );
}

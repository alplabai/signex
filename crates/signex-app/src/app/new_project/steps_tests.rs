//! #3073: the steps installed extensions add to New Project are shown in
//! install order after the dialog's own page, each can be skipped, and
//! Create writes what they chose into the project. With no extension the
//! dialog creates from its own page, as before.
//!
//! #3889: a step with a visibility hook is skipped by Next and Back while
//! the hook hides it and is not counted, the hook is asked again when the
//! draft changes, and the steps' extensions are told when the flow is
//! cancelled or creates the project.

use serde_json::json;

use super::{ExtensionStepMsg, NewProjectMsg};
use crate::app::{Message, Signex};
use crate::extension::points::NewProjectClosed;
use crate::extension::test_project_data::{SHOWN_NAME, gated_planners, planners};
use crate::menu_bar::MenuMessage;
use crate::task_driver::TaskDriver;

fn settle(app: &mut Signex, msg: Message) {
    let task = app.update(msg);
    TaskDriver::new().settle(app, task).expect("settled");
}

fn dialog(app: &mut Signex, msg: NewProjectMsg) {
    settle(app, Message::from(msg));
}

fn step(app: &mut Signex, msg: ExtensionStepMsg) {
    dialog(app, NewProjectMsg::Step(msg));
}

/// The dialog open on a clear target named `name` in `dir`.
fn open(app: &mut Signex, dir: &std::path::Path, name: &str) {
    settle(app, Message::Menu(MenuMessage::NewProject));
    dialog(
        app,
        NewProjectMsg::LocationEdited(dir.display().to_string()),
    );
    dialog(app, NewProjectMsg::NameEdited(name.into()));
}

fn page(app: &Signex) -> usize {
    app.ui_state.new_project.as_ref().expect("open").steps.page
}

fn edit(app: &mut Signex, extension: &str) {
    step(
        app,
        ExtensionStepMsg::ValueEdited {
            extension: extension.into(),
            value: json!({ "from": extension }),
        },
    );
}

fn written(dir: &std::path::Path, name: &str) -> signex_types::project::ProjectData {
    let path = dir.join(name).join(format!("{name}.snxprj"));
    signex_types::project::parse_project(&path).expect("project written")
}

#[test]
fn with_no_extension_enter_creates_from_the_dialog_s_own_page() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, _t) = Signex::new();
    open(&mut app, tmp.path(), "Plain");
    assert_eq!(app.new_project_pages(), 1);
    assert!(!app.new_project_has_next_page());
    dialog(&mut app, NewProjectMsg::SubmitRequested);
    assert!(app.ui_state.new_project.is_none(), "created");
    assert!(written(tmp.path(), "Plain").extensions.is_empty());
}

#[test]
fn the_steps_follow_in_order_and_create_writes_what_they_chose() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, _t) = Signex::new();
    let mut app = app.with_extensions(planners());
    open(&mut app, tmp.path(), "Stepped");
    assert_eq!(app.new_project_pages(), 3);
    assert!(app.new_project_has_next_page());

    // Enter on the dialog's own page is Next, not Create.
    dialog(&mut app, NewProjectMsg::SubmitRequested);
    assert_eq!(page(&app), 1, "the first extension's step");
    edit(&mut app, "first");
    step(&mut app, ExtensionStepMsg::NextRequested);
    assert_eq!(page(&app), 2, "the second extension's step");
    edit(&mut app, "second");
    // Back keeps what a step chose.
    step(&mut app, ExtensionStepMsg::BackRequested);
    assert_eq!(page(&app), 1);
    step(&mut app, ExtensionStepMsg::NextRequested);
    assert!(!app.new_project_has_next_page(), "the last page creates");
    dialog(&mut app, NewProjectMsg::SubmitRequested);
    assert!(app.ui_state.new_project.is_none(), "created");

    let data = written(tmp.path(), "Stepped");
    assert_eq!(
        data.extensions.value("first"),
        Some(json!({"from": "first"}))
    );
    assert_eq!(
        data.extensions.value("second"),
        Some(json!({"from": "second"}))
    );
}

#[test]
fn a_skipped_step_drops_its_edits_and_moves_on() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, _t) = Signex::new();
    let mut app = app.with_extensions(planners());
    open(&mut app, tmp.path(), "Skipped");
    step(&mut app, ExtensionStepMsg::NextRequested);
    edit(&mut app, "first");
    step(&mut app, ExtensionStepMsg::Skipped);
    assert_eq!(page(&app), 2, "Skip moves on");
    let values = &app.ui_state.new_project.as_ref().unwrap().steps.values;
    assert!(
        !values.contains_key("first"),
        "the skipped step's edit is dropped"
    );
    // Skip on the last step creates.
    edit(&mut app, "second");
    step(&mut app, ExtensionStepMsg::Skipped);
    assert!(app.ui_state.new_project.is_none(), "created");
    assert!(written(tmp.path(), "Skipped").extensions.is_empty());
}

/// Next on the dialog's own page waits for what Create waits for.
#[test]
fn next_waits_for_a_project_that_can_be_created() {
    let (app, _t) = Signex::new();
    let mut app = app.with_extensions(planners());
    settle(&mut app, Message::Menu(MenuMessage::NewProject));
    dialog(&mut app, NewProjectMsg::NameEdited(String::new()));
    step(&mut app, ExtensionStepMsg::NextRequested);
    assert_eq!(page(&app), 0);
}

/// A Skip that cannot move on keeps the step's restore point, so a later
/// Skip still drops edits made after it.
#[test]
fn a_skip_that_cannot_move_on_keeps_the_restore_point() {
    use super::{TargetProblem, TargetStatus};
    let tmp = tempfile::tempdir().unwrap();
    let (app, _t) = Signex::new();
    let mut app = app.with_extensions(planners());
    open(&mut app, tmp.path(), "Refused");
    step(&mut app, ExtensionStepMsg::NextRequested);
    assert_eq!(page(&app), 1);
    edit(&mut app, "first");

    // The target turns bad while the step is shown, as a late check would.
    let set_target = |app: &mut Signex, target: TargetStatus| {
        app.ui_state.new_project.as_mut().expect("open").target = target;
    };
    set_target(
        &mut app,
        TargetStatus::Problem(TargetProblem::LocationMissing),
    );
    step(&mut app, ExtensionStepMsg::Skipped);
    assert_eq!(page(&app), 1, "Skip cannot move on");

    edit(&mut app, "first");
    set_target(&mut app, TargetStatus::Clear);
    step(&mut app, ExtensionStepMsg::Skipped);
    assert_eq!(page(&app), 2, "Skip moves on");
    let values = &app.ui_state.new_project.as_ref().unwrap().steps.values;
    assert!(
        !values.contains_key("first"),
        "the edit made after the refused Skip is dropped too"
    );
}

/// The dialog open on `name` with `first`, `gated` and `second` installed.
fn gated(
    dir: &std::path::Path,
    name: &str,
) -> (Signex, crate::extension::test_project_data::Closings) {
    let (app, _t) = Signex::new();
    let (host, closings) = gated_planners();
    let mut app = app.with_extensions(host);
    open(&mut app, dir, name);
    (app, closings)
}

#[test]
fn a_hidden_step_is_skipped_by_next_and_back_and_not_counted() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, _closings) = gated(tmp.path(), "Plain");
    assert_eq!(app.new_project_pages(), 3, "the hidden step is not counted");
    step(&mut app, ExtensionStepMsg::NextRequested);
    assert_eq!(page(&app), 1, "a step with no hook shows");
    step(&mut app, ExtensionStepMsg::NextRequested);
    assert_eq!(page(&app), 3, "Next skips the hidden step");
    assert!(!app.new_project_has_next_page(), "the last shown page");
    step(&mut app, ExtensionStepMsg::BackRequested);
    assert_eq!(page(&app), 1, "Back skips it too");
}

#[test]
fn the_hook_is_asked_again_when_the_draft_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, _closings) = gated(tmp.path(), "Plain");
    assert_eq!(app.new_project_pages(), 3);
    dialog(&mut app, NewProjectMsg::NameEdited(SHOWN_NAME.into()));
    assert_eq!(app.new_project_pages(), 4, "the step shows for its name");
    step(&mut app, ExtensionStepMsg::NextRequested);
    step(&mut app, ExtensionStepMsg::NextRequested);
    assert_eq!(page(&app), 2, "the gated step");

    // Hidden while it is shown: the shown page before it takes its place.
    dialog(&mut app, NewProjectMsg::NameEdited("Plain".into()));
    assert_eq!(app.new_project_pages(), 3);
    assert_eq!(page(&app), 1);
}

#[test]
fn cancel_tells_the_steps_extensions_and_only_once_the_flow_was_open() {
    let (app, _t) = Signex::new();
    let (host, closings) = gated_planners();
    let mut app = app.with_extensions(host);
    dialog(&mut app, NewProjectMsg::CancelRequested);
    assert!(closings.lock().unwrap().is_empty(), "no flow was open");

    let tmp = tempfile::tempdir().unwrap();
    open(&mut app, tmp.path(), "Dropped");
    dialog(&mut app, NewProjectMsg::CancelRequested);
    assert!(app.ui_state.new_project.is_none(), "cancelled");
    assert_eq!(*closings.lock().unwrap(), [NewProjectClosed::Cancelled]);
}

#[test]
fn create_tells_the_steps_extensions_the_new_project_s_path() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, closings) = gated(tmp.path(), "Made");
    dialog(&mut app, NewProjectMsg::SubmitRequested);
    step(&mut app, ExtensionStepMsg::NextRequested);
    dialog(&mut app, NewProjectMsg::SubmitRequested);
    assert!(app.ui_state.new_project.is_none(), "created");

    let closings = closings.lock().unwrap();
    let [NewProjectClosed::Created { project }] = closings.as_slice() else {
        panic!("one Created: {closings:?}");
    };
    assert!(project.ends_with("Made/Made.snxprj"), "{project:?}");
    assert!(project.is_file(), "the path is the written project");
}

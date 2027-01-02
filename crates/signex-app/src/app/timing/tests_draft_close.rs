//! #3578, #3579: a close never drops a timing Source draft silently. An
//! agent's close of a sheet holding one is refused; the person's close of a
//! sheet whose draft could not be written (a lock, a read-only sheet) asks
//! first, and the draft and the tab stay until they answer. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Properties".

use std::path::Path;

use signex_types::schematic::{SelectedItem, SelectedKind};

use super::tests_draft::{
    STORED, TYPED, app_with_diagram, diagram_id, send, sheet_with_diagram, stored_on, type_source,
};
use super::tests_draft_agent::{empty_sheet, project_with, project_with_diagram, select};
use super::tests_window::{typed_in_undocked_window, window_field};
use crate::app::command::{
    AgentGatePassed, CommandArgs, CommandRequest, RequestOutcome, RequestSurface,
};
use crate::app::contracts::{SaveAllNext, SaveAllSettle};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{FileMsg, Message, Signex, TabContextAction, UiMsg};
use crate::keymap::AppCommandId;
use crate::tab_bar::TabMessage;
use crate::task_driver::TaskDriver;

/// Whether some Properties, the main window's or a window's, still holds
/// `TYPED` for `sheet`.
pub(super) fn holds_typed(app: &Signex, sheet: &Path) -> bool {
    let docs = &app.document_view;
    std::iter::once(&docs.panel_ctx)
        .chain(docs.window_panel_ctx.values())
        .flat_map(|ctx| ctx.annotation.timing.drafts())
        .any(|draft| draft.sheet.as_path() == sheet && draft.text() == TYPED)
}

/// Lock the diagram on `sheet`, mark the sheet saved and land the drafts:
/// the lock refuses the typed source, which stays as a refused draft on a
/// clean sheet.
pub(super) fn refuse_the_draft_on(app: &mut Signex, sheet: &Path) {
    let lock = signex_engine::Command::SetItemLocked {
        item: SelectedItem::new(diagram_id(), SelectedKind::Drawing),
        locked: true,
    };
    let engine = app.document_state.engines.get_mut(sheet).expect("engine");
    engine.execute(lock).expect("the lock");
    engine.mark_saved();
    app.document_state.sync_history_dirty(sheet);
    app.commit_pending_title_block_drafts();
    assert_eq!(stored_on(app, sheet), STORED, "the lock refused it");
    assert!(holds_typed(app, sheet), "kept as a refused draft");
    assert!(
        !app.document_state.is_document_dirty(sheet),
        "a clean sheet"
    );
}

pub(super) fn settle(app: &mut Signex, task: iced::Task<Message>) {
    TaskDriver::new()
        .settle(app, task)
        .expect("the tasks settle");
}

fn has_tab(app: &Signex, sheet: &Path) -> bool {
    (app.document_state.tabs.iter()).any(|tab| tab.path.as_path() == sheet)
}

/// The close asked first, naming `sheet`; its tab and its typed source stay.
pub(super) fn assert_kept_and_asked(app: &Signex, sheet: &Path) {
    assert!(has_tab(app, sheet), "the sheet's tab stays open");
    assert!(holds_typed(app, sheet), "the typed source is kept");
    let notice = app.document_view.error_notice.as_ref();
    let notice = notice.expect("the close asks first");
    let name = sheet.file_name().expect("a file name").to_string_lossy();
    let detail = notice.detail_line_en_us();
    assert!(detail.contains(&*name), "names the sheet: {detail}");
}

/// Path 2: the tab's close button.
#[test]
fn the_tab_close_of_a_sheet_with_a_refused_timing_draft_asks_and_keeps_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    let window_id = app.ui_state.main_window_id.expect("main window");
    let msg = TabMessage::CloseClicked(app.document_state.active_tab);
    send(&mut app, Message::Tab { window_id, msg });
    assert_kept_and_asked(&app, &path);
}

/// Path 2: Close All asks before it closes anything, so Cancel leaves
/// every tab open.
#[test]
fn close_all_asks_first_and_closes_nothing_while_a_timing_draft_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    let other = dir.path().join("other.snxsch");
    add_sheet_with(&mut app, &other, empty_sheet());
    send(&mut app, Message::Ui(UiMsg::Noop));
    let task = app.handle_tab_context_action(TabContextAction::CloseAll);
    settle(&mut app, task);
    assert_kept_and_asked(&app, &path);
    assert!(has_tab(&app, &other), "nothing closes before the answer");
}

/// Path 3: Close Project.
#[test]
fn close_project_asks_first_while_a_timing_draft_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    let task = app.close_active_project();
    settle(&mut app, task);
    assert_kept_and_asked(&app, &path);
    assert_eq!(app.document_state.projects.len(), 1, "the project stays");
}

/// Path 3: Close Project also drops a sheet that only sits in the project's
/// folder, its tab of no project (#4569).
#[test]
fn close_project_asks_about_a_refused_timing_draft_on_a_sheet_it_does_not_list() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _) = project_with(dir.path(), vec![("main.snxsch", empty_sheet())]);
    let project = app.document_state.projects[0].id;
    let loose = dir.path().join("loose.snxsch");
    add_sheet_with(&mut app, &loose, sheet_with_diagram());
    select(&mut app, diagram_id());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &loose);
    let docs = &app.document_state;
    let tab = (docs.tabs.iter()).find(|tab| tab.path == loose);
    assert_eq!(tab.expect("its tab").project_id, None, "fixture");
    assert!(docs.document_project(&loose).is_none(), "fixture");

    assert!(app.ask_before_closing_project(project, true), "it asks");

    assert_kept_and_asked(&app, &loose);
}

/// Path 3, after the prompt's Save All: a source typed while it wrote, and
/// refused, asks as well.
#[test]
fn a_close_after_save_all_asks_while_a_timing_draft_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    let sheet_refs = app.resolve_sheet_refs_blocking().expect("the sheets read");
    let saved = SaveAllSettle {
        next: SaveAllNext::CloseProject {
            project_id: app.document_state.projects[0].id,
            sheet_refs,
            kept_paths: Vec::new(),
        },
        items: 1,
        paths: Vec::new(),
        failed: Vec::new(),
        rows: Vec::new(),
        batch: 0,
        case_variants: Vec::new(),
        stopped: Vec::new(),
    };
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    send(
        &mut app,
        Message::File(FileMsg::SaveAllSettled(Box::new(saved))),
    );
    assert_kept_and_asked(&app, &path);
    assert_eq!(app.document_state.projects.len(), 1, "the project stays");
}

/// Path 4: the person closes the tab of a sheet shown in its own window,
/// whose Properties holds the refused draft.
#[test]
fn closing_an_undocked_sheet_with_a_refused_timing_draft_asks_and_keeps_it() {
    let (_dir, mut app, a, window) = typed_in_undocked_window();
    refuse_the_draft_on(&mut app, &a);
    let tabs = &app.document_state.tabs;
    let index = tabs.iter().position(|tab| tab.path == a).expect("a's tab");
    let task = app.close_tab_parking_dirty(index);
    settle(&mut app, task);
    assert_kept_and_asked(&app, &a);
    let field = window_field(&app, window).expect("the window's field");
    assert!(field.refused && field.text() == TYPED, "still the window's");
}

/// `close_active_document` on `sheet`, as an agent's request past the
/// channel's gate.
fn agent_close(app: &mut Signex, sheet: &Path) -> RequestOutcome {
    let command = AppCommandId::new("close_active_document").expect("a catalog id");
    let operand = format!("document={}", sheet.display());
    let args = CommandArgs::parse_operands(&command, &[operand.as_str()]).expect("operands");
    let agent = RequestSurface::Agent(AgentGatePassed::after_gate());
    let subject = app.agent_subject();
    let (outcome, task) =
        app.run_command_request(agent, subject, CommandRequest::new(command, args));
    settle(app, task);
    outcome
}

/// Path 1 (T5, the agent's request): the person moved to another sheet
/// with a refused draft on this one; the agent's close is refused, naming
/// the draft.
#[test]
fn an_agent_request_to_close_a_sheet_holding_a_timing_draft_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let sheets = vec![
        ("other.snxsch", empty_sheet()),
        ("main.snxsch", sheet_with_diagram()),
    ];
    let (mut app, paths) = project_with(dir.path(), sheets);
    let (other, path) = (paths[0].clone(), paths[1].clone());
    select(&mut app, diagram_id());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    let window_id = app.ui_state.main_window_id.expect("main window");
    send(
        &mut app,
        Message::Tab {
            window_id,
            msg: TabMessage::Select(0),
        },
    );
    assert_eq!(app.document_state.active_path, Some(other));
    let outcome = agent_close(&mut app, &path);
    let RequestOutcome::Refused { reason, .. } = &outcome else {
        panic!("the close was not refused: {outcome:?}");
    };
    assert!(reason.contains("timing source draft"), "{reason}");
    assert!(has_tab(&app, &path), "the tab stays");
    assert!(holds_typed(&app, &path), "the draft stays");
}

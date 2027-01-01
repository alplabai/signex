//! #3578, #3579 review: the other paths that close a sheet ask about, or
//! refuse over, a timing Source draft its sheet refused: a branch switch,
//! Remove from Project, a typed `close_active_document`, Close Project once
//! its read lands, and the replay of Close All. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Properties".

use std::path::Path;

use signex_types::schematic::{SelectedItem, SelectedKind};
use signex_vcs::change::BranchTarget;

use super::tests_draft::diagram_id;
use super::tests_draft::{TYPED, send, stored_on, type_source};
use super::tests_draft_agent::project_with_diagram;
use super::tests_draft_answer::close_all_asked;
use super::tests_draft_close::{holds_typed, refuse_the_draft_on};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::project_git::{SwitchRequest, SwitchSurface};
use crate::app::{
    Message, OverlayMsg, ProjectMsg, RemoveChoice, RemoveDialogState, RemoveMsg, Signex,
};
use crate::keymap::AppCommandId;

const RETYPED: &str = r#"{ "signal": [ { "name": "rst", "wave": "01.." } ] }"#;

fn has_tab(app: &Signex, sheet: &Path) -> bool {
    (app.document_state.tabs.iter()).any(|tab| tab.path.as_path() == sheet)
}

/// The held-drafts card is up and names `sheet`.
fn asks_naming(app: &Signex, sheet: &Path) {
    let notice = app.document_view.error_notice.as_ref();
    let detail = notice.expect("it asks first").detail_line_en_us();
    let name = sheet.file_name().expect("a file name").to_string_lossy();
    assert!(detail.contains(&*name), "names the sheet: {detail}");
}

fn switch_request(app: &Signex) -> SwitchRequest {
    let project = &app.document_state.projects[0];
    SwitchRequest {
        surface: SwitchSurface::ProjectTab(project.id),
        root: project.dir().to_path_buf(),
        target: BranchTarget::Local("other".into()),
    }
}

/// B1: a branch switch asks before it starts, so nothing closes.
#[test]
fn a_branch_switch_asks_first_while_a_timing_draft_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    let request = switch_request(&app);
    drop(app.request_branch_switch(request));
    assert!(app.document_state.branch_switch.is_none(), "not started");
    asks_naming(&app, &path);
    assert!(has_tab(&app, &path), "nothing closed");
    assert!(holds_typed(&app, &path), "the draft is kept");
}

/// B1: Cancel leaves the branch, the tab and the draft.
#[test]
fn cancel_on_a_branch_switch_keeps_everything() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    let request = switch_request(&app);
    drop(app.request_branch_switch(request));
    send(&mut app, Message::Overlay(OverlayMsg::DismissErrorNotice));
    assert!(app.document_state.branch_switch.is_none(), "not started");
    assert_eq!(app.document_state.projects.len(), 1, "the project stays");
    assert!(has_tab(&app, &path), "the tab stays");
    assert!(holds_typed(&app, &path), "the draft is kept");
}

/// The Remove dialog of the first project's sheet `path`.
fn open_remove_dialog(app: &mut Signex, path: &Path) {
    app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: path.to_path_buf(),
        tree_path: vec![0, 0],
        project_id: Some(app.document_state.projects[0].id),
        display_name: "main.snxsch".to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
}

fn exclude(app: &mut Signex, path: &Path) {
    open_remove_dialog(app, path);
    let confirm = RemoveMsg::Confirm(RemoveChoice::ExcludeFromProject);
    let _ = app.update(Message::Remove(confirm));
}

/// A typed source lands on the sheet when Delete is confirmed, so the Delete
/// card counts it before that.
#[test]
fn the_delete_card_names_a_sheet_whose_only_edit_is_a_typed_timing_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    assert!(!app.document_state.is_document_dirty(&path), "still typed");
    // The sheets are read, so Delete is offered.
    crate::app::runtime::sheet_tree_tests::settle(&mut app, true);
    open_remove_dialog(&mut app, &path);
    let dialog = app.ui_state.remove_dialog.as_ref().expect("open");
    let said = (app.remove_content(dialog, signex_i18n::I18n::en_us_ref())).delete_warnings();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("main.snxsch has unsaved edits."),
        "{said:?}"
    );
}

/// S1: Exclude lands a pending draft first, so its unsaved prompt sees it.
#[test]
fn exclude_lands_a_pending_timing_draft_and_asks_about_the_unsaved_sheet() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    exclude(&mut app, &path);
    let dialog = app.ui_state.remove_dialog.as_ref();
    assert!(
        dialog.is_some_and(|d| d.unsaved_prompt),
        "the unsaved prompt"
    );
    assert!(has_tab(&app, &path), "nothing closed");
    assert_eq!(
        stored_on(&app, &path),
        TYPED,
        "the draft is the sheet's edit"
    );
}

/// S1: Exclude asks about a refused draft before anything closes.
#[test]
fn exclude_asks_about_a_refused_timing_draft() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    exclude(&mut app, &path);
    asks_naming(&app, &path);
    assert!(app.ui_state.remove_dialog.is_some(), "the dialog waits");
    assert!(has_tab(&app, &path), "nothing closed");
    assert!(holds_typed(&app, &path), "the draft is kept");
}

/// S2: a typed `close_active_document` (no agent) refuses with the timing
/// draft's reason, not a board sketch's, and opens no card.
#[test]
fn a_typed_close_command_names_the_refused_timing_draft() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    let command = AppCommandId::new("close_active_document").expect("a catalog id");
    let operand = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[operand.as_str()]).expect("operands");
    let (outcome, _task) = app.run_operands(&command, &args);
    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("the close was not refused: {outcome:?}");
    };
    let reason = signex_i18n::RenderTranslatable::render_en_us(&reason);
    assert!(reason.contains("timing source draft"), "{reason}");
    assert!(app.document_view.error_notice.is_none(), "no card headless");
    assert!(has_tab(&app, &path) && holds_typed(&app, &path));
}

/// S3: a draft refused while Close Project's read ran is asked about when
/// the read lands, not dropped with the project.
#[test]
fn close_project_asks_again_once_its_read_lands() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    let project_id = app.document_state.projects[0].id;
    type_source(&mut app, TYPED);
    drop(app.close_active_project());
    type_source(&mut app, RETYPED);
    let lock = signex_engine::Command::SetItemLocked {
        item: SelectedItem::new(diagram_id(), SelectedKind::Drawing),
        locked: true,
    };
    let engine = app.document_state.engines.get_mut(&path).expect("engine");
    engine.execute(lock).expect("the lock");
    engine.mark_saved();
    app.document_state.sync_history_dirty(&path);
    let result = app.resolve_sheet_refs_blocking();
    let landed = ProjectMsg::CloseRefsResolved { project_id, result };
    let _ = app.update(Message::Project(landed));
    asks_naming(&app, &path);
    assert_eq!(app.document_state.projects.len(), 1, "the project stays");
    let docs = &app.document_view;
    let kept = std::iter::once(&docs.panel_ctx)
        .flat_map(|ctx| ctx.annotation.timing.drafts())
        .any(|d| d.sheet == path && d.text() == RETYPED);
    assert!(kept, "the draft typed during the read is kept");
}

/// S5: Close All's replay after the card cancels the reads in flight, as
/// Close All does.
#[test]
fn the_replayed_close_all_cancels_the_reads_in_flight() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, _other) = close_all_asked(dir.path());
    app.ui_state.pending_tree_history = Some(path.clone());
    send(
        &mut app,
        Message::Overlay(OverlayMsg::TimingDraftDiscardChosen),
    );
    assert!(app.ui_state.pending_tree_history.is_none(), "cancelled");
}

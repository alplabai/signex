//! #3522 W5, Q-S8, plan R7: the Source draft of Properties ▸ Timing
//! Diagram. Typing is a draft the canvas draws; one editing session lands
//! as one `UpdateSchDrawing`, and the draft is written before a save, an
//! undo, a document switch, a close and a quit, and when the selection
//! moves. A draft that does not read is written too.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::widget::text_editor::{Action, Edit};
use signex_types::schematic::{
    Point, SchDrawing, SchTimingDiagram, SchematicSheet, SelectedItem, SelectedKind,
};
use uuid::Uuid;

use super::TimingPanelMsg;
use crate::app::command::{CommandOutcome, OperandValue, translator};
use crate::app::core::schematic::timing_diagrams::template_named;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{EditMsg, FileMsg, Message, Signex, UiMsg};
use crate::panels::{AnnotationPanelMsg, PanelMsg};
use crate::task_driver::TaskDriver;

pub(super) const STORED: &str = r#"{ "signal": [ { "name": "clk", "wave": "p..." } ] }"#;
pub(super) const TYPED: &str =
    r#"{ "signal": [ { "name": "clk", "wave": "p..." }, { "name": "cs", "wave": "10.1" } ] }"#;
const BROKEN: &str = r#"{ "signal": [ { "name": "clk" "wave": "p..." } ] }"#;

pub(super) fn diagram_id() -> Uuid {
    Uuid::from_u128(0x3522_0005)
}

pub(super) fn sheet_with_diagram() -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".into(),
        drawings: vec![SchDrawing::TimingDiagram(SchTimingDiagram::new(
            diagram_id(),
            Point::new(50.8, 40.64),
            STORED.to_string(),
            [40.0, 10.0],
        ))],
        ..Default::default()
    }
}

/// An app with `main.snxsch` in `dir` holding one diagram, selected, its
/// Properties built.
pub(super) fn app_with_diagram(dir: &Path) -> (Signex, PathBuf) {
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let path = dir.join("main.snxsch");
    add_sheet_with(&mut app, &path, sheet_with_diagram());
    select_diagram(&mut app);
    crate::test_adapter::saves_to_disk(&mut app);
    (app, path)
}

fn select_diagram(app: &mut Signex) {
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(diagram_id(), SelectedKind::Drawing)];
    app.update_selection_info();
    app.refresh_panel_ctx();
}

/// Send `msg` and run every task it starts to the end.
pub(super) fn send(app: &mut Signex, msg: Message) {
    let task = app.update(msg);
    TaskDriver::new()
        .settle(app, task)
        .expect("the tasks settle");
}

fn panel(app: &mut Signex, msg: TimingPanelMsg) {
    let msg = PanelMsg::Annotation(AnnotationPanelMsg::Timing(msg));
    send(app, Message::Dock(crate::dock::DockMessage::Panel(msg)));
}

/// Replace the Source field's text with `text`, as typing does.
pub(super) fn type_source(app: &mut Signex, text: &str) {
    panel(app, TimingPanelMsg::SourceActed(Action::SelectAll));
    let paste = Edit::Paste(Arc::new(text.to_string()));
    panel(app, TimingPanelMsg::SourceActed(Action::Edit(paste)));
}

pub(super) fn diagram_on(app: &Signex, path: &Path) -> SchTimingDiagram {
    let engine = &app.document_state.engines[path];
    let mut diagrams = engine.document().timing_diagrams();
    diagrams.next().expect("the diagram").clone()
}

pub(super) fn diagram_count(app: &Signex, path: &Path) -> usize {
    let engine = &app.document_state.engines[path];
    engine.document().timing_diagrams().count()
}

pub(super) fn stored_on(app: &Signex, path: &Path) -> String {
    diagram_on(app, path).source
}

pub(super) fn field_text(app: &Signex) -> Option<String> {
    let timing = &app.document_view.panel_ctx.annotation.timing;
    timing.source.as_ref().map(|source| source.text())
}

#[test]
fn typing_is_a_draft_the_canvas_draws_and_the_sheet_does_not_hold_yet() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    assert_eq!(field_text(&app).as_deref(), Some(STORED));
    type_source(&mut app, TYPED);
    assert_eq!(field_text(&app).as_deref(), Some(TYPED));
    assert_eq!(stored_on(&app, &path), STORED, "nothing is written yet");
    assert!(!app.document_state.engines[&path].can_undo());
    let renders = &app.ui_state.timing.renders;
    let shown = renders.get(&path, diagram_id()).expect("drawn");
    let drawn_from = shown.last_good_source.as_deref();
    assert_eq!(drawn_from, Some(TYPED), "the draft is drawn");
    assert_eq!(app.timing_draft_sheets(), [path]);
}

/// Q-S8: one editing session is one undo step, and the stored size is the
/// size the source draws at (R6).
#[test]
fn one_editing_session_is_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, BROKEN);
    type_source(&mut app, STORED);
    type_source(&mut app, TYPED);
    panel(&mut app, TimingPanelMsg::SourceCommitted);
    assert_eq!(stored_on(&app, &path), TYPED);
    let text_mm = app.document_state.timing_text_mm(&path);
    let drawn = signex_output::timing::timing_size_mm(TYPED, text_mm).expect("it reads");
    assert_eq!(diagram_on(&app, &path).size_mm, drawn);
    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(stored_on(&app, &path), STORED);
    assert!(!app.document_state.engines[&path].can_undo(), "one step");
}

#[test]
fn a_draft_is_committed_before_save() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    send(&mut app, Message::File(FileMsg::Save));
    assert_eq!(stored_on(&app, &path), TYPED, "the save writes the draft");
    assert!(app.document_state.engines[&path].can_undo(), "as one step");
    assert_eq!(app.timing_draft_sheets(), Vec::<PathBuf>::new());
    let kept = field_text(&app);
    assert_eq!(kept.as_deref(), Some(TYPED), "the field keeps it");
}

/// The undo takes the draft back as one step, and a redo brings it again:
/// the typed text is never lost.
#[test]
fn a_draft_is_committed_before_undo() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(stored_on(&app, &path), STORED);
    send(&mut app, Message::Edit(EditMsg::Redo));
    assert_eq!(stored_on(&app, &path), TYPED);
}

#[test]
fn a_draft_is_committed_before_document_switch() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    let other = dir.path().join("other.snxsch");
    let empty = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".into(),
        ..Default::default()
    };
    add_sheet_with(&mut app, &other, empty);
    let window_id = app.ui_state.main_window_id.expect("main window");
    let select_tab = |index| Message::Tab {
        window_id,
        msg: crate::tab_bar::TabMessage::Select(index),
    };
    send(&mut app, select_tab(0));
    select_diagram(&mut app);
    type_source(&mut app, TYPED);
    send(&mut app, select_tab(1));
    let active = app.document_state.active_path.clone();
    assert_eq!(active, Some(other), "the other sheet is in view");
    assert_eq!(stored_on(&app, &path), TYPED);
    assert!(app.document_state.is_document_dirty(&path));
}

#[test]
fn a_draft_is_committed_on_selection_change() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    app.interaction_state.active_canvas_mut().selected.clear();
    app.update_selection_info();
    send(&mut app, Message::Ui(UiMsg::Noop));
    assert_eq!(stored_on(&app, &path), TYPED);
    assert!(app.document_state.engines[&path].can_undo());
}

/// The person's own close: the draft becomes the sheet's edit and the
/// sheet parks dirty, so nothing is lost.
#[test]
fn a_draft_is_committed_before_close() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    let index = app.document_state.active_tab;
    let task = app.close_tab_parking_dirty(index);
    TaskDriver::new()
        .settle(&mut app, task)
        .expect("the tasks settle");
    assert!(app.document_state.tabs.iter().all(|tab| tab.path != path));
    assert_eq!(stored_on(&app, &path), TYPED, "the parked sheet holds it");
    assert!(app.document_state.is_document_dirty(&path));
}

#[test]
fn a_draft_is_committed_before_quit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    // Closing the main window is the quit request; its tasks are run, and
    // the quit asks first because the sheet is dirty.
    send(
        &mut app,
        Message::Window(crate::app::WindowMsg::CloseMainWindow),
    );
    assert_eq!(stored_on(&app, &path), TYPED);
    let asks = app.ui_state.app_quit_confirm.is_some();
    assert!(asks, "the quit asks first");
}

/// The text is the user's: a draft that does not read is written, and the
/// stored size stays that of the last good drawing.
#[test]
fn a_draft_that_does_not_read_is_still_committed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, BROKEN);
    let timing = &app.document_view.panel_ctx.annotation.timing;
    let facts = &timing.source.as_ref().expect("the field").facts;
    assert!(facts.error.is_some(), "the field marks the error");
    panel(&mut app, TimingPanelMsg::SourceCommitted);
    assert_eq!(stored_on(&app, &path), BROKEN);
    let size = diagram_on(&app, &path).size_mm;
    // The stored [40, 10] was laid out again from STORED on open (#3623).
    let text_mm = app.document_state.timing_text_mm(&path);
    let good = signex_output::timing::timing_size_mm(STORED, text_mm).expect("it reads");
    assert_eq!(size, good, "the last good size");
}

/// Q-S5: a template pick replaces the source as one undo step; a typed
/// draft is written first, as its own step.
#[test]
fn a_template_pick_replaces_the_source_as_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    panel(&mut app, TimingPanelMsg::TemplatePicked("i2c_start_stop"));
    let template = template_named("i2c_start_stop").expect("a template");
    assert_eq!(stored_on(&app, &path), template.source);
    let shown = field_text(&app);
    assert_eq!(shown.as_deref(), Some(template.source), "the field follows");
    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(stored_on(&app, &path), TYPED, "the draft was its own step");
    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(stored_on(&app, &path), STORED);
}

/// Read-only when locked: the field takes no edit and the panel says why.
#[test]
fn a_locked_diagram_takes_no_typing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    panel(&mut app, TimingPanelMsg::LockedToggled(true));
    app.refresh_panel_ctx();
    let timing = &app.document_view.panel_ctx.annotation.timing;
    let locked = Some(crate::panels::TimingReadOnly::Locked);
    assert_eq!(timing.read_only, locked);
    type_source(&mut app, TYPED);
    assert_eq!(field_text(&app).as_deref(), Some(STORED));
    assert_eq!(app.timing_draft_sheets(), Vec::<PathBuf>::new());
    assert_eq!(stored_on(&app, &path), STORED);
}

/// A Delete writes the draft first, so the undo of the delete brings the
/// typed text back, not the old source.
#[test]
fn delete_then_undo_gives_back_the_typed_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    send(&mut app, Message::Edit(EditMsg::DeleteSelected));
    assert_eq!(diagram_count(&app, &path), 0, "the diagram is deleted");
    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(stored_on(&app, &path), TYPED);
    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(stored_on(&app, &path), STORED, "the draft was its own step");
}

/// A Cut writes the draft first. The clipboard carries no drawing
/// (`clipboard_can_carry`, as on trunk), so the diagram stays on the sheet,
/// now holding the typed source as its own undo step.
#[test]
fn cut_writes_the_typed_source_first() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    send(&mut app, Message::Edit(EditMsg::Cut));
    assert_eq!(diagram_count(&app, &path), 1, "a drawing is not cut");
    assert_eq!(stored_on(&app, &path), TYPED, "the draft was written");
    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(stored_on(&app, &path), STORED, "the draft was its own step");
}

/// An agent's edit comes after the person's typed text: the draft lands
/// as its own step first, so the agent's source is kept and an undo gives
/// the typed text back.
#[test]
fn an_agents_source_is_kept_and_undo_gives_the_typed_one() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    let id = format!("id={}", diagram_id());
    let outcome =
        super::tests_place::run_id(&mut app, "set_timing_diagram", &[&id, "template=uart_byte"]);
    let answer = super::tests_place::answered(outcome);
    assert_eq!(answer["changed"], true);
    let uart = template_named("uart_byte").expect("a template").source;
    assert_eq!(stored_on(&app, &path), uart);
    send(&mut app, Message::Ui(UiMsg::Noop));
    assert_eq!(stored_on(&app, &path), uart, "no draft overwrites it");
    assert_eq!(field_text(&app).as_deref(), Some(uart), "the field follows");
    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(stored_on(&app, &path), TYPED);
}

/// A `set_timing_diagram` the person runs lands the typed text first, also
/// when the command is then refused.
#[test]
fn a_refused_set_timing_diagram_from_the_window_lands_the_typed_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    let not_an_id = OperandValue::Text("x".to_string());
    let operands = vec![("id", not_an_id)];
    let (outcome, task) = translator::run(&mut app, "set_timing_diagram", &path, operands);
    assert!(
        matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
    assert!(crate::persist::run_task::outputs(task).is_empty());
    assert_eq!(stored_on(&app, &path), TYPED);
}

/// So does a `place_timing_diagram` that is then refused.
#[test]
fn a_refused_place_timing_diagram_lands_the_typed_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    let outcome = super::tests_place::run_id(
        &mut app,
        "place_timing_diagram",
        &["at=50.8,50.8", "template=nope"],
    );
    assert!(
        matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
    assert_eq!(diagram_count(&app, &path), 1, "nothing was placed");
    assert_eq!(stored_on(&app, &path), TYPED);
}

/// On a read-only sheet and on one another editor holds, a timing command is
/// refused before the typed text is touched: it is not marked refused.
#[test]
fn a_timing_command_on_a_barred_sheet_leaves_the_typed_source_waiting() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
    let id = format!("id={}", diagram_id());
    for (name, operand, expected) in [
        ("place_timing_diagram", "at=50.8,50.8", HELD_REASON),
        ("set_timing_diagram", id.as_str(), HELD_REASON),
        ("place_timing_diagram", "at=50.8,50.8", "is read-only"),
        ("set_timing_diagram", id.as_str(), "is read-only"),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let (app, path) = app_with_diagram(dir.path());
        let (host, book) = holder_host();
        let mut app = app.with_extensions(host);
        type_source(&mut app, TYPED);
        if expected == HELD_REASON {
            hold(&book, &path);
        } else {
            let mut newer = app.document_state.engines[&path].document().clone();
            newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
            let engine = signex_engine::Engine::new(newer).expect("engine");
            app.document_state.engines.insert(path.clone(), engine);
        }
        let outcome = super::tests_place::run_id(&mut app, name, &[operand]);
        assert!(
            matches!(&outcome, CommandOutcome::Disabled { .. })
                && format!("{outcome:?}").contains(expected),
            "{name}: {outcome:?}"
        );
        assert_eq!(app.writable_timing_draft_sheets(), [path], "{name}");
    }
}

//! #3522 W5, plan R7: a timing Source draft typed in an undocked window's
//! Properties is never lost. It is written when the window closes or its
//! tab is reattached, when its diagram is deselected in the window, and a
//! refused commit keeps it in the window's own field.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use iced::widget::text_editor::{Action, Edit};
use signex_types::schematic::{SchematicSheet, SelectedItem, SelectedKind};
use uuid::Uuid;

use super::TimingPanelMsg;
use super::tests_draft::{
    STORED, TYPED, diagram_id, diagram_on, send, sheet_with_diagram, stored_on,
};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{Message, Signex, UiMsg, WindowMsg};
use crate::dock::DockMessage;
use crate::panels::{AnnotationPanelMsg, PanelMsg, TimingSource};

fn item() -> SelectedItem {
    SelectedItem::new(diagram_id(), SelectedKind::Drawing)
}

/// The timing field of `window`'s own Properties.
pub(super) fn window_field(app: &Signex, window: iced::window::Id) -> Option<&TimingSource> {
    let ctx = &app.document_view.window_panel_ctx[&window];
    ctx.annotation.timing.source.as_ref()
}

/// Send `msg` to the Properties of `window`.
fn window_panel(app: &mut Signex, window: iced::window::Id, msg: TimingPanelMsg) {
    let msg = PanelMsg::Annotation(AnnotationPanelMsg::Timing(msg));
    let msg = app.scope_dock_message(window, Message::Dock(DockMessage::Panel(msg)));
    send(app, msg);
}

/// `a`, with the diagram selected, in an undocked window; `b` active in
/// the main window; `TYPED` typed into the window's Source field.
pub(super) fn typed_in_undocked_window() -> (tempfile::TempDir, Signex, PathBuf, iced::window::Id) {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let a = dir.path().join("a.snxsch");
    add_sheet_with(&mut app, &a, sheet_with_diagram());
    let other = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".into(),
        ..Default::default()
    };
    add_sheet_with(&mut app, &dir.path().join("b.snxsch"), other);
    let window = iced::window::Id::unique();
    let kind = crate::app::state::WindowKind::UndockedTab {
        path: a.clone(),
        title: "a".into(),
    };
    app.ui_state.windows.insert(window, kind);
    let mut slot = crate::canvas::CanvasSlot::new();
    slot.selected = vec![item()];
    app.interaction_state.canvases.insert(window, slot);
    drop(app.run_in_window(window, true, |app| {
        app.update_selection_info();
        app.refresh_main_panel_ctx();
        Task::none()
    }));
    send(&mut app, Message::Ui(UiMsg::Noop));
    let select = TimingPanelMsg::SourceActed(Action::SelectAll);
    window_panel(&mut app, window, select);
    let paste = Edit::Paste(Arc::new(TYPED.to_string()));
    let paste = TimingPanelMsg::SourceActed(Action::Edit(paste));
    window_panel(&mut app, window, paste);
    let field = window_field(&app, window).expect("the window's field");
    let holds = field.edited && field.text() == TYPED;
    assert!(holds, "the window holds the draft");
    assert_eq!(stored_on(&app, &a), STORED, "still a draft");
    (dir, app, a, window)
}

/// The typed source is on `a` as one undo step of its own.
fn assert_written_as_one_step(app: &mut Signex, a: &PathBuf) {
    assert_eq!(stored_on(app, a), TYPED);
    let engine = app.document_state.engines.get_mut(a).expect("a's engine");
    assert!(engine.undo().expect("undo").is_some(), "one step");
    assert_eq!(stored_on(app, a), STORED);
    assert!(!app.document_state.engines[a].can_undo(), "only one step");
}

#[test]
fn closing_an_undocked_window_writes_its_typed_timing_source() {
    let (_dir, mut app, a, window) = typed_in_undocked_window();
    let closed = WindowMsg::SecondaryWindowClosed(window);
    send(&mut app, Message::Window(closed));
    assert_written_as_one_step(&mut app, &a);
}

#[test]
fn reattaching_an_undocked_tab_writes_its_typed_timing_source() {
    let (_dir, mut app, a, window) = typed_in_undocked_window();
    send(&mut app, Message::Window(WindowMsg::ReattachTab(window)));
    assert_written_as_one_step(&mut app, &a);
}

/// S1: a draft deselected in the window is written by the next settle, not
/// left until a save.
#[test]
fn deselecting_in_an_undocked_window_writes_its_draft() {
    let (_dir, mut app, a, window) = typed_in_undocked_window();
    drop(app.run_in_window(window, true, |app| {
        app.interaction_state.active_canvas_mut().selected.clear();
        app.update_selection_info();
        app.refresh_main_panel_ctx();
        Task::none()
    }));
    send(&mut app, Message::Ui(UiMsg::Noop));
    assert_written_as_one_step(&mut app, &a);
}

/// S3: a commit refused from the main slot (a save of every sheet here)
/// puts the window's draft back in the window's own field, typed text and
/// all, not in the main window's.
#[test]
fn a_refused_window_draft_stays_in_the_window() {
    let (_dir, mut app, a, window) = typed_in_undocked_window();
    let lock = signex_engine::Command::SetItemLocked {
        item: item(),
        locked: true,
    };
    let engine = app.document_state.engines.get_mut(&a).expect("a's engine");
    engine.execute(lock).expect("the lock");
    app.commit_pending_title_block_drafts();
    assert_eq!(stored_on(&app, &a), STORED, "the lock refused it");
    let field = window_field(&app, window).expect("the window's field");
    assert!(field.edited && field.refused, "kept as a refused draft");
    assert_eq!(field.text(), TYPED);
    let main = &app.document_view.panel_ctx.annotation.timing;
    let in_main = !main.owed.is_empty() || main.source.is_some();
    assert!(!in_main, "not in main's");
}

/// Two sheets hold a diagram with the same id: the scale grip in an undocked
/// window scales the window's, not the main window's.
#[test]
fn the_scale_grip_in_an_undocked_window_scales_its_own_sheet() {
    let (dir, mut app, a, window) = typed_in_undocked_window();
    let main = dir.path().join("copy.snxsch");
    add_sheet_with(&mut app, &main, sheet_with_diagram());

    drop(app.run_in_window(window, false, |app| {
        app.timing_scale_dropped(diagram_id(), 150);
        Task::none()
    }));

    assert_eq!(diagram_on(&app, &a).scale_percent, 150);
    assert_eq!(diagram_on(&app, &main).scale_percent, 100);
}

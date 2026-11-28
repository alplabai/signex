//! #2915: every view of a sheet follows a change of its paper or frame, not
//! only the main canvas: an undocked window on the sheet and an unfocused
//! tile pane on it draw the new page after a Page Options edit, its undo and
//! redo, and an edit by path (an agent's or the CLI's `document=`).
//!
//! The pane is put in place directly, as the edit-tail seam tests do
//! (`edit_tail_seam_tests/groups.rs`): this pins the projection seam, not
//! the tiling layout.

use std::path::PathBuf;

use signex_engine::Command;

use crate::app::handlers::editing_commands::net_color_driver as colours;
use crate::app::{Message, Signex};
use crate::dock::DockMessage;
use crate::panels::{PanelMsg, SheetFrameEdit};

struct Views {
    app: Signex,
    a: PathBuf,
    window: iced::window::Id,
}

/// Sheet `a` in an undocked window and in an unfocused tile pane, both on
/// its A4 page, and `b` open too. With `a_active` the main window shows `a`,
/// else `b`.
fn views(a_active: bool) -> Views {
    let (a, b) = (
        PathBuf::from("paper-follow-a.snxsch"),
        PathBuf::from("paper-follow-b.snxsch"),
    );
    let (first, second) = if a_active { (&b, &a) } else { (&a, &b) };
    let (mut app, _) = colours::app_with_sheet(&first.to_string_lossy());
    colours::add_sheet(&mut app, second);
    let a4 = crate::panels::paper_dimensions("A4");
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        window,
        crate::app::state::WindowKind::UndockedTab {
            path: a.clone(),
            title: "a".to_string(),
        },
    );
    let slot = app.seeded_canvas_slot(&a, a4);
    app.interaction_state.canvases.insert(window, slot);
    let pane = app.seeded_canvas_slot(&a, a4);
    app.interaction_state
        .tile_panes
        .schematic
        .insert(a.clone(), pane);
    Views { app, a, window }
}

fn sheet_of(v: &Views) -> &signex_types::schematic::SchematicSheet {
    v.app.document_state.engines[&v.a].document()
}

fn paper_of(v: &Views) -> String {
    sheet_of(v).paper_size.clone()
}

fn window_frame(v: &Views) -> Vec<signex_output::template::FramePrimitive> {
    let slot = &v.app.interaction_state.canvases[&v.window];
    slot.sheet_frame.clone()
}

/// `a`'s frame as the undocked window builds it: its context runs with its
/// own sheet active (`refresh_window_panel_ctxs`), and a loose sheet's
/// "N of M" lists the active sheet first, so it can differ from the main
/// window's numbering of the same sheet.
fn frame_in_window(v: &mut Views, w: f32, h: f32) -> Vec<signex_output::template::FramePrimitive> {
    let mut frame = Vec::new();
    drop(v.app.run_in_window(v.window, false, |app| {
        frame = app.sheet_frame_for_active(w, h);
        iced::Task::none()
    }));
    frame
}

/// The window and the pane draw `a`'s page as its engine holds it now: its
/// paper, and its frame lowered for that paper, each in its own window's
/// context.
fn assert_views_follow(v: &mut Views, what: &str) {
    let token = super::effective_paper_size(&paper_of(v));
    let (w, h) = crate::panels::paper_dimensions(&token);
    let in_main = v.app.sheet_frame_for_path(&v.a, w, h);
    let in_window = frame_in_window(v, w, h);
    assert!(!in_main.is_empty(), "{what}: the sheet has a frame");
    let slots = [
        (
            "window",
            &v.app.interaction_state.canvases[&v.window],
            in_window,
        ),
        (
            "tile pane",
            &v.app.interaction_state.tile_panes.schematic[&v.a],
            in_main,
        ),
    ];
    for (name, slot, frame) in slots {
        let drawn = (slot.paper_width_mm, slot.paper_height_mm);
        assert_eq!(drawn, (w, h), "{what}: the {name}'s paper");
        assert_eq!(slot.sheet_frame, frame, "{what}: the {name}'s frame");
    }
}

fn panel(app: &mut Signex, msg: PanelMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

#[test]
fn a_paper_change_in_the_main_properties_reaches_the_window_and_the_pane() {
    let mut v = views(true);
    assert_eq!(v.app.document_state.active_path.as_ref(), Some(&v.a));
    panel(&mut v.app, PanelMsg::SetPaperSize("A3".into()));
    assert!(paper_of(&v).starts_with("A3"), "{}", paper_of(&v));
    assert_views_follow(&mut v, "the change");
    assert_ne!(
        v.app.interaction_state.canvases[&v.window].paper_width_mm,
        crate::panels::paper_dimensions("A4").0,
        "the window left A4"
    );

    v.app.handle_undo_requested();
    assert!(paper_of(&v).starts_with("A4"), "{}", paper_of(&v));
    assert_views_follow(&mut v, "its undo");

    v.app.handle_redo_requested();
    assert!(paper_of(&v).starts_with("A3"), "{}", paper_of(&v));
    assert_views_follow(&mut v, "its redo");
}

#[test]
fn a_paper_change_by_path_reaches_the_window_and_the_pane() {
    let mut v = views(false);
    assert_ne!(v.app.document_state.active_path.as_ref(), Some(&v.a));
    let a = v.a.clone();
    let set = Command::SetPaperSize {
        paper_size: "A2".to_string(),
    };
    assert_eq!(v.app.execute_on_sheet(&a, set), Ok(true));
    assert_eq!(paper_of(&v), "A2");
    assert_views_follow(&mut v, "the set by path");

    assert_eq!(v.app.step_sheet_on(&a, true), Ok(true));
    assert_eq!(paper_of(&v), "A4");
    assert_views_follow(&mut v, "its undo by path");

    assert_eq!(v.app.step_sheet_on(&a, false), Ok(true));
    assert_eq!(paper_of(&v), "A2");
    assert_views_follow(&mut v, "its redo by path");
}

/// A zone count change redraws the frame of every view too.
#[test]
fn a_zone_change_reaches_the_window_and_the_pane() {
    let mut v = views(true);
    let before = window_frame(&v);
    panel(
        &mut v.app,
        PanelMsg::EditSheetFrame(SheetFrameEdit::VerticalZones(3)),
    );
    assert_eq!(sheet_of(&v).frame.vertical_zones, 3);
    assert_views_follow(&mut v, "a zone change in Properties");
    assert_ne!(window_frame(&v), before, "the window's frame was rebuilt");

    let mut v = views(false);
    let before = window_frame(&v);
    let a = v.a.clone();
    let settings = SheetFrameEdit::HorizontalZones(3).apply(sheet_of(&v).frame);
    let set = Command::SetSheetFrame { settings };
    assert_eq!(v.app.execute_on_sheet(&a, set), Ok(true));
    assert_views_follow(&mut v, "a zone change by path");
    assert_ne!(window_frame(&v), before, "the window's frame was rebuilt");
}

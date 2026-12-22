//! #3666, mockup row m233: Draw Keepout turns a rectangle drawn on the
//! sheet into a keepout of the sheet's rule, in mm from the frame's inner
//! border (Caner 2026-12-08), one undo step; View ▸ Show Sheet Keepouts
//! draws the keepouts dashed on the canvas, off at launch.

use signex_types::project::{Keepout, SheetRuleScope};
use signex_types::schematic::{Aabb, Point};

use super::LayoutRulesMsg;
use super::fixture_tests::{layout_rules, sheet_app, sheet_path};
use super::keepout::keepout_place;
use crate::app::{ErcMsg, Message, Tool};
use crate::canvas_marks::MarkKind;
use crate::extension::points::MarkAnchor;

#[test]
fn a_drawn_rectangle_is_measured_from_the_inner_border_whichever_corner_came_first() {
    let border = Aabb::new(20.0, 20.0, 277.0, 190.0);
    let a = Point::new(60.0, 60.0);
    let b = Point::new(40.0, 75.0);
    assert_eq!(keepout_place(&border, a, b), [20.0, 40.0, 20.0, 15.0]);
    assert_eq!(keepout_place(&border, b, a), [20.0, 40.0, 20.0, 15.0]);
}

#[test]
fn draw_keepout_adds_a_keepout_of_the_sheet_s_size_rule_in_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    let _ = app.update(Message::Erc(ErcMsg::Layout(
        LayoutRulesMsg::DrawKeepoutRequested,
    )));
    assert_eq!(app.interaction_state.current_tool, Tool::SheetKeepout);
    let path = sheet_path(&app);
    // The standard frame of an A4 sheet: its inner border starts at 10 mm.
    let border = app.sheet_inner_border(&path).expect("a border");
    assert_eq!((border.min_x, border.min_y), (10.0, 10.0));
    app.keepout_tool_click(40.0, 30.0);
    assert_eq!(layout_rules(&app), None, "one corner adds nothing");
    app.keepout_tool_click(20.0, 60.0);
    let rules = layout_rules(&app).expect("added");
    assert_eq!(rules.sheet.len(), 1);
    assert_eq!(rules.sheet[0].applies, SheetRuleScope::Size("A4".into()));
    let keepout = &rules.sheet[0].keepouts[0];
    assert_eq!(
        (
            keepout.name.as_str(),
            keepout.x,
            keepout.y,
            keepout.w,
            keepout.h
        ),
        ("Keepout 1", 10.0, 20.0, 20.0, 30.0)
    );
    assert_eq!(app.interaction_state.current_tool, Tool::Select);
    assert!(app.undo_project_rules(), "one step");
    assert_eq!(layout_rules(&app), None);
}

#[test]
fn the_keepout_overlay_is_off_at_launch_and_follows_the_view_row() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    let path = sheet_path(&app);
    let id = app.document_state.projects[0].id;
    let keepout = Keepout {
        name: "Logo".into(),
        x: 20.0,
        y: 5.0,
        w: 40.0,
        h: 15.0,
        unknown: Default::default(),
    };
    let scope = SheetRuleScope::Other;
    app.edit_layout_rules_from_ui(id, |rules| rules.add_keepout(&scope, keepout))
        .expect("added");
    assert!(!app.ui_state.schematic_layout.keepouts_shown);
    assert!(app.sheet_keepout_marks(&path).is_empty(), "off at launch");
    let row = crate::menu_bar::MenuMessage::ToggleSheetKeepouts;
    let _ = app.update(Message::Menu(row.clone()));
    let marks = app.sheet_keepout_marks(&path);
    assert_eq!(marks.len(), 1);
    assert_eq!(
        marks[0].anchor,
        MarkAnchor::Point {
            x_mm: 30.0,
            y_mm: 15.0
        }
    );
    assert_eq!(
        marks[0].kind,
        MarkKind::Area {
            w_mm: 40.0,
            h_mm: 15.0
        }
    );
    let _ = app.update(Message::Menu(row));
    assert!(app.sheet_keepout_marks(&path).is_empty());
}

/// View ▸ Show Sheet Keepouts carries a check mark while the overlay is on,
/// in the window's menu bar and the native one.
#[test]
fn the_view_row_is_checked_while_the_keepouts_show() {
    use crate::menu_bar::MenuContext;
    use crate::menu_bar::panel_check_tests::view_row_checked;
    let label = "Show Sheet Keepouts";
    let off = MenuContext::default();
    assert_eq!(view_row_checked(&off, label), Some(false));
    let on = MenuContext {
        sheet_keepouts: true,
        ..MenuContext::default()
    };
    assert_eq!(view_row_checked(&on, label), Some(true));

    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    assert!(!app.native_menu_inputs().sheet_keepouts());
    let row = crate::menu_bar::MenuMessage::ToggleSheetKeepouts;
    let _ = app.update(Message::Menu(row));
    assert!(app.native_menu_inputs().sheet_keepouts());
}

/// The keepout tool prompts in the status bar for each corner, as Measure
/// does.
#[test]
fn the_keepout_tool_prompts_for_each_corner_in_the_status_bar() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    let main = app.ui_state.main_window_id.expect("main window");
    assert_eq!(app.keepout_status(main), None);
    let _ = app.update(Message::Erc(ErcMsg::Layout(
        LayoutRulesMsg::DrawKeepoutRequested,
    )));
    assert_eq!(
        app.keepout_status(main).as_deref(),
        Some("Draw Keepout: click the first corner")
    );
    app.keepout_tool_click(40.0, 30.0);
    assert_eq!(
        app.keepout_status(main).as_deref(),
        Some("Draw Keepout: click the opposite corner")
    );
}

/// With the first corner down, the keepout tool shows the mark of the
/// keepout its second click adds, overlay on or off (#4142).
#[test]
fn the_keepout_tool_previews_the_mark_of_the_keepout_its_second_click_adds() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    let path = sheet_path(&app);
    let _ = app.update(Message::Erc(ErcMsg::Layout(
        LayoutRulesMsg::DrawKeepoutRequested,
    )));
    let (ax, ay) = app.snap_to_grid(40.0, 30.0);
    app.keepout_tool_click(ax, ay);
    let cursor = crate::canvas::CanvasEvent::CursorAt {
        x: 20.0,
        y: 60.0,
        zoom_pct: 100.0,
    };
    let _ = app.update(Message::CanvasEvent(cursor));
    let previewed = app.sheet_keepout_marks(&path);
    assert_eq!(previewed.len(), 1, "the keepout being drawn: {previewed:?}");

    let (bx, by) = app.snap_to_grid(20.0, 60.0);
    app.keepout_tool_click(bx, by);
    assert!(layout_rules(&app).is_some(), "added");
    let _ = app.update(Message::Menu(
        crate::menu_bar::MenuMessage::ToggleSheetKeepouts,
    ));
    assert_eq!(app.sheet_keepout_marks(&path), previewed);
}
